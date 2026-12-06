use std::{io, sync::Arc, time::Duration};

use ironrdp::{
    connector::{
        self,
        connection_activation::ConnectionActivationState,
        sspi::{
            self,
            credssp::{
                ClientMode, ClientState, CredSspClient, CredSspMode, EarlyUserAuthResult,
                TsRequest, EARLY_USER_AUTH_RESULT_PDU_SIZE,
            },
            ntlm::NtlmConfig,
            AuthIdentity, NegotiateConfig, Username,
        },
        ClientConnector, ClientConnectorState, ConnectorErrorKind, DesktopSize,
    },
    core::WriteBuf,
    graphics::image_processing::PixelFormat,
    input::Database,
    pdu::{
        gcc::KeyboardType,
        geometry::InclusiveRectangle,
        nego::SecurityProtocol,
        rdp::{
            capability_sets::MajorPlatformType,
            client_info::{PerformanceFlags, TimezoneInfo},
        },
        PduHint,
    },
    session::{fast_path, image::DecodedImage, ActiveStage, ActiveStageOutput},
};
use ironrdp_tokio::{FramedWrite as _, TokioFramed};
use tokio::{io::AsyncWriteExt as _, net::TcpStream, sync::mpsc, time::timeout};
use tokio_rustls::{client::TlsStream, rustls::pki_types::ServerName, TlsConnector};
use x509_cert::{der::Decode, Certificate};

use crate::{
    certificate::CertificateVerifier, input, CertificateWarning, Command, Credentials, Frame,
    RdpError,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const AUTH_TIMEOUT: Duration = Duration::from_secs(30);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

type RdpStream = TokioFramed<TlsStream<TcpStream>>;

pub struct PendingConnection {
    inner: AuthorizedConnection,
    warning: Option<CertificateWarning>,
}

impl PendingConnection {
    pub fn certificate_warning(&self) -> Option<&CertificateWarning> {
        self.warning.as_ref()
    }

    pub fn authorize(
        self,
        approved_fingerprint: Option<&str>,
    ) -> Result<AuthorizedConnection, RdpError> {
        if self
            .warning
            .as_ref()
            .map(|warning| warning.fingerprint.as_str())
            != approved_fingerprint
        {
            return Err(RdpError::CertificateInvalid);
        }
        Ok(self.inner)
    }
}

pub struct AuthorizedConnection {
    stream: RdpStream,
    connector: ClientConnector,
    host: String,
    public_key: Vec<u8>,
}

pub async fn connect(host: &str, port: u16) -> Result<PendingConnection, RdpError> {
    connect_with_timeout(host, port, CONNECT_TIMEOUT).await
}

pub async fn connect_with_timeout(
    host: &str,
    port: u16,
    limit: Duration,
) -> Result<PendingConnection, RdpError> {
    timeout(limit, bring_up_tls(host, port))
        .await
        .map_err(|_| RdpError::ConnectTimeout)?
}

async fn bring_up_tls(host: &str, port: u16) -> Result<PendingConnection, RdpError> {
    let host = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    let stream = TcpStream::connect((host, port))
        .await
        .map_err(|_| RdpError::TargetUnreachable)?;
    let local = stream
        .local_addr()
        .map_err(|_| RdpError::TargetUnreachable)?;
    let mut framed = TokioFramed::new(stream);
    let mut connector = ClientConnector::new(config(), local);
    let should_upgrade = ironrdp_tokio::connect_begin(&mut framed, &mut connector)
        .await
        .map_err(|_| RdpError::Protocol)?;
    let (stream, leftover) = framed.into_inner();
    if !leftover.is_empty() {
        return Err(RdpError::Protocol);
    }
    let name = ServerName::try_from(host.to_owned()).map_err(|_| RdpError::CertificateInvalid)?;
    let (verifier, config) = tokio::task::spawn_blocking(CertificateVerifier::system)
        .await
        .map_err(|_| RdpError::CertificateInvalid)??;
    let mut secured = TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await
        .map_err(|failure| {
            if failure.kind() == std::io::ErrorKind::InvalidData {
                RdpError::CertificateInvalid
            } else {
                RdpError::ConnectionLost
            }
        })?;
    secured
        .flush()
        .await
        .map_err(|_| RdpError::ConnectionLost)?;
    let certificate = secured
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|certificates| certificates.first())
        .and_then(|leaf| Certificate::from_der(leaf).ok())
        .ok_or(RdpError::CertificateInvalid)?;
    let public_key = certificate
        .tbs_certificate
        .subject_public_key_info
        .subject_public_key
        .as_bytes()
        .ok_or(RdpError::CertificateInvalid)?
        .to_vec();
    ironrdp_tokio::mark_as_upgraded(should_upgrade, &mut connector);
    if !connector.should_perform_credssp() {
        return Err(RdpError::Protocol);
    }
    Ok(PendingConnection {
        inner: AuthorizedConnection {
            stream: TokioFramed::new(secured),
            connector,
            host: host.to_owned(),
            public_key,
        },
        warning: verifier.warning(),
    })
}

