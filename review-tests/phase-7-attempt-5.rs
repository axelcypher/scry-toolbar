//! Reviewer-Tests zu Phase 7, Versuch 5 (Nachtrag: Auto-Update, Behebung P7v4).
//!
//! Gehört nach `crates/update/tests/review_phase7_v5.rs`. Braucht nur die Abhängigkeiten von
//! `scry-update` (normale und Dev-Abhängigkeiten); kein Netz, kein Windows. Geprüfter Stand:
//! `13c9c14` (`9fabb79`). Alle Tests sind Gegenproben und bestehen.
//!
//! - P7v4-N2: Die Entscheidung über den Neustart führt höchstens zu einem Neustart, gleich mit
//!   welchen Rechten der neue Start läuft, und lässt ein absichtlich erhöht gestartetes Scry in
//!   Ruhe. (Die COM-Aufrufe in `scry_win::unelevated` lassen sich hier nicht ausführen.)
//! - P7v4-N1: Auswahl und `ReleaseInfo::offered` decken sich über ein Raster aus Tags,
//!   Kennzeichen, Kanälen und laufenden Versionen; jedes gültige Release wird weiter angeboten
//!   (kein Rückschritt), auch nach dem Weg über `update.json`.
//! - P7v4-N3: `restart_required` kommt bei der Oberfläche als `null` oder Text an.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use scry_config::UpdateChannel;
use scry_update::release::{
    ASSET_API_PREFIX, DOWNLOAD_PREFIX, ReleaseInfo, Version, installer_name, select_release,
};
use scry_update::restart::{AFTER_UPDATE_ARG, RESTARTED_ARGS, restart_unelevated};
use scry_update::updater::UpdateStatus;

/// Die Asset-Adresse der API für die Kennung `id`.
fn asset(id: u64) -> String {
    format!("{ASSET_API_PREFIX}{id}")
}

/// Ein Release der API-Liste mit Installer (Kennung `id`) und Prüfsummen (`id + 1`); die Dateien
/// heißen nach der Version, die `select_release` aus dem Tag liest.
fn api_release(tag: &str, prerelease: bool, id: u64) -> serde_json::Value {
    let version = Version::parse(tag.trim_start_matches('v'))
        .unwrap()
        .to_string();
    let msi = installer_name(&version);
    let base = format!("{DOWNLOAD_PREFIX}{tag}/");
    serde_json::json!({
        "tag_name": tag, "name": format!("Scry {version}"), "body": "Notes", "draft": false,
        "prerelease": prerelease,
        "html_url": format!("https://github.com/axelcypher/scry-toolbar/releases/tag/{tag}"),
        "assets": [
            {"name": msi, "url": asset(id), "browser_download_url": format!("{base}{msi}"),
             "size": 1000, "state": "uploaded"},
            {"name": "SHA256SUMS.txt", "url": asset(id + 1),
             "browser_download_url": format!("{base}SHA256SUMS.txt"), "size": 80},
        ],
    })
}

fn select(
    releases: &[serde_json::Value],
    channel: UpdateChannel,
    current: &str,
) -> Option<ReleaseInfo> {
    let json = serde_json::to_vec(releases).unwrap();
    select_release(&json, channel, &Version::parse(current).unwrap()).unwrap()
}

// ---------------------------------------------------------------------------------------------
// P7v4-N2: Neustart mit Nutzerrechten
// ---------------------------------------------------------------------------------------------

/// Installer → Scry mit `--after-update` → (erhöht) Neustart über Explorer mit
/// `RESTARTED_ARGS` → … endet nach höchstens einem Neustart, auch wenn der neue Start wieder
/// erhöht liefe (Explorer selbst erhöht, UAC aus). Ohne Erhöhung kein Neustart.
#[test]
fn hoechstens_ein_neustart_nach_dem_update() {
    for first_elevated in [true, false] {
        for later_elevated in [true, false] {
            let mut args: Vec<String> = vec![AFTER_UPDATE_ARG.to_owned()];
            let mut elevated = first_elevated;
            let mut restarts = 0;
            for _ in 0..5 {
                if !restart_unelevated(&args, elevated) {
                    break;
                }
                restarts += 1;
                args = RESTARTED_ARGS
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                elevated = later_elevated;
            }
            assert_eq!(
                restarts,
                usize::from(first_elevated),
                "erst erhöht: {first_elevated}, danach erhöht: {later_elevated}"
            );
        }
    }
    // Der neue Start ist ein Autostart (ein Wort), ohne Marke.
    assert_eq!(RESTARTED_ARGS.split_whitespace().count(), 1);
    assert!(!RESTARTED_ARGS.contains(AFTER_UPDATE_ARG));
}

/// Ein Scry, das der Nutzer absichtlich erhöht startet (ohne Marke), bleibt, was es ist:
/// mit Anfrage, mit `--settings`, beim Autostart und mit ähnlich aussehenden Wörtern.
#[test]
fn ein_absichtlich_erhoehtes_scry_bleibt() {
    let cases: [&[&str]; 7] = [
        &[],
        &["--settings"],
        &["--autostart"],
        &["px", "web"],
        &["after-update"],
        &["--After-Update"],
        &["--after-update=1"],
    ];
    for args in cases {
        assert!(!restart_unelevated(args, true), "{args:?}");
    }
    // Die Marke wirkt an jeder Stelle, auch nach einer Anfrage (der Installer setzt nur sie).
    assert!(restart_unelevated(["px", AFTER_UPDATE_ARG], true));
}

