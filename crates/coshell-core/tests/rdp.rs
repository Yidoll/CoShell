use coshell_core::{
    desktop_runtime::DesktopRuntime,
    feature_flags::{Feature, FeatureFlags},
    rdp::RdpInput,
};
use rusqlite::Connection;

fn runtime() -> DesktopRuntime {
    DesktopRuntime::from_connection(
        Connection::open_in_memory().unwrap(),
        FeatureFlags::default().with_enabled(Feature::Connections),
    )
    .unwrap()
}

fn input() -> RdpInput {
    RdpInput {
        id: "desktop-1".into(),
        name: " 办公桌面 ".into(),
        host: "server.example".into(),
        port: None,
    }
}

#[tokio::test]
async fn saved_rdp_target_can_be_read_edited_and_deleted_without_a_ssh_record() {
    let runtime = runtime();
    let saved = runtime.rdp_save(input()).await.unwrap();
    assert_eq!(saved.port, 3389);
    assert_eq!(saved.name, "办公桌面");
    assert_eq!(runtime.rdp_get("desktop-1").await.unwrap(), saved);
    assert_eq!(runtime.rdp_list().await.unwrap(), [saved]);
    assert!(runtime.list().await.unwrap().is_empty());

    let changed = RdpInput {
        name: "Windows".into(),
        host: "2001:db8::10".into(),
        port: Some(3390),
        ..input()
    };
    let saved = runtime.rdp_save(changed).await.unwrap();
    assert_eq!(saved.port, 3390);
    assert_eq!(saved.host, "2001:db8::10");
    assert_eq!(runtime.rdp_list().await.unwrap(), [saved]);
    runtime.rdp_delete("desktop-1").await.unwrap();
    assert_eq!(
        runtime.rdp_get("desktop-1").await.unwrap_err(),
        "RDP_NOT_FOUND"
    );
    assert!(runtime.rdp_list().await.unwrap().is_empty());
}

#[tokio::test]
async fn invalid_rdp_target_cannot_be_saved() {
    let runtime = runtime();
    for host in [
        "",
        "-switch",
        " desktop.example",
        "example.com:3389",
        "[2001:db8::10]:3389",
        "https://example.com/",
        "desktop /admin",
        r"server\share",
        "server\n",
        "255.999.1.1",
    ] {
        let attempt = RdpInput {
            host: host.into(),
            ..input()
        };
        assert_eq!(
            runtime.rdp_save(attempt).await.unwrap_err(),
            "RDP_INVALID_HOST",
            "{host:?}"
        );
    }
    assert_eq!(
        runtime
            .rdp_save(RdpInput {
                port: Some(0),
                ..input()
            })
            .await
            .unwrap_err(),
        "RDP_INVALID_PORT"
    );
    assert_eq!(
        runtime
            .rdp_save(RdpInput {
                name: " ".into(),
                ..input()
            })
            .await
            .unwrap_err(),
        "RDP_INVALID_NAME"
    );
    assert_eq!(
        runtime
            .rdp_save(RdpInput {
                id: " ".into(),
                ..input()
            })
            .await
            .unwrap_err(),
        "RDP_INVALID_ID"
    );
    assert!(runtime.rdp_list().await.unwrap().is_empty());
}

#[tokio::test]
async fn corrupt_saved_target_is_rejected_on_read_for_launch() {
    let mut db = Connection::open_in_memory().unwrap();
    coshell_storage::migrate(&mut db).unwrap();
    db.execute(
        "INSERT INTO rdp_connections(id,name,host,port) VALUES ('bad','desktop','/admin',3389)",
        [],
    )
    .unwrap();
    let runtime = DesktopRuntime::from_connection(db, FeatureFlags::default()).unwrap();
    assert_eq!(
        runtime.rdp_get("bad").await.unwrap_err(),
        "RDP_INVALID_HOST"
    );
}
