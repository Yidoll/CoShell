use super::{read_password, Error, RdpLogin, RdpProfile};
use coshell_platform::secret_store::{Secret, SecretStore};
use serde::Deserialize;
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard, Weak,
    },
};

pub(super) const UNAVAILABLE: Error = "RDP_CREDENTIAL_STORE_UNAVAILABLE";

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Endpoint {
    host: String,
    port: u16,
}

impl Endpoint {
    pub(crate) fn new(host: &str, port: u16) -> Self {
        let host = host.parse::<IpAddr>().map_or_else(
            |_| host.trim_end_matches('.').to_ascii_lowercase(),
            |ip| ip.to_string(),
        );
        Self { host, port }
    }
}

#[derive(Default)]
pub(super) struct CredentialVault(Mutex<CredentialState>);

#[derive(Default)]
pub(crate) struct CredentialState {
    store: Option<Arc<dyn SecretStore>>,
    revisions: HashMap<String, Weak<AtomicU64>>,
    rejected: Option<(String, Endpoint)>,
}

pub(super) struct CredentialLease {
    profile_id: String,
    endpoint: Endpoint,
    saves: Arc<AtomicU64>,
}

impl CredentialLease {
    /// Reserve the write order after authentication. A retry can overlap a
    /// previously authenticated credential write on the blocking executor.
    pub(super) fn begin_save(&self) -> u64 {
        self.saves.fetch_add(1, Ordering::AcqRel) + 1
    }
}

impl CredentialVault {
    pub(super) fn set_store(&self, store: Arc<dyn SecretStore>) {
        if let Ok(mut state) = self.0.lock() {
            state.store = Some(store);
        }
    }

    pub(super) fn lock(&self) -> Result<MutexGuard<'_, CredentialState>, Error> {
        self.0.lock().map_err(|_| UNAVAILABLE)
    }

    pub(super) fn load(&self, lease: &CredentialLease) -> Result<Option<RdpLogin>, Error> {
        let state = self.lock()?;
        if !state.owns(lease)
            || state.rejected.as_ref().is_some_and(|(id, endpoint)| {
                id == &lease.profile_id && endpoint == &lease.endpoint
            })
        {
            return Ok(None);
        }
        let store = state.store.as_ref().ok_or(UNAVAILABLE)?;
        store
            .get(&key(&lease.profile_id))
            .map_err(|_| UNAVAILABLE)?
            .map(|secret| {
                let value: Stored =
                    serde_json::from_slice(secret.expose()).map_err(|_| UNAVAILABLE)?;
                if value.host != lease.endpoint.host || value.port != lease.endpoint.port {
                    return Ok(None);
                }
                Ok(Some(RdpLogin {
                    username: value.username,
                    password: value.password,
                    save: false,
                }))
            })
            .transpose()
            .map(Option::flatten)
    }

    pub(super) fn rejected(&self, lease: &CredentialLease) {
        if let Ok(mut state) = self.lock() {
            if state.owns(lease) {
                state.rejected = Some((lease.profile_id.clone(), lease.endpoint.clone()));
            }
        }
    }

    pub(super) fn save(
        &self,
        lease: &CredentialLease,
        order: u64,
        secret: &Secret,
    ) -> Result<(), Error> {
        let mut state = self.lock()?;
        if state.owns(lease) && lease.saves.load(Ordering::Acquire) == order {
            let store = state.store.as_ref().ok_or(UNAVAILABLE)?;
            store
                .set(&key(&lease.profile_id), secret)
                .map_err(|_| UNAVAILABLE)?;
            if state
                .rejected
                .as_ref()
                .is_some_and(|(id, _)| id == &lease.profile_id)
            {
                state.rejected = None;
            }
        }
        Ok(())
    }
}

impl CredentialState {
    #[cfg(target_os = "macos")]
    pub(crate) fn remove_if_configured(&mut self, profile_id: &str) -> Result<(), Error> {
        if self.store.is_some() {
            self.remove(profile_id)?;
        }
        Ok(())
    }

    pub(super) fn lease(&mut self, profile: &RdpProfile) -> Arc<CredentialLease> {
        self.revisions
            .retain(|_, revision| revision.strong_count() > 0);
        let revision = self.revisions.entry(profile.id.clone()).or_default();
        let saves = revision.upgrade().unwrap_or_else(|| {
            let saves = Arc::new(AtomicU64::default());
            *revision = Arc::downgrade(&saves);
            saves
        });
        Arc::new(CredentialLease {
            profile_id: profile.id.clone(),
            endpoint: Endpoint::new(&profile.host, profile.port),
            saves,
        })
    }

    fn owns(&self, lease: &CredentialLease) -> bool {
        self.revisions
            .get(&lease.profile_id)
            .is_some_and(|revision| std::ptr::eq(revision.as_ptr(), Arc::as_ptr(&lease.saves)))
    }

    pub(crate) fn remove(&mut self, profile_id: &str) -> Result<(), Error> {
        let store = self.store.as_ref().ok_or(UNAVAILABLE)?;
        store.delete(&key(profile_id)).map_err(|_| UNAVAILABLE)?;
        self.revisions.remove(profile_id);
        if self
            .rejected
            .as_ref()
            .is_some_and(|(id, _)| id == profile_id)
        {
            self.rejected = None;
        }
        Ok(())
    }
}

fn key(profile_id: &str) -> String {
    format!("rdp-login:{profile_id}")
}

#[derive(Deserialize)]
struct Stored {
    host: String,
    port: u16,
    username: String,
    #[serde(deserialize_with = "read_password")]
    password: zeroize::Zeroizing<String>,
}

pub(super) fn encode(lease: &CredentialLease, login: &RdpLogin) -> Result<Secret, Error> {
    #[derive(serde::Serialize)]
    struct StoredRef<'a> {
        host: &'a str,
        port: u16,
        username: &'a str,
        password: &'a str,
    }
    serde_json::to_vec(&StoredRef {
        host: &lease.endpoint.host,
        port: lease.endpoint.port,
        username: &login.username,
        password: &login.password,
    })
    .map(Secret::new)
    .map_err(|_| UNAVAILABLE)
}
