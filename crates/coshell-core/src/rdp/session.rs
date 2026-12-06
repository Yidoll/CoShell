//! Admission, window ownership, and interactive authentication for desktop RDP.
#[cfg(any(test, target_os = "macos"))]
mod credentials;
#[cfg(test)]
mod tests;

#[cfg(any(test, target_os = "macos"))]
use super::{validate_id, validate_target, RdpProfile};
#[cfg(target_os = "macos")]
use coshell_platform::secret_store::SecretStore;
use coshell_rdp::Command;
pub use coshell_rdp::{Frame as RdpFrame, Input as RdpInput};
#[cfg(any(test, target_os = "macos"))]
pub(crate) use credentials::Endpoint;
#[cfg(any(test, target_os = "macos"))]
use credentials::{CredentialLease, CredentialState, CredentialVault};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
#[cfg(any(test, target_os = "macos"))]
use std::{future::Future, time::Duration};
use tokio::sync::{mpsc, oneshot, watch};
use zeroize::Zeroizing;

type Error = &'static str;
const CLOSED: Error = "RDP_SESSION_CLOSED";
#[cfg(any(test, target_os = "macos"))]
const BUSY: Error = "RDP_SESSION_BUSY";
const FORBIDDEN: Error = "RDP_SESSION_FORBIDDEN";
const INTERNAL: Error = "RDP_SESSION_FAILED";
const INVALID_STATE: Error = "RDP_INVALID_STATE";
const CERTIFICATE_INVALID: Error = "RDP_CERTIFICATE_INVALID";
const AUTH_FAILED: Error = "RDP_AUTH_FAILED";
#[cfg(any(test, target_os = "macos"))]
const TIMEOUT: Error = "RDP_CONNECT_TIMEOUT";
#[cfg(any(test, target_os = "macos"))]
const COMMAND_LIMIT: usize = 128;
#[cfg(any(test, target_os = "macos"))]
const USER_RESPONSE_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Clone, Default)]
pub struct RdpSessions {
    current: Arc<Mutex<Option<Slot>>>,
    #[cfg(any(test, target_os = "macos"))]
    credentials: Arc<CredentialVault>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RdpConnect {
    pub session_id: String,
    pub reused: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RdpSessionEvent {
    Connecting {
        session_id: String,
    },
    Certificate {
        session_id: String,
        target: String,
        reason: &'static str,
        fingerprint: String,
    },
    Login {
        session_id: String,
    },
    Connected {
        session_id: String,
    },
    Disconnected {
        session_id: String,
    },
    Failed {
        session_id: String,
        code: Error,
    },
    Warning {
        session_id: String,
        code: Error,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RdpLogin {
    pub username: String,
    #[serde(deserialize_with = "read_password")]
    pub password: Zeroizing<String>,
    pub save: bool,
}

fn read_password<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Zeroizing<String>, D::Error> {
    String::deserialize(deserializer).map(Zeroizing::new)
}

struct Slot {
    id: String,
    owner: String,
    #[cfg(any(test, target_os = "macos"))]
    profile_id: String,
    #[cfg(any(test, target_os = "macos"))]
    endpoint: Endpoint,
    phase: Phase,
    commands: mpsc::Sender<Command>,
    cancel: watch::Sender<bool>,
    closed: watch::Receiver<bool>,
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
enum Phase {
    Connecting,
    Certificate {
        fingerprint: String,
        reply: oneshot::Sender<bool>,
    },
    Login(oneshot::Sender<RdpLogin>),
    Authenticating,
    Connected,
    Closing,
}

impl Slot {
    fn cancel(&mut self) -> watch::Receiver<bool> {
        self.phase = Phase::Closing;
        self.cancel.send_replace(true);
        self.closed.clone()
    }
}

impl RdpSessions {
    #[cfg(target_os = "macos")]
    pub(crate) fn set_store(&mut self, store: Arc<dyn SecretStore>) {
        self.credentials.set_store(store);
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn edit_profile<T>(
        &self,
        run: impl FnOnce(&mut CredentialState) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut credentials = self.credentials.lock()?;
        run(&mut credentials)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn begin_locked(
        &self,
        credentials: &mut CredentialState,
        owner: &str,
        profile: RdpProfile,
        on_event: impl Fn(RdpSessionEvent) + Send + Sync + 'static,
        on_frame: impl Fn(RdpFrame) + Send + Sync + 'static,
    ) -> Result<RdpConnect, Error> {
        self.begin_with(
            credentials,
            owner,
            profile,
            on_event,
            move |run, commands| async move { run.connect(commands, on_frame).await },
        )
    }

    #[cfg(any(test, target_os = "macos"))]
    fn begin_with<F>(
        &self,
        credentials: &mut CredentialState,
        owner: &str,
        profile: RdpProfile,
        on_event: impl Fn(RdpSessionEvent) + Send + Sync + 'static,
        worker: impl FnOnce(Run, mpsc::Receiver<Command>) -> F + Send + 'static,
    ) -> Result<RdpConnect, Error>
    where
        F: Future<Output = Result<(), Error>> + Send + 'static,
    {
        validate_id(&profile.id).map_err(|_| "RDP_INVALID_ID")?;
        validate_target(&profile.host, profile.port).map_err(|error| {
            if error == "RDP_INVALID_HOST" {
                "RDP_INVALID_HOST"
            } else {
                "RDP_INVALID_PORT"
            }
        })?;
        let endpoint = Endpoint::new(&profile.host, profile.port);
        let mut current = self.current.lock().map_err(|_| INTERNAL)?;
        if let Some(slot) = current.as_ref() {
            if slot.profile_id == profile.id {
                if slot.owner != owner {
                    return Err(FORBIDDEN);
                }
                if slot.endpoint == endpoint && !matches!(slot.phase, Phase::Closing) {
                    return Ok(RdpConnect {
                        session_id: slot.id.clone(),
                        reused: true,
                    });
                }
            }
            return Err(BUSY);
        }

        let mut nonce = [0u8; 24];
        getrandom::getrandom(&mut nonce).map_err(|_| INTERNAL)?;
        let id: String = nonce.iter().map(|byte| format!("{byte:02x}")).collect();
        let connection = RdpConnect {
            session_id: id.clone(),
            reused: false,
        };
        let (cancel, mut cancellation) = watch::channel(false);
        let (done, closed) = watch::channel(false);
        let (commands, incoming) = mpsc::channel(COMMAND_LIMIT);
        let on_event: Arc<dyn Fn(RdpSessionEvent) + Send + Sync> = Arc::new(on_event);
        *current = Some(Slot {
            id: id.clone(),
            owner: owner.into(),
            profile_id: profile.id.clone(),
            endpoint,
            phase: Phase::Connecting,
            commands,
            cancel,
            closed,
        });
        drop(current);

        let lease = credentials.lease(&profile);
        let run = Run {
            id: id.clone(),
            profile,
            lease,
            sessions: self.clone(),
            on_event: on_event.clone(),
        };
        let finish = Finish {
            id: id.clone(),
            sessions: self.clone(),
            done,
        };
        tokio::spawn(async move {
            on_event(RdpSessionEvent::Connecting {
                session_id: id.clone(),
            });
            let result = tokio::select! {
                biased;
                _ = cancellation.changed() => Ok(()),
                result = worker(run, incoming) => result,
            };
            finish.remove();
            on_event(match result {
                Ok(()) => RdpSessionEvent::Disconnected { session_id: id },
                Err(code) => RdpSessionEvent::Failed {
                    session_id: id,
                    code,
                },
            });
            drop(finish);
        });
        Ok(connection)
    }

    pub fn authorize(&self, owner: &str, id: &str) -> Result<(), Error> {
        self.with_owned(owner, id, |_| Ok(()))
    }

    pub fn confirm(
        &self,
        owner: &str,
        id: &str,
        fingerprint: &str,
        accepted: bool,
    ) -> Result<(), Error> {
        self.with_owned(owner, id, |slot| {
            let Phase::Certificate {
                fingerprint: expected,
                ..
            } = &slot.phase
            else {
                return Err(INVALID_STATE);
            };
            if expected != fingerprint {
                return Err(CERTIFICATE_INVALID);
            }
            let Phase::Certificate { reply, .. } =
                std::mem::replace(&mut slot.phase, Phase::Connecting)
            else {
                unreachable!()
            };
            reply.send(accepted).map_err(|_| CLOSED)
        })
    }

    pub fn login(&self, owner: &str, id: &str, login: RdpLogin) -> Result<(), Error> {
        self.with_owned(owner, id, |slot| {
            if login.username.trim().is_empty()
                || login.username.contains('\0')
                || login.password.contains('\0')
            {
                return Err(AUTH_FAILED);
            }
            if !matches!(slot.phase, Phase::Login(_)) {
                return Err(INVALID_STATE);
            }
            let Phase::Login(reply) = std::mem::replace(&mut slot.phase, Phase::Authenticating)
            else {
                unreachable!()
            };
            reply.send(login).map_err(|_| CLOSED)
        })
    }

    pub async fn input(&self, owner: &str, id: &str, input: RdpInput) -> Result<(), Error> {
        self.command(owner, id, Command::Input(input)).await
    }

    pub async fn refresh(&self, owner: &str, id: &str) -> Result<(), Error> {
        self.command(owner, id, Command::Refresh).await
    }

    async fn command(&self, owner: &str, id: &str, command: Command) -> Result<(), Error> {
        let sender = self.with_owned(owner, id, |slot| {
            if !matches!(slot.phase, Phase::Connected) {
                return Err(INVALID_STATE);
            }
            Ok(slot.commands.clone())
        })?;
        sender.send(command).await.map_err(|_| CLOSED)
    }

    pub async fn disconnect(&self, owner: &str, id: &str) -> Result<(), Error> {
        let closed = {
            let mut current = self.current.lock().map_err(|_| INTERNAL)?;
            let Some(slot) = current.as_mut().filter(|slot| slot.id == id) else {
                return Ok(());
            };
            if slot.owner != owner {
                return Err(FORBIDDEN);
            }
            slot.cancel()
        };
        wait_closed(closed).await;
        Ok(())
    }

    pub async fn disconnect_owner(&self, owner: &str) {
        let closed = self.current.lock().ok().and_then(|mut current| {
            current
                .as_mut()
                .filter(|slot| slot.owner == owner)
                .map(Slot::cancel)
        });
        if let Some(closed) = closed {
            wait_closed(closed).await;
        }
    }

    pub fn cancel_all(&self) {
        if let Ok(mut current) = self.current.lock() {
            if let Some(slot) = current.as_mut() {
                slot.cancel();
            }
        }
    }

    fn with_owned<T>(
        &self,
        owner: &str,
        id: &str,
        run: impl FnOnce(&mut Slot) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut current = self.current.lock().map_err(|_| INTERNAL)?;
        let slot = current
            .as_mut()
            .filter(|slot| slot.id == id)
            .ok_or(CLOSED)?;
        if slot.owner != owner {
            return Err(FORBIDDEN);
        }
        if matches!(slot.phase, Phase::Closing) {
            return Err(CLOSED);
        }
        run(slot)
    }
}

async fn wait_closed(mut closed: watch::Receiver<bool>) {
    let _ = closed.wait_for(|closed| *closed).await;
}

#[cfg(any(test, target_os = "macos"))]
struct Finish {
    id: String,
    sessions: RdpSessions,
    done: watch::Sender<bool>,
}

#[cfg(any(test, target_os = "macos"))]
impl Finish {
    fn remove(&self) {
        if let Ok(mut current) = self.sessions.current.lock() {
            if current.as_ref().is_some_and(|slot| slot.id == self.id) {
                *current = None;
            }
        }
    }
}

#[cfg(any(test, target_os = "macos"))]
impl Drop for Finish {
    fn drop(&mut self) {
        self.remove();
        self.done.send_replace(true);
    }
}

#[cfg(any(test, target_os = "macos"))]
struct Run {
    id: String,
    profile: RdpProfile,
    lease: Arc<CredentialLease>,
    sessions: RdpSessions,
    on_event: Arc<dyn Fn(RdpSessionEvent) + Send + Sync>,
}

#[cfg(any(test, target_os = "macos"))]
impl Run {
    fn advance(&self, phase: Phase) -> Result<(), Error> {
        let mut current = self.sessions.current.lock().map_err(|_| INTERNAL)?;
        let slot = current
            .as_mut()
            .filter(|slot| slot.id == self.id && !matches!(slot.phase, Phase::Closing))
            .ok_or(CLOSED)?;
        slot.phase = phase;
        Ok(())
    }

    async fn certificate(
        &self,
        fingerprint: String,
        reason: &'static str,
    ) -> Result<String, Error> {
        let (reply, decision) = oneshot::channel();
        self.advance(Phase::Certificate {
            fingerprint: fingerprint.clone(),
            reply,
        })?;
        let host = &self.profile.host;
        let port = self.profile.port;
        let target = if host.contains(':') {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        };
        (self.on_event)(RdpSessionEvent::Certificate {
            session_id: self.id.clone(),
            target,
            fingerprint: fingerprint.clone(),
            reason,
        });
        if user_response(decision).await? {
            Ok(fingerprint)
        } else {
            Err(CERTIFICATE_INVALID)
        }
    }

    async fn manual_login(&self) -> Result<RdpLogin, Error> {
        let (reply, login) = oneshot::channel();
        self.advance(Phase::Login(reply))?;
        (self.on_event)(RdpSessionEvent::Login {
            session_id: self.id.clone(),
        });
        user_response(login).await
    }

    #[cfg(target_os = "macos")]
    async fn connect(
        &self,
        commands: mpsc::Receiver<Command>,
        on_frame: impl Fn(RdpFrame) + Send,
    ) -> Result<(), Error> {
        let pending = coshell_rdp::connect(&self.profile.host, self.profile.port)
            .await
            .map_err(|error| error.code())?;
        let approved = if let Some(warning) = pending.certificate_warning() {
            let reason = match warning.reason {
                coshell_rdp::CertificateReason::Untrusted => "untrusted",
                coshell_rdp::CertificateReason::NameMismatch => "nameMismatch",
            };
            Some(
                self.certificate(warning.fingerprint.clone(), reason)
                    .await?,
            )
        } else {
            None
        };
        let authorized = pending
            .authorize(approved.as_deref())
            .map_err(|error| error.code())?;
        let vault = self.sessions.credentials.clone();
        let lookup = self.lease.clone();
        let saved = tokio::task::spawn_blocking(move || vault.load(&lookup))
            .await
            .map_err(|_| credentials::UNAVAILABLE)?;
        let (login, used_saved) = match saved {
            Ok(Some(login)) => {
                self.advance(Phase::Authenticating)?;
                (login, true)
            }
            Ok(None) => (self.manual_login().await?, false),
            Err(code) => {
                (self.on_event)(RdpSessionEvent::Warning {
                    session_id: self.id.clone(),
                    code,
                });
                (self.manual_login().await?, false)
            }
        };
        let to_store = login
            .save
            .then(|| credentials::encode(&self.lease, &login))
            .transpose();
        let active = authorized
            .login(coshell_rdp::Credentials {
                username: login.username,
                password: login.password,
            })
            .await
            .map_err(|error| {
                let code = error.code();
                if used_saved && code == AUTH_FAILED {
                    self.sessions.credentials.rejected(&self.lease);
                }
                code
            })?;
        let vault = self.sessions.credentials.clone();
        let lease = self.lease.clone();
        let pending_save = to_store.map(|secret| {
            secret.map(|secret| {
                let order = lease.begin_save();
                tokio::task::spawn_blocking(move || vault.save(&lease, order, &secret))
            })
        });
        self.advance(Phase::Connected)?;
        (self.on_event)(RdpSessionEvent::Connected {
            session_id: self.id.clone(),
        });
        let save = async {
            let result = match pending_save {
                Ok(Some(task)) => task.await.unwrap_or(Err(credentials::UNAVAILABLE)),
                Ok(None) => Ok(()),
                Err(code) => Err(code),
            };
            if let Err(code) = result {
                (self.on_event)(RdpSessionEvent::Warning {
                    session_id: self.id.clone(),
                    code,
                });
            }
        };
        let run = active.run(commands, on_frame);
        tokio::pin!(save, run);
        tokio::select! {
            result = &mut run => result.map_err(|error| error.code()),
            () = &mut save => run.await.map_err(|error| error.code()),
        }
    }
}

#[cfg(any(test, target_os = "macos"))]
async fn user_response<T>(response: oneshot::Receiver<T>) -> Result<T, Error> {
    tokio::time::timeout(USER_RESPONSE_TIMEOUT, response)
        .await
        .map_err(|_| TIMEOUT)?
        .map_err(|_| CLOSED)
}
