//! TLS configuration.
//!
//! Three ways to trust a server, chosen from [`Tls`]:
//!
//! 1. **Default:** the Windows certificate store (through `rustls-platform-verifier`), plus the
//!    CA certificates of `ca_file`. Public certificates (Let's Encrypt) and an internal CA that
//!    is installed in Windows work without configuration.
//! 2. **Pinned:** `fingerprint_sha256` accepts exactly the certificate with that SHA-256
//!    fingerprint, even when it is self-signed or issued for an IP address. The handshake
//!    signature is still verified, so the server must hold the certificate's private key.
//! 3. **Insecure:** `insecure_skip_verify` accepts any certificate (the handshake signature is
//!    still checked). Only for tests.

use std::fmt;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, OtherError, SignatureScheme};
use scry_config::Tls;
use sha2::{Digest, Sha256};

use crate::error::NetError;

/// The crypto provider used by every client (ring).
pub fn provider() -> Arc<CryptoProvider> {
    static PROVIDER: OnceLock<Arc<CryptoProvider>> = OnceLock::new();
    PROVIDER
        .get_or_init(|| Arc::new(rustls::crypto::ring::default_provider()))
        .clone()
}

/// SHA-256 fingerprint of a DER certificate.
pub fn fingerprint(der: &[u8]) -> [u8; 32] {
    Sha256::digest(der).into()
}

/// Formats a fingerprint as colon-separated upper-case hex, as browsers and Proxmox show it.
pub fn format_fingerprint(fp: &[u8; 32]) -> String {
    fp.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// The pinned certificate was not the one the server presented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintMismatch {
    pub expected: [u8; 32],
    pub presented: [u8; 32],
}

impl fmt::Display for FingerprintMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the server presented a certificate with fingerprint {}, but {} is pinned",
            format_fingerprint(&self.presented),
            format_fingerprint(&self.expected)
        )
    }
}

impl std::error::Error for FingerprintMismatch {}

