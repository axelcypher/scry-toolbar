// Review phase 7, attempt 6. Zum Ausführen vorübergehend an
// crates/update/src/updater/tests.rs anhängen (nutzt dessen Helfer), danach wieder entfernen.

/// P7v6-N1 (Gegenprobe): Nach 3010 und einem Neustart von Windows, bei dem die alte Version
/// weiterläuft, soll die Version wieder angeboten werden. Ein echter Server antwortet auf das
/// gespeicherte ETag mit 304, und das gespeicherte Release ist `None`.
#[tokio::test]
async fn review_v6_reboot_with_old_version_and_304_offers_again() {
    let env = Env::new("rv6-reboot-304");
    env.serve(&[("v0.2.1", false)], b"msi");
    {
        let mut os = env.system.0.lock().unwrap();
        os.booted = Some(START - 3_600);
        os.exit_code = MSI_RESTART_REQUIRED;
    }
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert_eq!(u.status().restart_required.as_deref(), Some("0.2.1"));
    // Nichts hat sich geändert: der Server antwortet ab jetzt mit 304.
    env.http
        .answer(RELEASES_API_URL, 304, b"", Some("\"etag-1\""));
    env.system.0.lock().unwrap().booted = Some(START + 600);
    let mut rebooted = env.updater("0.2.0");
    assert_eq!(rebooted.status().restart_required, None);
    rebooted.check().await;
    let sent = env
        .http
        .requests()
        .into_iter()
        .filter(|r| r.url == RELEASES_API_URL)
        .last()
        .and_then(|r| r.etag);
    assert_eq!(
        (sent, rebooted.status().available.map(|r| r.version)),
        (None, Some("0.2.1".to_owned())),
        "nach dem Neustart von Windows mit alter Version wieder angeboten"
    );
}

/// Gegenprobe: Während 3010 aussteht, bietet auch ein 304 nichts an, und ein weiterer Start
/// von Scry allein (gleiche Startzeit, 60 s Abweichung) hebt die Sperre nicht auf.
#[tokio::test]
async fn review_v6_pending_survives_small_clock_drift_and_304() {
    let env = Env::new("rv6-drift");
    env.serve(&[("v0.2.1", false)], b"msi");
    {
        let mut os = env.system.0.lock().unwrap();
        os.booted = Some(START - 3_600);
        os.exit_code = MSI_RESTART_REQUIRED;
    }
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    env.http
        .answer(RELEASES_API_URL, 304, b"", Some("\"etag-1\""));
    env.system.0.lock().unwrap().booted = Some(START - 3_540);
    let mut again = env.updater("0.2.0");
    assert_eq!(again.status().restart_required.as_deref(), Some("0.2.1"));
    again.check().await;
    assert_eq!(again.status().available, None);
}

/// Gegenprobe: Ohne Startzeit (`booted_at` = None) bleibt die Sperre bis die Version läuft.
#[tokio::test]
async fn review_v6_unknown_boot_time_keeps_waiting() {
    let env = Env::new("rv6-noboot");
    env.serve(&[("v0.2.1", false)], b"msi");
    env.system.0.lock().unwrap().exit_code = MSI_RESTART_REQUIRED;
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert_eq!(
        env.updater("0.2.0").status().restart_required.as_deref(),
        Some("0.2.1")
    );
    assert_eq!(env.updater("0.2.2").status().restart_required, None);
}

/// Gegenprobe: Eine gescheiterte fällige Prüfung zählt, eine darauf folgende vorzeitige nicht.
#[tokio::test]
async fn review_v6_early_check_during_retry_keeps_retry_time() {
    let env = Env::new("rv6-retry");
    env.http.fail(RELEASES_API_URL, "offline");
    let mut u = env.updater("0.2.0");
    env.clock.advance(STARTUP_DELAY_SECS);
    u.check().await;
    let first = START + STARTUP_DELAY_SECS;
    assert_eq!(u.next_due(first), Some(first + FIRST_RETRY_SECS));
    env.clock.advance(10);
    u.check().await;
    assert_eq!(u.next_due(first + 10), Some(first + FIRST_RETRY_SECS));
}
