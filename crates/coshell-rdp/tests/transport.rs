use std::{sync::Arc, time::Duration};

use coshell_rdp::{connect_with_timeout, CertificateReason, Credentials, RdpError};
use ironrdp::{
    core::encode_vec,
    pdu::{
        bitmap::{BitmapData, BitmapUpdateData, Compression},
        fast_path::{
            EncryptionFlags, FastPathHeader, FastPathUpdatePdu, Fragmentation, UpdateCode,
        },
        geometry::InclusiveRectangle,
        nego::SecurityProtocol,
        rdp::client_info,
    },
};
use ironrdp_acceptor::{Acceptor, BeginResult, DesktopSize};
use ironrdp_tokio::{FramedWrite as _, TokioFramed};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use tokio_rustls::{
    rustls::{self, pki_types::PrivatePkcs8KeyDer, ServerConfig},
    TlsAcceptor,
};
use x509_cert::{der::Decode, Certificate};
use zeroize::Zeroizing;

#[tokio::test]
async fn connects_to_custom_port_and_times_out_waiting_for_negotiation() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut version = [0];
        stream.read_exact(&mut version).await.unwrap();
        assert_eq!(version, [3], "client should send X.224 connection request");
        let mut remaining = Vec::new();
        stream.read_to_end(&mut remaining).await.unwrap();
        assert!(!remaining.is_empty());
    });
    let result = connect_with_timeout("127.0.0.1", port, Duration::from_millis(250)).await;
    assert!(matches!(result, Err(RdpError::ConnectTimeout)));
    tokio::time::timeout(Duration::from_secs(1), server)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn dropping_connect_attempt_closes_the_underlying_transport() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let attempt = tokio::spawn(connect_with_timeout(
        "127.0.0.1",
        port,
        Duration::from_secs(10),
    ));
    let (mut stream, _) = tokio::time::timeout(Duration::from_secs(2), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut version = [0];
    stream.read_exact(&mut version).await.unwrap();
    attempt.abort();
    assert!(attempt.await.is_err());
    let mut remaining = Vec::new();
    tokio::time::timeout(Duration::from_secs(1), stream.read_to_end(&mut remaining))
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn an_untrusted_peer_receives_no_application_data_until_approved() {
    let (port, server) = tls_server(false).await;
    let pending = connect_with_timeout("127.0.0.1", port, Duration::from_secs(3))
        .await
        .unwrap();
    let warning = pending.certificate_warning().unwrap();
    assert_eq!(warning.reason, CertificateReason::Untrusted);
    assert_eq!(warning.fingerprint.len(), 64);
    assert!(matches!(
        pending.authorize(Some("different fingerprint")),
        Err(RdpError::CertificateInvalid)
    ));
    let mut stream = server.await.unwrap().unwrap();
    let mut byte = [0];
    let result = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut byte))
        .await
        .unwrap();
    assert!(!matches!(result, Ok(1)), "peer received application data");
}

#[tokio::test]
async fn expired_leaf_is_rejected_even_if_its_issuer_is_also_untrusted() {
    let (port, server) = tls_server(true).await;
    let result = connect_with_timeout("127.0.0.1", port, Duration::from_secs(3)).await;
    assert!(matches!(result, Err(RdpError::CertificateInvalid)));
    server.await.unwrap().unwrap_err();
}