fn config() -> connector::Config {
    connector::Config {
        credentials: connector::Credentials::UsernamePassword {
            username: String::new(),
            password: String::new(),
        },
        domain: None,
        enable_tls: false,
        enable_credssp: true,
        keyboard_type: KeyboardType::IbmEnhanced,
        keyboard_subtype: 0,
        keyboard_layout: 0,
        keyboard_functional_keys_count: 12,
        ime_file_name: String::new(),
        dig_product_id: String::new(),
        desktop_size: DesktopSize {
            width: 1920,
            height: 1080,
        },
        bitmap: None,
        client_build: 0,
        client_name: "CoShell".to_owned(),
        client_dir: "C:\\Windows\\System32\\mstscax.dll".to_owned(),
        platform: MajorPlatformType::MACINTOSH,
        enable_server_pointer: false,
        request_data: None,
        autologon: false,
        enable_audio_playback: false,
        pointer_software_rendering: false,
        performance_flags: PerformanceFlags::default(),
        desktop_scale_factor: 0,
        hardware_id: None,
        license_cache: None,
        timezone_info: TimezoneInfo::default(),
    }
}

impl AuthorizedConnection {
    pub async fn login(self, credentials: Credentials) -> Result<ActiveConnection, RdpError> {
        let Self {
            mut stream,
            mut connector,
            host,
            public_key,
        } = self;
        let username = match credentials.username.split_once('\\') {
            Some((domain, username)) => {
                connector.config.domain = Some(domain.to_owned());
                username.to_owned()
            }
            None => credentials.username,
        };
        let connected = timeout(AUTH_TIMEOUT, async {
            let ClientConnectorState::Credssp {
                selected_protocol, ..
            } = connector.state
            else {
                return Err(RdpError::Protocol);
            };
            let identity = AuthIdentity {
                username: Username::new(&username, connector.config.domain.as_deref())
                    .map_err(|_| RdpError::AuthenticationFailed)?,
                password: credentials.password.to_string().into(),
            };
            drop(credentials.password);
            // Negotiate over the selected RDP endpoint without discovering
            // or contacting another authentication service.
            let mode = ClientMode::Negotiate(NegotiateConfig::new(
                Box::<NtlmConfig>::default(),
                Some("!kerberos,!pku2u".into()),
                "CoShell".into(),
            ));
            let client = CredSspClient::new(
                public_key,
                sspi::Credentials::from(identity),
                CredSspMode::WithCredentials,
                mode,
                format!("TERMSRV/{host}"),
            )
            .map_err(|_| RdpError::AuthenticationFailed)?;
            complete_credssp(&mut stream, client, selected_protocol).await?;
            connector.mark_credssp_as_done();
            // Connection activation retains a clone of this configuration, so
            // keep the CredSSP password out of it entirely.
            connector.config.credentials = connector::Credentials::UsernamePassword {
                username,
                password: String::new(),
            };
            let mut buffer = WriteBuf::new();
            loop {
                ironrdp_tokio::single_sequence_step(&mut stream, &mut connector, &mut buffer)
                    .await
                    .map_err(|err| match err.kind() {
                        ConnectorErrorKind::AccessDenied => RdpError::AuthenticationFailed,
                        _ => RdpError::Protocol,
                    })?;
                if let ClientConnectorState::Connected { result } = connector.state {
                    break Ok(result);
                }
            }
        })
        .await
        .map_err(|_| RdpError::ConnectTimeout)??;
        let image = image_for(connected.desktop_size)?;
        Ok(ActiveConnection {
            stream,
            stage: ActiveStage::new(connected),
            image,
        })
    }
}

