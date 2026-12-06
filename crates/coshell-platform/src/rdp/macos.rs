use super::LaunchError;
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    net::IpAddr,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub(super) const FILE_LIFETIME: Duration = Duration::from_secs(15 * 60);

fn supported_version(version: &str) -> bool {
    let mut parts = version.split('.');
    parts
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 15)
        && parts.all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn document(host: &str, port: u16) -> Result<String, LaunchError> {
    if port == 0 {
        return Err(LaunchError::InvalidPort);
    }
    let target = match host.parse::<IpAddr>() {
        Ok(IpAddr::V6(address)) => format!("[{address}]:{port}"),
        Ok(IpAddr::V4(address)) => format!("{address}:{port}"),
        Err(_) => {
            let dns = host.strip_suffix('.').unwrap_or(host);
            if dns.len() > 253
                || dns
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
                || !dns.split('.').all(|label| {
                    let bytes = label.as_bytes();
                    bytes.len() <= 63
                        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
                        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
                        && bytes
                            .iter()
                            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
                })
            {
                return Err(LaunchError::InvalidHost);
            }
            format!("{host}:{port}")
        }
    };
    Ok(format!("full address:s:{target}\r\n"))
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "relative handoff directory",
        ));
    }
    let builder = DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    match builder.create(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => private_directory(path),
        Err(error) => Err(error),
    }
}

fn private_directory(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "relative handoff directory",
        ));
    }
    let metadata = fs::symlink_metadata(path)?;
    let private = metadata.is_dir();
    #[cfg(unix)]
    let private = {
        use std::os::unix::fs::MetadataExt;
        private && metadata.mode() & 0o077 == 0
    };
    #[cfg(target_os = "macos")]
    let private = {
        use std::os::unix::fs::MetadataExt;
        // geteuid has no arguments or memory side effects.
        private && metadata.uid() == unsafe { libc::geteuid() }
    };
    if !private {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "handoff directory is not private",
        ));
    }
    Ok(())
}

fn random_name() -> io::Result<String> {
    let mut random = [0; 16];
    getrandom::getrandom(&mut random).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(format!("coshell-{:032x}.rdp", u128::from_be_bytes(random)))
}

fn create_document(root: &Path, content: &str) -> io::Result<PathBuf> {
    ensure_directory(root)?;
    let path = root.join(random_name()?);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    let result = file.write_all(content.as_bytes());
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

fn cleanup_expired(root: &Path, now: SystemTime) -> io::Result<()> {
    match private_directory(root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .and_then(|name| name.strip_prefix("coshell-"))
            .and_then(|name| name.strip_suffix(".rdp"));
        if !name.is_some_and(|token| {
            token.len() == 32 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
        }) || !entry.file_type()?.is_file()
        {
            continue;
        }
        if now
            .duration_since(entry.metadata()?.modified()?)
            .is_ok_and(|age| age >= FILE_LIFETIME)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
    Ok(())
}

fn handoff(
    root: &Path,
    host: &str,
    port: u16,
    installed: impl FnOnce() -> Result<bool, LaunchError>,
    open: impl FnOnce(&Path) -> Result<(), LaunchError>,
) -> Result<PathBuf, LaunchError> {
    let contents = document(host, port)?;
    if !installed()? {
        return Err(LaunchError::ClientMissing);
    }
    let path = create_document(root, &contents).map_err(|_| LaunchError::Failed)?;
    if let Err(error) = open(&path) {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use std::{
        ffi::{c_char, c_void, CStr},
        os::raw::c_long,
        process::{Command, Stdio},
        ptr,
        time::Instant,
    };

    const BUNDLE_ID: &CStr = c"com.microsoft.rdc.macos";
    const CLIENT_LOOKUP_NOT_FOUND: i32 = -10814;
    const CF_UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(
            allocator: *const c_void,
            bytes: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFArrayGetCount(array: *const c_void) -> c_long;
        fn CFErrorGetCode(error: *const c_void) -> c_long;
        fn CFRelease(value: *const c_void);
    }

    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn LSCopyApplicationURLsForBundleIdentifier(
            bundle_id: *const c_void,
            error: *mut *const c_void,
        ) -> *const c_void;
    }

    pub(in crate::rdp) fn supported() -> bool {
        use std::sync::OnceLock;
        static SUPPORTED: OnceLock<bool> = OnceLock::new();

        *SUPPORTED.get_or_init(|| {
            let mut buffer = [0u8; 64];
            let mut len = buffer.len();
            // The kernel writes up to len bytes and updates len with the result size.
            let status = unsafe {
                libc::sysctlbyname(
                    c"kern.osproductversion".as_ptr(),
                    buffer.as_mut_ptr().cast(),
                    &mut len,
                    ptr::null_mut(),
                    0,
                )
            };
            status == 0
                && buffer
                    .get(..len)
                    .and_then(|bytes| bytes.strip_suffix(&[0]))
                    .and_then(|bytes| std::str::from_utf8(bytes).ok())
                    .is_some_and(supported_version)
        })
    }

    pub(in crate::rdp) fn launch(host: &str, port: u16) -> Result<(), LaunchError> {
        if !supported() {
            return Err(LaunchError::Unsupported);
        }
        let root = handoff_directory().ok_or(LaunchError::Failed)?;
        handoff(&root, host, port, app_registered, open_document).map(|_| ())
    }

    pub(in crate::rdp) fn cleanup() {
        if let Some(root) = handoff_directory() {
            let _ = cleanup_expired(&root, SystemTime::now());
        }
    }

    fn handoff_directory() -> Option<PathBuf> {
        crate::data_dir::default_data_dir()
            .ok()
            .map(|dir| dir.join("rdp-handoff"))
    }

    fn app_registered() -> Result<bool, LaunchError> {
        // Launch Services accepts Core Foundation strings and returns owned objects.
        // Every non-null reference created or returned here is released once.
        unsafe {
            let id = CFStringCreateWithCString(ptr::null(), BUNDLE_ID.as_ptr(), CF_UTF8);
            if id.is_null() {
                return Err(LaunchError::Failed);
            }
            let mut error = ptr::null();
            let apps = LSCopyApplicationURLsForBundleIdentifier(id, &mut error);
            CFRelease(id);
            let result = if !apps.is_null() {
                let found = CFArrayGetCount(apps) > 0;
                CFRelease(apps);
                Ok(found)
            } else if error.is_null()
                || CFErrorGetCode(error) == c_long::from(CLIENT_LOOKUP_NOT_FOUND)
            {
                Ok(false)
            } else {
                Err(LaunchError::Failed)
            };
            if !error.is_null() {
                CFRelease(error);
            }
            result
        }
    }

    fn open_document(path: &Path) -> Result<(), LaunchError> {
        let bundle_id = BUNDLE_ID.to_str().map_err(|_| LaunchError::Failed)?;
        let mut process = Command::new("/usr/bin/open")
            .args(["-b", bundle_id])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| LaunchError::Failed)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match process.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(_)) => return Err(LaunchError::Failed),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(25))
                }
                _ => {
                    let _ = process.kill();
                    let _ = process.wait();
                    return Err(LaunchError::Failed);
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) use native::{cleanup, launch, supported};