#[tokio::test]
async fn authorized_nla_session_decodes_bitmap_and_closes_on_command_drop() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tls, public_key) = tls_acceptor(false);
    let server = async {
        let (stream, _) = listener.accept().await.unwrap();
        let mut acceptor = Acceptor::new(
            SecurityProtocol::HYBRID | SecurityProtocol::HYBRID_EX,
            DesktopSize {
                width: 1920,
                height: 1080,
            },
            Vec::new(),
            Some(client_info::Credentials {
                username: "FixtureUser".into(),
                password: "fixture-password".into(),
                domain: None,
            }),
        );
        let BeginResult::ShouldUpgrade(stream) =
            ironrdp_acceptor::accept_begin(TokioFramed::new(stream), &mut acceptor)
                .await
                .unwrap()
        else {
            panic!("expected TLS upgrade");
        };
        let mut secured = TokioFramed::new(tls.accept(stream).await.unwrap());
        acceptor.mark_security_upgrade_as_done();
        ironrdp_acceptor::accept_credssp(
            &mut secured,
            &mut acceptor,
            "localhost".to_owned().into(),
            public_key,
            None,
            None,
        )
        .await
        .unwrap();
        let (mut secured, _) = ironrdp_acceptor::accept_finalize(secured, &mut acceptor)
            .await
            .unwrap();
        secured.write_all(&bitmap_pdu()).await.unwrap();
        while secured.read_pdu().await.is_ok() {}
    };
    let client = tokio::spawn(async move {
        let pending = connect_with_timeout("127.0.0.1", port, Duration::from_secs(3))
            .await
            .unwrap();
        let fingerprint = pending.certificate_warning().unwrap().fingerprint.clone();
        let active = pending
            .authorize(Some(&fingerprint))
            .unwrap()
            .login(Credentials {
                username: "FixtureUser".into(),
                password: Zeroizing::new("fixture-password".into()),
            })
            .await
            .unwrap();
        let (commands, input) = tokio::sync::mpsc::channel(1);
        let mut commands = Some(commands);
        let mut got_bitmap = false;
        active
            .run(input, |frame| {
                if (frame.x, frame.y, frame.region_width, frame.region_height) == (1, 1, 2, 1) {
                    assert_eq!(frame.rgba, [255, 0, 0, 255, 255, 0, 0, 255]);
                    got_bitmap = true;
                    commands.take();
                }
            })
            .await
            .unwrap();
        assert!(got_bitmap);
    });
    tokio::time::timeout(Duration::from_secs(10), async {
        let ((), client) = tokio::join!(server, client);
        client.unwrap();
    })
    .await
    .unwrap();
}

fn bitmap_pdu() -> Vec<u8> {
    let bitmap = encode_vec(&BitmapUpdateData {
        rectangles: vec![BitmapData {
            rectangle: InclusiveRectangle {
                left: 1,
                top: 1,
                right: 2,
                bottom: 1,
            },
            width: 2,
            height: 1,
            bits_per_pixel: 16,
            compression_flags: Compression::empty(),
            compressed_data_header: None,
            bitmap_data: &[0x00, 0xf8, 0x00, 0xf8],
        }],
    })
    .unwrap();
    let update = encode_vec(&FastPathUpdatePdu {
        fragmentation: Fragmentation::Single,
        update_code: UpdateCode::Bitmap,
        compression_flags: None,
        compression_type: None,
        data: &bitmap,
    })
    .unwrap();
    let mut pdu = encode_vec(&FastPathHeader::new(EncryptionFlags::empty(), update.len())).unwrap();
    pdu.extend(update);
    pdu
}

async fn tls_server(
    expired: bool,
) -> (
    u16,
    JoinHandle<std::io::Result<tokio_rustls::server::TlsStream<TcpStream>>>,
) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tls, _) = tls_acceptor(expired);
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await?;
        let mut header = [0; 4];
        stream.read_exact(&mut header).await?;
        let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
        let mut rest = vec![0; length - header.len()];
        stream.read_exact(&mut rest).await?;
        // TPKT and X.224 Connection Confirm with an RDP_NEG_RSP selecting NLA.
        stream
            .write_all(&[3, 0, 0, 19, 14, 0xd0, 0, 0, 0, 0, 0, 2, 0, 8, 0, 2, 0, 0, 0])
            .await?;
        tls.accept(stream).await
    });
    (port, server)
}

fn tls_acceptor(expired: bool) -> (TlsAcceptor, Vec<u8>) {
    let mut cert_params = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()]).unwrap();
    if expired {
        cert_params.not_after = rcgen::date_time_ymd(2001, 1, 1);
    }
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = cert_params.self_signed(&key).unwrap();
    let public_key = Certificate::from_der(cert.der())
        .unwrap()
        .tbs_certificate
        .subject_public_key_info
        .subject_public_key
        .as_bytes()
        .unwrap()
        .to_vec();
    let config =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone()],
                PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )
            .unwrap();
    (TlsAcceptor::from(Arc::new(config)), public_key)
}
