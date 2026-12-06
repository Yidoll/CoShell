use super::*;
use coshell_platform::secret_store::{Secret, SecretError, SecretStore};
use std::collections::HashMap;

fn profile(id: &str) -> RdpProfile {
    RdpProfile {
        id: id.into(),
        name: "Windows".into(),
        host: "desktop.example".into(),
        port: 3390,
    }
}

fn login(save: bool) -> RdpLogin {
    RdpLogin {
        username: "EXAMPLE\\user".into(),
        password: Zeroizing::new("a password".into()),
        save,
    }
}

async fn next_event(receiver: &mut mpsc::UnboundedReceiver<RdpSessionEvent>) -> RdpSessionEvent {
    tokio::time::timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("session did not signal")
        .expect("session event stream closed early")
}

#[tokio::test]
async fn single_slot_merges_same_target_and_excludes_other_targets_and_windows() {
    let sessions = RdpSessions::default();
    let (events, mut replies) = mpsc::unbounded_channel();
    let start = |owner, id| {
        let events = events.clone();
        sessions.begin_with(
            &mut *sessions.credentials.lock().unwrap(),
            owner,
            profile(id),
            move |event| {
                let _ = events.send(event);
            },
            |_, _| std::future::pending(),
        )
    };
    let pending = start("main", "one").unwrap();
    assert!(!pending.reused);
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Connecting { .. }
    ));
    assert_eq!(start("second", "one").unwrap_err(), FORBIDDEN);
    assert_eq!(start("main", "two").unwrap_err(), BUSY);
    let same = start("main", "one").unwrap();
    assert_eq!(pending.session_id, same.session_id);
    assert!(same.reused);
    let restart_edited = |host: &str, port: u16| {
        sessions.begin_with(
            &mut *sessions.credentials.lock().unwrap(),
            "main",
            RdpProfile {
                host: host.into(),
                port,
                ..profile("one")
            },
            |_| {},
            |_, _| std::future::pending(),
        )
    };
    let same_endpoint = restart_edited("DESKTOP.EXAMPLE.", 3390).unwrap();
    assert_eq!(pending.session_id, same_endpoint.session_id);
    assert_eq!(restart_edited("desktop.example", 3391).unwrap_err(), BUSY);
    assert_eq!(
        sessions
            .disconnect("second", &pending.session_id)
            .await
            .unwrap_err(),
        FORBIDDEN
    );
    sessions
        .disconnect("main", &pending.session_id)
        .await
        .unwrap();
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Disconnected { .. }
    ));
    let restarted = start("main", "one").unwrap();
    assert_ne!(pending.session_id, restarted.session_id);
    assert_eq!(sessions.authorize("main", &pending.session_id), Err(CLOSED));
    sessions.disconnect_owner("main").await;
}

#[tokio::test]
async fn authentication_starts_only_after_the_current_certificate_is_explicitly_accepted() {
    let sessions = RdpSessions::default();
    let (events, mut replies) = mpsc::unbounded_channel();
    let connection = sessions
        .begin_with(
            &mut *sessions.credentials.lock().unwrap(),
            "main",
            profile("one"),
            move |event| {
                let _ = events.send(event);
            },
            |run, _| async move {
                assert_eq!(run.certificate("abc".into(), "untrusted").await?, "abc");
                assert_eq!(run.manual_login().await?.username, "EXAMPLE\\user");
                assert!(matches!(
                    run.sessions.credentials.load(&run.lease),
                    Err(credentials::UNAVAILABLE)
                ));
                Ok(())
            },
        )
        .unwrap();
    let id = &connection.session_id;
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Connecting { .. }
    ));
    assert!(matches!(next_event(&mut replies).await,
        RdpSessionEvent::Certificate { target, fingerprint, .. }
        if target == "desktop.example:3390" && fingerprint == "abc"
    ));
    assert_eq!(sessions.login("main", id, login(false)), Err(INVALID_STATE));
    assert_eq!(sessions.confirm("second", id, "abc", true), Err(FORBIDDEN));
    assert_eq!(
        sessions.confirm("main", id, "changed", true),
        Err(CERTIFICATE_INVALID)
    );
    sessions.confirm("main", id, "abc", true).unwrap();
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Login { .. }
    ));
    assert_eq!(
        sessions.confirm("main", id, "abc", true),
        Err(INVALID_STATE)
    );
    sessions.login("main", id, login(false)).unwrap();
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Disconnected { .. }
    ));
}