async fn complete_credssp(
    stream: &mut RdpStream,
    mut client: CredSspClient,
    protocol: SecurityProtocol,
) -> Result<(), RdpError> {
    let mut request = TsRequest::default();
    loop {
        let result = client
            .process(request)
            .resolve_to_result()
            .map_err(|_| RdpError::AuthenticationFailed)?;
        let (response, finished) = match result {
            ClientState::ReplyNeeded(response) => (response, false),
            ClientState::FinalMessage(response) => (response, true),
        };
        let mut response_buffer = vec![0; usize::from(response.buffer_len())];
        response
            .encode_ts_request(response_buffer.as_mut_slice())
            .map_err(|_| RdpError::AuthenticationFailed)?;
        stream
            .write_all(&response_buffer)
            .await
            .map_err(|_| RdpError::ConnectionLost)?;
        if finished {
            break;
        }
        let peer_request = stream
            .read_by_hint(&TsRequestHint)
            .await
            .map_err(|_| RdpError::ConnectionLost)?;
        request =
            TsRequest::from_buffer(&peer_request).map_err(|_| RdpError::AuthenticationFailed)?;
    }
    if protocol.contains(SecurityProtocol::HYBRID_EX) {
        let reply = stream
            .read_exact(EARLY_USER_AUTH_RESULT_PDU_SIZE)
            .await
            .map_err(|_| RdpError::ConnectionLost)?;
        if !matches!(
            EarlyUserAuthResult::from_buffer(reply.as_ref()),
            Ok(EarlyUserAuthResult::Success)
        ) {
            return Err(RdpError::AuthenticationFailed);
        }
    }
    Ok(())
}

#[derive(Debug)]
struct TsRequestHint;

impl PduHint for TsRequestHint {
    fn find_size(&self, bytes: &[u8]) -> ironrdp::core::DecodeResult<Option<(bool, usize)>> {
        match TsRequest::read_length(bytes) {
            Ok(length) => Ok(Some((true, length))),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
            Err(error) => Err(ironrdp::core::other_err!("CredSSP response length", source: error)),
        }
    }
}

pub struct ActiveConnection {
    stream: RdpStream,
    stage: ActiveStage,
    image: DecodedImage,
}

