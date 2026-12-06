//! RDP connection metadata and target validation for the desktop host.

use coshell_storage::RdpRecord;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

pub mod session;

const DEFAULT_PORT: u16 = 3389;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RdpInput {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RdpProfile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
}

impl From<RdpRecord> for RdpProfile {
    fn from(record: RdpRecord) -> Self {
        Self {
            id: record.id,
            name: record.name,
            host: record.host,
            port: record.port,
        }
    }
}

pub(crate) fn validate_id(id: &str) -> Result<(), String> {
    if !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Ok(());
    }
    Err("RDP_INVALID_ID".into())
}

impl RdpInput {
    pub(crate) fn into_record(self) -> Result<RdpRecord, String> {
        validate_id(&self.id)?;
        let name = self.name.trim();
        if name.is_empty() || name.len() > 256 || self.name.chars().any(char::is_control) {
            return Err("RDP_INVALID_NAME".into());
        }
        let port = self.port.unwrap_or(DEFAULT_PORT);
        validate_target(&self.host, port)?;
        Ok(RdpRecord {
            id: self.id,
            name: name.to_owned(),
            host: self.host,
            port,
        })
    }
}

pub(crate) fn validate_target(host: &str, port: u16) -> Result<(), String> {
    if !is_host(host) {
        return Err("RDP_INVALID_HOST".into());
    }
    if port == 0 {
        return Err("RDP_INVALID_PORT".into());
    }
    Ok(())
}

fn is_host(host: &str) -> bool {
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }
    let name = host.strip_suffix('.').unwrap_or(host);
    if name.len() > 253
        || name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return false;
    }
    name.split('.').all(|label| {
        label.len() <= 63
            && label
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            && label
                .as_bytes()
                .last()
                .is_some_and(u8::is_ascii_alphanumeric)
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}