#[tokio::test]
async fn active_input_and_refresh_are_ordered_even_when_the_queue_fills() {
    let sessions = RdpSessions::default();
    let (events, mut replies) = mpsc::unbounded_channel();
    let (ready, start_reading) = oneshot::channel();
    let connection = sessions
        .begin_with(
            &mut *sessions.credentials.lock().unwrap(),
            "main",
            profile("one"),
            move |event| {
                let _ = events.send(event);
            },
            move |run, mut commands| async move {
                assert!(matches!(run.advance(Phase::Connected), Ok(())));
                (run.on_event)(RdpSessionEvent::Connected {
                    session_id: run.id.clone(),
                });
                start_reading.await.unwrap();
                for _ in 0..COMMAND_LIMIT {
                    assert!(matches!(
                        commands.recv().await,
                        Some(Command::Input(RdpInput::PointerMove { x: 7, y: 9 }))
                    ));
                }
                assert!(matches!(commands.recv().await, Some(Command::Refresh)));
                Ok(())
            },
        )
        .unwrap();
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Connecting { .. }
    ));
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Connected { .. }
    ));
    let id = &connection.session_id;
    assert_eq!(sessions.refresh("second", id).await, Err(FORBIDDEN));
    for _ in 0..COMMAND_LIMIT {
        sessions
            .input("main", id, RdpInput::PointerMove { x: 7, y: 9 })
            .await
            .unwrap();
    }
    let refresh = sessions.refresh("main", id);
    tokio::pin!(refresh);
    assert!(tokio::time::timeout(Duration::ZERO, &mut refresh)
        .await
        .is_err());
    ready.send(()).unwrap();
    refresh.await.unwrap();
    assert!(matches!(
        next_event(&mut replies).await,
        RdpSessionEvent::Disconnected { .. }
    ));
}

#[tokio::test]
async fn reject_or_cancel_certificate_without_offering_login() {
    for cancel in [false, true] {
        let sessions = RdpSessions::default();
        let (events, mut replies) = mpsc::unbounded_channel();
        let connection = sessions
            .begin_with(
                &mut *sessions.credentials.lock().unwrap(),
                "main",
                RdpProfile {
                    host: "::1".into(),
                    port: 3389,
                    ..profile("one")
                },
                move |event| {
                    let _ = events.send(event);
                },
                |run, _| async move {
                    run.certificate("abc".into(), "untrusted").await?;
                    run.manual_login().await?;
                    Ok(())
                },
            )
            .unwrap();
        next_event(&mut replies).await;
        assert!(
            matches!(next_event(&mut replies).await, RdpSessionEvent::Certificate { target, .. }
            if target == "[::1]:3389")
        );
        if cancel {
            sessions
                .disconnect("main", &connection.session_id)
                .await
                .unwrap();
            assert!(matches!(
                next_event(&mut replies).await,
                RdpSessionEvent::Disconnected { .. }
            ));
        } else {
            sessions
                .confirm("main", &connection.session_id, "abc", false)
                .unwrap();
            assert!(matches!(
                next_event(&mut replies).await,
                RdpSessionEvent::Failed {
                    code: CERTIFICATE_INVALID,
                    ..
                }
            ));
        }
        assert_eq!(
            sessions.authorize("main", &connection.session_id),
            Err(CLOSED)
        );
    }
}

#[derive(Default)]
struct InMemoryStore(Mutex<HashMap<String, Secret>>);

impl SecretStore for InMemoryStore {
    fn set(&self, id: &str, value: &Secret) -> Result<(), SecretError> {
        self.0
            .lock()
            .unwrap()
            .insert(id.into(), Secret::new(value.expose().to_vec()));
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<Secret>, SecretError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .get(id)
            .map(|value| Secret::new(value.expose().to_vec())))
    }

    fn delete(&self, id: &str) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(id);
        Ok(())
    }
}

#[test]
fn keychain_separates_endpoints_and_explicit_removal_revokes_a_pending_save() {
    let vault = CredentialVault::default();
    let profile = profile("one");
    let initial = vault.lock().unwrap().lease(&profile);
    assert!(matches!(
        vault.load(&initial),
        Err(credentials::UNAVAILABLE)
    ));
    vault.set_store(Arc::new(InMemoryStore::default()));
    assert!(vault.load(&initial).unwrap().is_none());
    let value = credentials::encode(&initial, &login(true)).unwrap();
    vault.save(&initial, initial.begin_save(), &value).unwrap();
    assert_eq!(
        vault.load(&initial).unwrap().unwrap().username,
        "EXAMPLE\\user"
    );
    vault.rejected(&initial);
    assert!(vault.load(&initial).unwrap().is_none());
    vault.save(&initial, initial.begin_save(), &value).unwrap();

    let changed = vault.lock().unwrap().lease(&RdpProfile {
        port: profile.port + 1,
        ..profile.clone()
    });
    assert!(vault.load(&changed).unwrap().is_none());

    vault.lock().unwrap().remove("one").unwrap();
    vault.save(&initial, initial.begin_save(), &value).unwrap();
    let later = vault.lock().unwrap().lease(&profile);
    assert!(vault.load(&later).unwrap().is_none());
}

#[test]
fn a_new_attempt_does_not_discard_authenticated_credentials_still_saving() {
    let vault = CredentialVault::default();
    vault.set_store(Arc::new(InMemoryStore::default()));
    let profile = profile("one");
    let authenticated = vault.lock().unwrap().lease(&profile);
    let value = credentials::encode(&authenticated, &login(true)).unwrap();
    let first = authenticated.begin_save();
    let retried = vault.lock().unwrap().lease(&profile);
    vault.save(&authenticated, first, &value).unwrap();
    assert_eq!(
        vault.load(&retried).unwrap().unwrap().username,
        "EXAMPLE\\user"
    );
    let second = retried.begin_save();
    let newer = credentials::encode(
        &retried,
        &RdpLogin {
            username: "replacement".into(),
            ..login(true)
        },
    )
    .unwrap();
    vault.save(&retried, second, &newer).unwrap();
    vault.save(&authenticated, first, &value).unwrap();
    assert_eq!(
        vault.load(&retried).unwrap().unwrap().username,
        "replacement"
    );
}
