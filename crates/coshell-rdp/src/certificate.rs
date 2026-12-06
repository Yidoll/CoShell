use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};
use tokio_rustls::rustls::{
    self,
    client::{
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        Resumption, WebPkiServerVerifier,
    },
    pki_types::{CertificateDer, ServerName, UnixTime},
    CertificateError, ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme,
};
use x509_cert::{der::Decode, Certificate};

use crate::{CertificateReason, CertificateWarning, RdpError};

#[derive(Debug)]
pub(crate) struct CertificateVerifier {
    verifier: Arc<WebPkiServerVerifier>,
    warning: Mutex<Option<CertificateWarning>>,
}

impl CertificateVerifier {
    pub(crate) fn system() -> Result<(Arc<Self>, ClientConfig), RdpError> {
        let loaded = rustls_native_certs::load_native_certs();
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(loaded.certs);
        Self::with_roots(roots)
    }

    fn with_roots(roots: RootCertStore) -> Result<(Arc<Self>, ClientConfig), RdpError> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier =
            WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
                .build()
                .map_err(|_| RdpError::CertificateInvalid)?;
        let wrapped = Arc::new(Self {
            verifier,
            warning: Mutex::new(None),
        });
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| RdpError::CertificateInvalid)?
            .dangerous()
            .with_custom_certificate_verifier(wrapped.clone())
            .with_no_client_auth();
        // CredSSP binds authentication to this handshake and its peer certificate.
        config.resumption = Resumption::disabled();
        Ok((wrapped, config))
    }

    pub(crate) fn warning(&self) -> Option<CertificateWarning> {
        self.warning
            .lock()
            .expect("certificate verifier lock")
            .clone()
    }
}

impl ServerCertVerifier for CertificateVerifier {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        // A missing trust anchor must never turn an expired leaf into a prompt.
        let certificate = Certificate::from_der(leaf)
            .map_err(|_| rustls::Error::InvalidCertificate(CertificateError::BadEncoding))?;
        let validity = certificate.tbs_certificate.validity;
        if now.as_secs() < validity.not_before.to_unix_duration().as_secs() {
            return Err(CertificateError::NotValidYet.into());
        }
        if now.as_secs() > validity.not_after.to_unix_duration().as_secs() {
            return Err(CertificateError::Expired.into());
        }
        let reason = match self
            .verifier
            .verify_server_cert(leaf, intermediates, name, ocsp, now)
        {
            Ok(verified) => return Ok(verified),
            Err(rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer)) => {
                CertificateReason::Untrusted
            }
            Err(rustls::Error::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. },
            )) => CertificateReason::NameMismatch,
            Err(error) => return Err(error),
        };
        let fingerprint = format!("{:X}", Sha256::digest(leaf.as_ref()));
        *self.warning.lock().expect("certificate verifier lock") = Some(CertificateWarning {
            fingerprint,
            reason,
        });
        // Only TLS continues here. The protocol transport holds this socket
        // before CredSSP until the UI explicitly approves the exact fingerprint.
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.verifier
            .verify_tls12_signature(message, certificate, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.verifier
            .verify_tls13_signature(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.verifier.supported_verify_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_leaf_needs_no_override_but_wrong_name_records_its_fingerprint() {
        let certified = rcgen::generate_simple_self_signed(vec!["rdp.example".to_owned()]).unwrap();
        let certificate = certified.cert.der();
        let mut roots = RootCertStore::empty();
        roots.add(certificate.clone()).unwrap();
        let (verifier, _) = CertificateVerifier::with_roots(roots).unwrap();
        let target = ServerName::try_from("rdp.example").unwrap();
        verifier
            .verify_server_cert(certificate, &[], &target, &[], UnixTime::now())
            .unwrap();
        assert!(verifier.warning().is_none());

        let wrong_name = ServerName::try_from("other.example").unwrap();
        verifier
            .verify_server_cert(certificate, &[], &wrong_name, &[], UnixTime::now())
            .unwrap();
        assert_eq!(
            verifier.warning(),
            Some(CertificateWarning {
                fingerprint: format!("{:X}", Sha256::digest(certificate.as_ref())),
                reason: CertificateReason::NameMismatch,
            })
        );
    }
}
