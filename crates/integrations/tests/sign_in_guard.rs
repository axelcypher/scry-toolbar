//! A credential the system rejected is not sent on every search (P5v3-M1): PBS, Komodo,
//! Kubernetes and Argo CD (Proxmox in `review_phase5_v3.rs`), against wiremock on 127.0.0.1.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use scry_core::{Provider, ProviderErrorKind, Query};
use scry_integrations::Ctx;
use scry_integrations::argocd::{ArgoCd, ArgoCdProvider};
use scry_integrations::komodo::{Komodo, KomodoProvider};
use scry_integrations::kubernetes::{Kubernetes, KubernetesProvider};
use scry_integrations::pbs::{Pbs, PbsProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn ctx() -> (Ctx, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::default());
    for k in ["scry/a", "scry/b"] {
        store
            .write(k, &SecretString::new("rejected-value"), None)
            .unwrap();
    }
    (
        Ctx {
            secrets: Secrets::new(store.clone(), None),
            german: false,
        },
        store,
    )
}

fn query(keyword: &str) -> Query {
    Query {
        raw: format!("{keyword} "),
        text: String::new(),
        keyword: Some(keyword.into()),
        generation: 1,
    }
}

async fn rejecting_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("unauthorized"))
        .mount(&server)
        .await;
    server
}

/// The first search is one attempt (a module may fetch several lists at once in it); the five
/// searches after it send nothing; a new value is sent at once.
async fn check(server: &MockServer, store: &MemoryStore, provider: &dyn Provider, keyword: &str) {
    let e = provider.search(&query(keyword)).await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{keyword}: {e}");
    let first = server.received_requests().await.unwrap().len();
    assert!(first >= 1, "{keyword}: the first search asks");
    for _ in 0..5 {
        let e = provider.search(&query(keyword)).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{keyword}: {e}");
    }
    let sent = server.received_requests().await.unwrap().len();
    assert_eq!(
        sent, first,
        "{keyword}: the rejected credential was sent again in later searches"
    );
    store
        .write("scry/a", &SecretString::new("new-value"), None)
        .unwrap();
    let _ = provider.search(&query(keyword)).await;
    let after = server.received_requests().await.unwrap().len();
    assert!(after > sent, "{keyword}: a new credential is tried at once");
}

fn config(kind: &str, server: &MockServer, fields: &str) -> scry_config::Config {
    let toml = format!(
        "[[integrations.{kind}]]\nname = \"lab\"\nurl = \"{}\"\ntimeout = \"60s\"\n{fields}",
        server.uri()
    );
    let loaded = scry_config::load_str(&toml);
    assert!(
        loaded.errors().next().is_none(),
        "{kind}: {:?}",
        loaded.diagnostics
    );
    loaded.config
}

#[tokio::test]
async fn pbs() {
    let server = rejecting_server().await;
    let cfg = config(
        "pbs",
        &server,
        "token_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/a\"\n",
    )
    .integrations
    .pbs
    .remove(0);
    let (ctx, store) = ctx();
    let p = PbsProvider(Pbs::new(cfg, ctx).unwrap());
    check(&server, &store, &p, "pbs").await;
}

#[tokio::test]
async fn komodo() {
    let server = rejecting_server().await;
    let cfg = config(
        "komodo",
        &server,
        "api_key = \"credman:scry/a\"\napi_secret = \"credman:scry/b\"\n",
    )
    .integrations
    .komodo
    .remove(0);
    let (ctx, store) = ctx();
    let p = KomodoProvider(Komodo::new(cfg, ctx).unwrap());
    check(&server, &store, &p, "ko").await;
}

#[tokio::test]
async fn kubernetes() {
    let server = rejecting_server().await;
    let cfg = config("kubernetes", &server, "token = \"credman:scry/a\"\n")
        .integrations
        .kubernetes
        .remove(0);
    let (ctx, store) = ctx();
    let p = KubernetesProvider(Kubernetes::new(cfg, ctx).unwrap());
    check(&server, &store, &p, "k8s").await;
}

#[tokio::test]
async fn argocd() {
    let server = rejecting_server().await;
    let cfg = config("argocd", &server, "token = \"credman:scry/a\"\n")
        .integrations
        .argocd
        .remove(0);
    let (ctx, store) = ctx();
    let p = ArgoCdProvider(ArgoCd::new(cfg, ctx).unwrap());
    check(&server, &store, &p, "argo").await;
}
