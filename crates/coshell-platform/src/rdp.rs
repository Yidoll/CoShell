//! Handoff to the Windows Remote Desktop Connection client.

#[cfg(any(windows, test))]
use std::{io, net::Ipv6Addr, path::Path};

#[cfg(any(target_os = "macos", test))]
mod macos;

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchError {
    Unsupported,
    InvalidHost,
    InvalidPort,
    ClientMissing,
    Denied,
    Failed,
}

#[cfg(not(target_os = "macos"))]
pub const fn supported() -> bool {
    cfg!(windows)
}

#[cfg(target_os = "macos")]
pub fn supported() -> bool {
    macos::supported()
}

#[cfg(target_os = "macos")]
pub fn cleanup_expired_handoffs() {
    macos::cleanup();
}

#[cfg(windows)]
pub fn launch(host: &str, port: u16) -> Result<(), LaunchError> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, process::Command};
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    let mut path = [0u16; 260];
    // Windows writes at most the supplied capacity, including the terminator.
    let len = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    if len == 0 || len >= path.len() {
        return Err(LaunchError::Failed);
    }
    let directory = PathBuf::from(OsString::from_wide(&path[..len]));
    launch_from(&directory, host, port, |program, argument| {
        Command::new(program)
            .current_dir(&directory)
            .arg(argument)
            .spawn()
            .map(|_| ())
    })
}

#[cfg(target_os = "macos")]
pub fn launch(host: &str, port: u16) -> Result<(), LaunchError> {
    macos::launch(host, port)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn launch(_host: &str, _port: u16) -> Result<(), LaunchError> {
    Err(LaunchError::Unsupported)
}

#[cfg(any(windows, test))]
fn launch_from(
    directory: &Path,
    host: &str,
    port: u16,
    spawn: impl FnOnce(&Path, &str) -> io::Result<()>,
) -> Result<(), LaunchError> {
    if !directory.is_absolute() {
        return Err(LaunchError::Failed);
    }
    if port == 0 {
        return Err(LaunchError::InvalidPort);
    }
    let target = if let Ok(address) = host.parse::<Ipv6Addr>() {
        format!("/v:[{address}]:{port}")
    } else if host
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
    {
        format!("/v:{host}:{port}")
    } else {
        return Err(LaunchError::InvalidHost);
    };
    spawn(&directory.join("mstsc.exe"), &target).map_err(|error| match error.raw_os_error() {
        Some(2 | 3) => LaunchError::ClientMissing,
        Some(5 | 1260) => LaunchError::Denied,
        _ => LaunchError::Failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn sends_one_target_argument_to_the_system_client() {
        let directory = std::env::current_dir().unwrap();
        for (host, port, expected) in [
            ("server.local", 3389, "/v:server.local:3389"),
            ("192.0.2.10", 3390, "/v:192.0.2.10:3390"),
            ("2001:db8::10", 3391, "/v:[2001:db8::10]:3391"),
        ] {
            let result = launch_from(&directory, host, port, |program, arg| {
                assert_eq!(program, directory.join("mstsc.exe"));
                assert_eq!(arg, expected);
                Ok(())
            });
            assert_eq!(result, Ok(()));
        }
    }

    #[test]
    fn rejects_untrusted_paths_and_argument_delimiters_before_spawning() {
        let directory = std::env::current_dir().unwrap();
        let spawn = |_: &Path, _: &str| panic!("invalid launch reached the process boundary");
        assert_eq!(
            launch_from(&PathBuf::from("relative"), "server", 3389, spawn),
            Err(LaunchError::Failed)
        );
        for input in [
            "server /admin",
            "server:3389",
            "rdp://server",
            "[::1]",
            "abc\r",
            "-flag",
            "a\"b",
        ] {
            assert_eq!(
                launch_from(&directory, input, 3389, spawn),
                Err(LaunchError::InvalidHost),
                "{input:?}"
            );
        }
        assert_eq!(
            launch_from(&directory, "server", 0, spawn),
            Err(LaunchError::InvalidPort)
        );
    }

    #[test]
    fn distinguishes_missing_client_and_denied_launch() {
        let directory = std::env::current_dir().unwrap();
        for (error, expected) in [
            (2, LaunchError::ClientMissing),
            (5, LaunchError::Denied),
            (1260, LaunchError::Denied),
            (193, LaunchError::Failed),
        ] {
            assert_eq!(
                launch_from(&directory, "server", 3389, |_, _| {
                    Err(std::io::Error::from_raw_os_error(error))
                }),
                Err(expected)
            );
        }
    }
}