impl ActiveConnection {
    pub async fn run(
        self,
        mut commands: mpsc::Receiver<Command>,
        mut publish_frame: impl FnMut(Frame) + Send,
    ) -> Result<(), RdpError> {
        let Self {
            stream,
            mut stage,
            mut image,
        } = self;
        let (mut reader, mut writer) = ironrdp_tokio::split_tokio_framed(stream);
        let mut input_state = Database::new();
        let mut sequence = 0;
        publish_frame(full_frame(&image, &mut sequence));
        loop {
            let outputs = tokio::select! {
                frame = reader.read_pdu() => {
                    let (action, payload) = frame.map_err(|_| RdpError::ConnectionLost)?;
                    stage.process(&mut image, action, &payload)
                }
                command = commands.recv() => {
                    match command {
                        Some(Command::Input(input)) => {
                            let operations = input::operations(input, image.width(), image.height());
                            let events = input_state.apply(operations);
                            if events.is_empty() {
                                continue;
                            }
                            stage.process_fastpath_input(&mut image, &events)
                        }
                        Some(Command::Refresh) => {
                            publish_frame(full_frame(&image, &mut sequence));
                            continue;
                        }
                        None => {
                            for output in stage.graceful_shutdown().map_err(|_| RdpError::Protocol)? {
                                if let ActiveStageOutput::ResponseFrame(frame) = output {
                                    let _ = timeout(WRITE_TIMEOUT, writer.write_all(&frame)).await;
                                }
                            }
                            return Ok(());
                        }
                    }
                }
            }.map_err(|_| RdpError::Protocol)?;
            for output in outputs {
                match output {
                    ActiveStageOutput::ResponseFrame(frame) => {
                        timeout(WRITE_TIMEOUT, writer.write_all(&frame))
                            .await
                            .map_err(|_| RdpError::ConnectionLost)?
                            .map_err(|_| RdpError::ConnectionLost)?;
                    }
                    ActiveStageOutput::GraphicsUpdate(region) => {
                        if let Some(frame) = region_frame(&image, &region, &mut sequence) {
                            publish_frame(frame);
                        }
                    }
                    ActiveStageOutput::DeactivateAll(mut activation) => {
                        image = timeout(CONNECT_TIMEOUT, async {
                            let mut buffer = WriteBuf::new();
                            loop {
                                let written = ironrdp_tokio::single_sequence_step_read(
                                    &mut reader,
                                    &mut *activation,
                                    &mut buffer,
                                )
                                .await
                                .map_err(|_| RdpError::ConnectionLost)?;
                                if written.size().is_some() {
                                    writer
                                        .write_all(buffer.filled())
                                        .await
                                        .map_err(|_| RdpError::ConnectionLost)?;
                                }
                                if let ConnectionActivationState::Finalized {
                                    io_channel_id,
                                    user_channel_id,
                                    desktop_size,
                                    enable_server_pointer,
                                    pointer_software_rendering,
                                } = activation.state
                                {
                                    stage.set_fastpath_processor(
                                        fast_path::ProcessorBuilder {
                                            io_channel_id,
                                            user_channel_id,
                                            enable_server_pointer,
                                            pointer_software_rendering,
                                        }
                                        .build(),
                                    );
                                    stage.set_enable_server_pointer(enable_server_pointer);
                                    break image_for(desktop_size);
                                }
                            }
                        })
                        .await
                        .map_err(|_| RdpError::ConnectionLost)??;
                        publish_frame(full_frame(&image, &mut sequence));
                    }
                    ActiveStageOutput::Terminate(_) => return Ok(()),
                    ActiveStageOutput::PointerDefault
                    | ActiveStageOutput::PointerHidden
                    | ActiveStageOutput::PointerPosition { .. }
                    | ActiveStageOutput::PointerBitmap(_) => {}
                }
            }
        }
    }
}

fn image_for(size: DesktopSize) -> Result<DecodedImage, RdpError> {
    // Bound allocations after server-negotiated dimensions and reactivation.
    if size.width == 0 || size.height == 0 || size.width > 4096 || size.height > 2304 {
        return Err(RdpError::Protocol);
    }
    Ok(DecodedImage::new(
        PixelFormat::RgbA32,
        size.width,
        size.height,
    ))
}

fn full_frame(image: &DecodedImage, sequence: &mut u32) -> Frame {
    let region = InclusiveRectangle {
        left: 0,
        top: 0,
        right: image.width() - 1,
        bottom: image.height() - 1,
    };
    region_frame(image, &region, sequence).expect("valid full image rectangle")
}

fn region_frame(
    image: &DecodedImage,
    region: &InclusiveRectangle,
    sequence: &mut u32,
) -> Option<Frame> {
    let right = region.right.min(image.width() - 1);
    let bottom = region.bottom.min(image.height() - 1);
    let region_width = right.checked_sub(region.left)? + 1;
    let region_height = bottom.checked_sub(region.top)? + 1;
    let row_width = usize::from(region_width) * 4;
    let mut rgba = Vec::with_capacity(row_width * usize::from(region_height));
    for y in region.top..=bottom {
        let start = usize::from(y) * image.stride() + usize::from(region.left) * 4;
        rgba.extend_from_slice(&image.data()[start..start + row_width]);
    }
    for alpha in rgba.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    *sequence = sequence.wrapping_add(1);
    Some(Frame {
        sequence: *sequence,
        width: image.width(),
        height: image.height(),
        x: region.left,
        y: region.top,
        region_width,
        region_height,
        rgba,
    })
}