/// Builds the rustls client configuration for the given options.
pub fn client_config(tls: &Tls) -> Result<ClientConfig, NetError> {
    let provider = provider();
    let verifier: Arc<dyn ServerCertVerifier> = if let Some(fp) = tls.fingerprint_bytes() {
        let expected = fp.map_err(NetError::Config)?;
        Arc::new(PinnedVerifier {
            expected,
            algorithms: provider.signature_verification_algorithms,
        })
    } else if tls.insecure_skip_verify {
        Arc::new(AnyCertVerifier {
            algorithms: provider.signature_verification_algorithms,
        })
    } else {
        platform_verifier(tls, provider.clone())?
    };
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| NetError::Config(format!("TLS protocol versions: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(config)
}

fn platform_verifier(
    tls: &Tls,
    provider: Arc<CryptoProvider>,
) -> Result<Arc<dyn ServerCertVerifier>, NetError> {
    let extra = match &tls.ca_file {
        Some(path) if path.is_file() => {
            let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(path)
                .map_err(|e| NetError::Config(format!("cannot read {}: {e}", path.display())))?
                .collect::<Result<_, _>>()
                .map_err(|e| NetError::Config(format!("invalid PEM in {}: {e}", path.display())))?;
            if certs.is_empty() {
                return Err(NetError::Config(format!(
                    "{} contains no certificates",
                    path.display()
                )));
            }
            certs
        }
        // A missing file was reported as a configuration warning; fall back to the system store.
        _ => Vec::new(),
    };
    let verifier = if extra.is_empty() {
        rustls_platform_verifier::Verifier::new(provider)
    } else {
        rustls_platform_verifier::Verifier::new_with_extra_roots(extra, provider)
    }
    .map_err(|e| NetError::Config(format!("cannot use the Windows certificate store: {e}")))?;
    Ok(Arc::new(verifier))
}

/// Accepts exactly one certificate.
#[derive(Debug)]
struct PinnedVerifier {
    expected: [u8; 32],
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let presented = fingerprint(end_entity);
        if presented == self.expected {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(CertificateError::Other(
                OtherError(Arc::new(FingerprintMismatch {
                    expected: self.expected,
                    presented,
                })),
            )))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Accepts every certificate (`insecure_skip_verify`).
#[derive(Debug)]
struct AnyCertVerifier {
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for AnyCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Result of [`inspect`]: what a server presents and whether Windows trusts it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CertificateInfo {
    /// Fingerprint in the form `AB:CD:…`, ready for `fingerprint_sha256`.
    pub fingerprint_sha256: String,
    /// Number of certificates in the chain the server sent.
    pub chain_length: usize,
    /// `None` if the certificate is trusted by the Windows store for this host name, otherwise
    /// the reason it is not.
    pub untrusted_reason: Option<String>,
}

/// Records the presented chain and asks the platform verifier for its opinion, but lets the
/// handshake continue so the certificate can be shown to the user.
#[derive(Debug)]
struct InspectingVerifier {
    inner: Arc<dyn ServerCertVerifier>,
    algorithms: WebPkiSupportedAlgorithms,
    seen: Mutex<Option<CertificateInfo>>,
}

impl ServerCertVerifier for InspectingVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let verdict = self.inner.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        );
        *self.seen.lock() = Some(CertificateInfo {
            fingerprint_sha256: format_fingerprint(&fingerprint(end_entity)),
            chain_length: intermediates.len() + 1,
            untrusted_reason: verdict.err().map(|e| e.to_string()),
        });
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Connects to `url` and reports the certificate it presents, for the "trust this certificate"
/// dialog of the settings window. Sends one `HEAD` request without credentials.
pub async fn inspect(
    url: &url::Url,
    timeout: std::time::Duration,
) -> Result<CertificateInfo, NetError> {
    if url.scheme() != "https" {
        return Err(NetError::Config(
            "only https:// addresses have a certificate".to_owned(),
        ));
    }
    let provider = provider();
    let inner = platform_verifier(&Tls::default(), provider.clone())?;
    let verifier = Arc::new(InspectingVerifier {
        inner,
        algorithms: provider.signature_verification_algorithms,
        seen: Mutex::new(None),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| NetError::Config(format!("TLS protocol versions: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(config)
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| NetError::Config(format!("cannot build the HTTP client: {e}")))?;
    // The response itself does not matter (it may be 401 or 404); only the handshake does.
    let result = client.head(url.clone()).send().await;
    let seen = verifier.seen.lock().take();
    match (seen, result) {
        (Some(info), _) => Ok(info),
        (None, Err(e)) => Err(crate::error::classify("certificate check", url, e).redact(&[])),
        (None, Ok(_)) => Err(NetError::Config(
            "the server did not present a certificate".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_format() {
        let fp = [0xABu8; 32];
        let s = format_fingerprint(&fp);
        assert_eq!(s.len(), 32 * 3 - 1);
        assert!(s.starts_with("AB:AB"));
        assert_eq!(scry_config::types::parse_fingerprint(&s).unwrap(), fp);
    }

    #[test]
    fn configs_build_for_every_mode() {
        client_config(&Tls::default()).unwrap();
        client_config(&Tls {
            insecure_skip_verify: true,
            ..Tls::default()
        })
        .unwrap();
        let fp = format_fingerprint(&[1; 32]);
        client_config(&Tls {
            fingerprint_sha256: Some(fp),
            ..Tls::default()
        })
        .unwrap();
        assert!(matches!(
            client_config(&Tls {
                fingerprint_sha256: Some("xyz".into()),
                ..Tls::default()
            }),
            Err(NetError::Config(_))
        ));
    }

    #[test]
    fn invalid_ca_file_is_an_error() {
        let dir = std::env::temp_dir().join(format!("scry-net-ca-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ca.pem");
        std::fs::write(&file, "not a certificate").unwrap();
        let err = client_config(&Tls {
            ca_file: Some(file.clone()),
            ..Tls::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("no certificates"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pinned_verifier_compares_fingerprints() {
        let der = CertificateDer::from(vec![1u8, 2, 3]);
        let expected = fingerprint(&der);
        let v = PinnedVerifier {
            expected,
            algorithms: provider().signature_verification_algorithms,
        };
        let name = ServerName::try_from("host.example").unwrap();
        assert!(
            v.verify_server_cert(&der, &[], &name, &[], UnixTime::now())
                .is_ok()
        );
        let other = CertificateDer::from(vec![9u8]);
        let err = v
            .verify_server_cert(&other, &[], &name, &[], UnixTime::now())
            .unwrap_err();
        let rustls::Error::InvalidCertificate(CertificateError::Other(inner)) = err else {
            panic!("unexpected {err:?}");
        };
        let mismatch = inner.0.downcast_ref::<FingerprintMismatch>().unwrap();
        assert_eq!(mismatch.presented, fingerprint(&other));
        assert!(mismatch.to_string().contains("is pinned"));
    }
}
