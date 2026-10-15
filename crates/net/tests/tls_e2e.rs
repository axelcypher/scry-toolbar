//! End-to-end TLS tests against a local HTTPS server with generated certificates.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use scry_config::{HttpUrl, Tls};
use scry_net::{ErrorKind, Http, HttpOptions, NetError, RetryPolicy, format_fingerprint};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct Pki {
    ca_pem: String,
    leaf_der: CertificateDer<'static>,
    leaf_key: Vec<u8>,
}

/// A CA and a leaf certificate for `localhost`, signed by the CA.
fn pki() -> Pki {
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "Scry Test CA");
    let ca_key = KeyPair::generate().unwrap();
    let ca_cert = ca_params.self_signed(&ca_key).unwrap();
    let issuer = Issuer::new(ca_params, ca_key);

    let leaf_params = CertificateParams::new(vec!["localhost".to_owned()]).unwrap();
    let leaf_key = KeyPair::generate().unwrap();
    let leaf = leaf_params.signed_by(&leaf_key, &issuer).unwrap();
    Pki {
        ca_pem: ca_cert.pem(),
        leaf_der: leaf.der().clone(),
        leaf_key: leaf_key.serialize_der(),
    }
}

/// Serves `{}` over HTTPS on 127.0.0.1 and returns the port.
async fn serve(pki: &Pki) -> u16 {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![pki.leaf_der.clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pki.leaf_key.clone())),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut buf = vec![0u8; 4096];
                let _ = tls.read(&mut buf).await;
                let body = "{}";
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls.write_all(response.as_bytes()).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    port
}

fn client(host: &str, port: u16, tls: Tls) -> Http {
    let base: HttpUrl = format!("https://{host}:{port}").parse().unwrap();
    let options = HttpOptions {
        tls,
        retry: RetryPolicy::NONE,
        // Generous: Windows may look up an unknown root online (automatic root certificate
        // update) before it reports the certificate as untrusted.
        timeout: Duration::from_secs(30),
        connect_timeout: Duration::from_secs(30),
        ..HttpOptions::default()
    };
    Http::new("Test", base, &options).unwrap()
}

fn leaf_fingerprint(pki: &Pki) -> String {
    format_fingerprint(&scry_net::tls::fingerprint(&pki.leaf_der))
}

#[tokio::test]
async fn pinned_certificate_is_accepted_on_an_ip_address() {
    let pki = pki();
    let port = serve(&pki).await;
    let tls = Tls {
        fingerprint_sha256: Some(leaf_fingerprint(&pki)),
        ..Tls::default()
    };
    // The certificate is for "localhost"; pinning ignores the name, as for Proxmox on its IP.
    let v: serde_json::Value = client("127.0.0.1", port, tls).get_json("/").await.unwrap();
    assert!(v.is_object());
}

#[tokio::test]
async fn wrong_pin_reports_the_presented_fingerprint() {
    let pki = pki();
    let port = serve(&pki).await;
    let tls = Tls {
        fingerprint_sha256: Some(format_fingerprint(&[7; 32])),
        ..Tls::default()
    };
    let err = client("127.0.0.1", port, tls)
        .get_json::<serde_json::Value>("/")
        .await
        .unwrap_err();
    match err {
        NetError::Tls {
            presented_fingerprint: Some(fp),
            ..
        } => assert_eq!(fp, leaf_fingerprint(&pki)),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn untrusted_certificate_is_rejected_by_default() {
    let pki = pki();
    let port = serve(&pki).await;
    let err = client("localhost", port, Tls::default())
        .get_json::<serde_json::Value>("/")
        .await
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Tls, "{err}");
}

#[tokio::test]
async fn ca_file_makes_the_certificate_trusted() {
    let pki = pki();
    let port = serve(&pki).await;
    let dir = tempfile::tempdir().unwrap();
    let ca = dir.path().join("ca.pem");
    std::fs::write(&ca, &pki.ca_pem).unwrap();
    let tls = Tls {
        ca_file: Some(ca),
        ..Tls::default()
    };
    let v: serde_json::Value = client("localhost", port, tls).get_json("/").await.unwrap();
    assert!(v.is_object());
}

#[tokio::test]
async fn insecure_mode_accepts_anything() {
    let pki = pki();
    let port = serve(&pki).await;
    let tls = Tls {
        insecure_skip_verify: true,
        ..Tls::default()
    };
    let v: serde_json::Value = client("127.0.0.1", port, tls).get_json("/").await.unwrap();
    assert!(v.is_object());
}

#[tokio::test]
async fn inspect_reports_fingerprint_and_trust() {
    let pki = pki();
    let port = serve(&pki).await;
    let url = url::Url::parse(&format!("https://localhost:{port}/")).unwrap();
    let info = scry_net::inspect(&url, Duration::from_secs(30))
        .await
        .unwrap();
    assert_eq!(info.fingerprint_sha256, leaf_fingerprint(&pki));
    assert_eq!(info.chain_length, 1);
    assert!(
        info.untrusted_reason.is_some(),
        "a test CA is not in the Windows store"
    );
}
