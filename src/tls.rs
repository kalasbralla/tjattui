use std::fmt;
use std::sync::{Arc, OnceLock};

use anyhow::{Result, bail};
use ring::digest::{SHA256, digest};
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme,
};

// The relay has a certificate that no known authority signed, or not the one of the config.
#[derive(Debug, Clone, PartialEq)]
pub struct Untrusted {
    pub fingerprint: String,
    // What is wrong beside an unknown signer, as a wrong name or an old date.
    pub problem: Option<String>,
    pinned: bool,
}

// Short, because a narrow header shows only the start.
impl fmt::Display for Untrusted {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(if self.pinned {
            "new certificate: if you made it, run `tjattui setup`"
        } else {
            "unknown certificate: run `tjattui setup` to accept it"
        })
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// SHA-256 of the certificate, in the form of `openssl x509 -fingerprint -sha256`.
fn fingerprint(cert: &[u8]) -> String {
    let parts: Vec<String> = digest(&SHA256, cert)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    parts.join(":")
}

// A fingerprint as a person writes it, with or without colons, in the form of fingerprint().
pub fn parse_fingerprint(s: &str) -> Result<String> {
    let digits: Vec<char> = s
        .chars()
        .filter(|c| *c != ':' && !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if digits.len() != 64 || !digits.iter().all(char::is_ascii_hexdigit) {
        bail!("tls_fingerprint must be a SHA-256 fingerprint: 64 hex digits");
    }
    let parts: Vec<String> = digits.chunks(2).map(|c| c.iter().collect()).collect();
    Ok(parts.join(":"))
}

// A certificate made with `openssl req -x509` is its own authority, so webpki sees a CA there.
fn unknown_signer(e: &Error) -> bool {
    matches!(
        e,
        Error::InvalidCertificate(CertificateError::UnknownIssuer)
    ) || e.to_string().contains("CaUsedAsEndEntity")
}

// With a pin, only the certificate with that fingerprint is good, also when it is self-signed or
// expired. Without one, the certificate needs a known authority and the correct name.
#[derive(Debug)]
struct Verifier {
    web: Arc<WebPkiServerVerifier>,
    pin: Option<String>,
    refused: Arc<OnceLock<Untrusted>>,
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let fingerprint = fingerprint(cert);
        let res = match &self.pin {
            Some(p) if *p == fingerprint => Ok(ServerCertVerified::assertion()),
            Some(_) => Err(CertificateError::ApplicationVerificationFailure.into()),
            None => self
                .web
                .verify_server_cert(cert, intermediates, name, ocsp, now),
        };
        if let Err(e) = &res {
            let _ = self.refused.set(Untrusted {
                fingerprint,
                problem: (!unknown_signer(e)).then(|| e.to_string()),
                pinned: self.pin.is_some(),
            });
        }
        res
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.web.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.web.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.web.supported_verify_schemes()
    }
}

// rustls 0.23.48 deprecates ring for its lack of post-quantum key exchange, see AGENTS.md.
#[allow(deprecated)]
pub fn provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

pub struct Tls {
    pub config: Arc<ClientConfig>,
    refused: Arc<OnceLock<Untrusted>>,
}

impl Tls {
    pub fn new(pin: Option<&str>) -> Result<Tls> {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let refused = Arc::new(OnceLock::new());
        let provider = Arc::new(provider());
        let verifier = Verifier {
            web: WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
                .build()?,
            pin: pin.map(str::to_string),
            refused: refused.clone(),
        };
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        Ok(Tls {
            config: Arc::new(config),
            refused,
        })
    }

    // Puts Untrusted on an error that comes from the certificate, so the setup can ask.
    pub fn explain(&self, e: impl Into<anyhow::Error>) -> anyhow::Error {
        match self.refused.get() {
            Some(u) => e.into().context(u.clone()),
            None => e.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify(cert: &[u8], pin: Option<&str>) -> (bool, Option<Untrusted>) {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let v = Verifier {
            web: WebPkiServerVerifier::builder_with_provider(Arc::new(roots), Arc::new(provider()))
                .build()
                .unwrap(),
            pin: pin.map(str::to_string),
            refused: Arc::default(),
        };
        let ok = v
            .verify_server_cert(
                &CertificateDer::from(cert.to_vec()),
                &[],
                &ServerName::try_from("box").unwrap(),
                &[],
                UnixTime::now(),
            )
            .is_ok();
        (ok, v.refused.get().cloned())
    }

    #[test]
    fn only_the_pinned_certificate_is_good() {
        let pin = fingerprint(b"mine");
        assert_eq!(verify(b"mine", Some(&pin)), (true, None));
        let (ok, refused) = verify(b"other", Some(&pin));
        assert!(!ok);
        let refused = refused.unwrap();
        assert_eq!(refused.fingerprint, fingerprint(b"other"));
        assert!(refused.to_string().contains("new certificate"));
    }

    #[test]
    fn an_unknown_certificate_gives_its_fingerprint() {
        let (ok, refused) = verify(b"mine", None);
        assert!(!ok);
        let refused = refused.unwrap();
        assert_eq!(refused.fingerprint, fingerprint(b"mine"));
        // These bytes are no certificate at all, which is more than an unknown signer.
        assert!(refused.problem.is_some());
        assert!(unknown_signer(&CertificateError::UnknownIssuer.into()));
        assert!(!unknown_signer(&CertificateError::Expired.into()));
    }

    #[test]
    fn fingerprints_with_and_without_colons() {
        let fp = fingerprint(b"mine");
        assert_eq!(fp.len(), 95);
        assert_eq!(parse_fingerprint(&fp).unwrap(), fp);
        let plain = fp.replace(':', "").to_lowercase();
        assert_eq!(parse_fingerprint(&plain).unwrap(), fp);
        assert!(parse_fingerprint("AA:BB").is_err());
        assert!(parse_fingerprint(&"zz".repeat(32)).is_err());
    }
}