// ---------------------------------------------------------------------------------------------
// P7v4-N1: eine Prüfung für Auswahl, `update.json` und Installation
// ---------------------------------------------------------------------------------------------

/// Über ein Raster aus Tags, GitHub-Kennzeichen, Kanälen und laufenden Versionen: Die Auswahl
/// liefert genau dann ein Release, wenn es neuer ist und der Kanal es anbietet (kein
/// Rückschritt für gültige Releases), und was sie liefert, besteht `is_genuine` und `offered`,
/// auch nach dem Weg über JSON (`update.json`).
#[test]
fn auswahl_und_angebot_decken_sich_ohne_rueckschritt() {
    let tags = [
        "v0.2.1",
        "v0.3.0",
        "v1.0.0",
        "v0.3.0-rc.1",
        "v0.3.0-beta.2",
        "v0.2.1-0",
    ];
    let currents = ["0.1.9", "0.2.0", "0.2.1", "0.3.0-rc.1", "0.3.0"];
    let mut offered_count = 0;
    for tag in tags {
        let version = Version::parse(&tag[1..]).unwrap();
        for flagged in [false, true] {
            for channel in [UpdateChannel::Stable, UpdateChannel::Prerelease] {
                for current in currents {
                    let cur = Version::parse(current).unwrap();
                    let selected = select(&[api_release(tag, flagged, 10)], channel, current);
                    let expected = version > cur
                        && (channel == UpdateChannel::Prerelease
                            || !(flagged || version.is_prerelease()));
                    let case = format!("{tag} flagged={flagged} {channel:?} current={current}");
                    assert_eq!(selected.is_some(), expected, "{case}");
                    let Some(info) = selected else { continue };
                    offered_count += 1;
                    assert!(info.is_genuine(), "{case}");
                    assert!(info.offered(channel, &cur), "{case}");
                    assert_eq!(
                        info.prerelease,
                        flagged || version.is_prerelease(),
                        "{case}"
                    );
                    let back: ReleaseInfo =
                        serde_json::from_value(serde_json::to_value(&info).unwrap()).unwrap();
                    assert_eq!(back, info, "{case}");
                    assert!(back.offered(channel, &cur), "{case}: nach update.json");
                }
            }
        }
    }
    assert!(
        offered_count > 40,
        "das Raster prüft genug Angebote: {offered_count}"
    );
}

/// Ein neueres Release mit falschem Tag verdrängt kein älteres gültiges, gleich in welcher
/// Reihenfolge die Liste kommt.
#[test]
fn ein_falsches_tag_verdraengt_kein_gueltiges_release() {
    for bad in ["v0.4.0+build.1", "vv0.4.0"] {
        let mut wrong = api_release("v0.4.0", false, 30);
        wrong["tag_name"] = bad.into();
        for asset in 0..2 {
            let url = wrong["assets"][asset]["browser_download_url"]
                .as_str()
                .unwrap()
                .replace("/v0.4.0/", &format!("/{bad}/"));
            wrong["assets"][asset]["browser_download_url"] = url.into();
        }
        let good = api_release("v0.3.0", false, 20);
        for list in [
            vec![wrong.clone(), good.clone()],
            vec![good.clone(), wrong.clone()],
        ] {
            let picked = select(&list, UpdateChannel::Stable, "0.2.0").map(|r| r.version);
            assert_eq!(picked.as_deref(), Some("0.3.0"), "{bad}");
        }
    }
}

/// Ein `update.json` des vorigen Stands (Kennzeichen wie bisher `Flag || Zusatz`) bleibt gültig:
/// ein Release in beiden Kanälen, eine als Vorabversion gekennzeichnete Vorabversion im Kanal
/// `prerelease`.
#[test]
fn bestehende_eintraege_in_update_json_bleiben_gueltig() {
    let current = Version::parse("0.2.0").unwrap();
    let stable = select(
        &[api_release("v0.2.1", false, 10)],
        UpdateChannel::Stable,
        "0.2.0",
    )
    .unwrap();
    let mut old = serde_json::to_value(&stable).unwrap();
    // Unbekannte Felder und fehlende optionale Felder schaden nicht.
    old["published_at"] = serde_json::Value::Null;
    let old: ReleaseInfo = serde_json::from_value(old).unwrap();
    assert!(old.offered(UpdateChannel::Stable, &current));
    assert!(old.offered(UpdateChannel::Prerelease, &current));

    let pre = select(
        &[api_release("v0.3.0-rc.1", false, 10)],
        UpdateChannel::Prerelease,
        "0.2.0",
    )
    .unwrap();
    assert!(pre.prerelease, "der Zusatz setzt das Kennzeichen");
    assert!(pre.offered(UpdateChannel::Prerelease, &current));
    assert!(!pre.offered(UpdateChannel::Stable, &current));
}

// ---------------------------------------------------------------------------------------------
// P7v4-N3: Hinweis bei 3010
// ---------------------------------------------------------------------------------------------

/// Die Oberfläche erwartet `restart_required: string | null`.
#[test]
fn restart_required_kommt_als_null_oder_text_an() {
    let status = serde_json::to_value(UpdateStatus::default()).unwrap();
    assert_eq!(status["restart_required"], serde_json::Value::Null);
    let status = serde_json::to_value(UpdateStatus {
        restart_required: Some("0.2.1".into()),
        ..UpdateStatus::default()
    })
    .unwrap();
    assert_eq!(status["restart_required"], "0.2.1");
}