#[cfg(test)]
fn test_directory() -> PathBuf {
    let root = std::env::temp_dir().join(random_name().unwrap());
    ensure_directory(&root).unwrap();
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_eligibility_requires_version_15_or_newer() {
        for version in ["15", "15.0.1", "26.1"] {
            assert!(supported_version(version));
        }
        for version in ["13.6", "14.7.4", "", "unknown", "15oops", "15."] {
            assert!(!supported_version(version));
        }
    }

    #[test]
    fn generates_only_the_target_and_rejects_invalid_input() {
        assert_eq!(
            document("host.example", 3389).unwrap(),
            "full address:s:host.example:3389\r\n"
        );
        assert_eq!(
            document("2001:db8::1", 3390).unwrap(),
            "full address:s:[2001:db8::1]:3390\r\n"
        );
        for invalid in [
            "host\nusername:s:test",
            "host:3389",
            "/admin",
            "https://example.org",
            "bad..host",
        ] {
            assert_eq!(document(invalid, 3389), Err(LaunchError::InvalidHost));
        }
        assert_eq!(document("host", 0), Err(LaunchError::InvalidPort));
    }

    #[test]
    fn unregistered_app_does_not_create_a_document_and_failed_open_cleans_up() {
        let root = test_directory();
        let old = std::fs::read_dir(&root).unwrap().count();
        assert_eq!(
            handoff(&root, "host", 3389, || Ok(false), |_| panic!()),
            Err(LaunchError::ClientMissing)
        );
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), old);
        assert_eq!(
            handoff(
                &root,
                "host",
                3389,
                || Ok(true),
                |path| {
                    assert_eq!(
                        std::fs::read_to_string(path).unwrap(),
                        "full address:s:host:3389\r\n"
                    );
                    Err(LaunchError::Failed)
                }
            ),
            Err(LaunchError::Failed)
        );
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), old);
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn successful_handoff_preserves_the_file_for_deferred_reads_then_expires_only_its_files() {
        let root = test_directory();
        let path = handoff(&root, "host", 3389, || Ok(true), |_| Ok(())).unwrap();
        let unrelated = root.join("user-file.rdp");
        std::fs::write(&unrelated, "").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "full address:s:host:3389\r\n"
        );
        cleanup_expired(&root, SystemTime::now()).unwrap();
        assert!(path.exists());
        cleanup_expired(&root, SystemTime::now() + FILE_LIFETIME).unwrap();
        assert!(!path.exists());
        assert!(unrelated.exists());
        std::fs::remove_file(unrelated).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
