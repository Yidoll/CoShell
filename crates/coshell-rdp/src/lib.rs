//! RDP transport, protocol negotiation, and active session I/O.

#[cfg(feature = "engine")]
mod certificate;
#[cfg(feature = "engine")]
mod input;
#[cfg(feature = "engine")]
mod transport;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[cfg(feature = "engine")]
pub use transport::{
    connect, connect_with_timeout, ActiveConnection, AuthorizedConnection, PendingConnection,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CertificateReason {
    Untrusted,
    NameMismatch,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct CertificateWarning {
    pub fingerprint: String,
    pub reason: CertificateReason,
}

pub struct Credentials {
    pub username: String,
    pub password: Zeroizing<String>,
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Input {
    Key {
        code: String,
        pressed: bool,
    },
    PointerMove {
        x: u16,
        y: u16,
    },
    PointerButton {
        x: u16,
        y: u16,
        button: u8,
        pressed: bool,
    },
    Wheel {
        x: u16,
        y: u16,
        delta_x: f64,
        delta_y: f64,
    },
}

pub enum Command {
    Input(Input),
    Refresh,
}

pub struct Frame {
    pub sequence: u32,
    pub width: u16,
    pub height: u16,
    pub x: u16,
    pub y: u16,
    pub region_width: u16,
    pub region_height: u16,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RdpError {
    TargetUnreachable,
    ConnectTimeout,
    CertificateInvalid,
    AuthenticationFailed,
    Protocol,
    ConnectionLost,
}

impl RdpError {
    pub fn code(self) -> &'static str {
        match self {
            Self::TargetUnreachable => "RDP_TARGET_UNREACHABLE",
            Self::ConnectTimeout => "RDP_CONNECT_TIMEOUT",
            Self::CertificateInvalid => "RDP_CERTIFICATE_INVALID",
            Self::AuthenticationFailed => "RDP_AUTH_FAILED",
            Self::Protocol => "RDP_PROTOCOL_ERROR",
            Self::ConnectionLost => "RDP_CONNECTION_LOST",
        }
    }
}
