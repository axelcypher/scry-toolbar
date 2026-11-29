# Review Phase 1 – Foundation, Nachtrag „Zugangsdaten aus Standardpfaden: GitHub-Standard, credman:-Namen nach der Regel, Abgleichstest“ (Versuch 5)

- **Phase:** 1 (Foundation: Konfiguration, Secrets), Nachtrag „Zugangsdaten aus Standardpfaden“
- **Versuch:** 5
- **Commit:** `c038503` („fix(zugangsdaten): GitHub-Standard unter extern/github, credman:-Namen nach der Regel, Abgleichstest“), Basis `fc5e250`
- **Reviewer:** unabhängiger Review-Agent, Reasoning-Stufe *high*
- **Maßstab:** Bericht `docs/reviews/phase-1-attempt-4.md`, gemeinsame Spezifikation `zugangsdaten/spezifikation.md` (Abschnitte „Verweise in den Apps“, „Einstellungsbereich“, „Standardpfade › Scry“, „Abgleichstest“) und `docs/reviews/README.md`

**Note: 8.9 / 10**: BESTANDEN (Schwelle 8.5)

**Schulnote: 2**: Alle vier zugesagten Punkte sind umgesetzt und getestet. Der Abgleichstest geht über den Leser und schlägt bei jeder der drei geprüften Mutationen fehl. Abzug gibt es vor allem für einen Fall, den der neue Platzhalter erst möglich macht: Wer den gezeigten Standard in das Feld abtippt, bekommt wieder einen `credman:`-Namen außerhalb der App-Liste, also im Kern den Fehler, den der Commit beheben soll, nur in umgekehrter Form. Dazu kommen kleinere Lücken in Doku und Oberflächentext.

## Zusammenfassung

Geprüft wurde `git diff fc5e250..c038503` (14 Dateien, +628/−49) in einem eigenen Worktree. Dazu kamen die berührten Dokus (CHANGELOG.md, docs/architecture.md, docs/configuration.md, docs/integrations.md), zum Abgleich docs/settings.md und SECURITY.md, sowie eigene Tests und Mutationen.

Prüfläufe (Linux, cargo 1.97.0):

| Befehl | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --exclude scry-app --all-targets -- -D warnings` | sauber |
| `cargo test --workspace --exclude scry-app` | 849 bestanden, 0 fehlgeschlagen, 1 ignoriert. Darunter `credential_consistency` (3), `standard::tests::credman_names_*` (2), `tests::credman_names_under_the_rule_read_their_entry_like_the_standard` und `token::tests::the_entry_read_is_in_the_app_list` |
| `ui/`: `npm run check` | 0 Fehler, 0 Warnungen |
| `ui/`: `npm test` | 43 Dateien, 360 Tests bestanden |
| Reviewer-Tests Rust (`review-tests/phase-1-attempt-5.rs`, vorübergehend als `crates/secrets/tests/review_phase1_v5.rs`) | 5 bestanden; `rustfmt`- und `clippy -D warnings`-sauber |
| Reviewer-Tests UI (`review-tests/phase-1-attempt-5.test.ts`, vorübergehend als `ui/src/review/zz-review-p1v5.test.ts`) | 2 bestanden (halten P1v5-N1 und P1v5-N2 fest) |

**Mutationen am Abgleichstest.** Jede wurde nach dem Lauf zurückgenommen.

| Mutation | Ergebnis |
|---|---|
| `uses_by_target` nimmt wieder `vault_source(r)` statt `reference_source(r)` (credman:-Namen fallen aus der Liste) | `every_field_read_under_the_rule_is_in_the_app_list` schlägt fehl: „… is read but not in the app list“ |
| Zweig für `credman:`-Namen in `resolve_field` entfernt (Lesen wie bisher über `resolve`) | schlägt fehl: „the reader names another source than the list (apps/server/own-proxmox/api-scry#TOKEN_SECRET)“ |
| `gitea.rs` liest `"api_token"` statt `"token"` | `readers_name_exactly_the_listed_fields` schlägt fehl: `{"api_token"}` gegenüber `{"token"}` |

**Gesamteindruck.** Die Umsetzung ist knapp und folgt der Spezifikation:

- `credman_source` (`crates/config/src/standard.rs:284-291`) prüft genau die Regel: erstes Segment exakt `apps`, mindestens drei Segmente, gültig für `VaultSource::new` und exakte Rückumwandlung. Damit sind `Apps/…`, `apps/data/…`, `apps//x/…`, `#` und mehr als neun Segmente ausgeschlossen.
- `reference_source` behandelt `vault:` und `credman:` nach der Regel an einer Stelle gleich. Liste, Konflikte und Lesen nutzen sie.
- In `resolve_field` (`crates/secrets/src/lib.rs:162-167`) liest ein Name nach der Regel seinen Eintrag wie der Standard: mit Konfliktprüfung, Zeilenende entfernt und dem Fehler `missing`, der die Vault-Quelle nennt. Er kehrt vor dem Übergangszweig zurück, Vault selbst wird also nie gelesen. Ein Test mit Vault-Attrappe belegt das.
- Konflikte zwischen `vault:`, `credman:` und Standard in anderer Schreibweise ergeben an jedem Feld einen Fehler. Kein Feld wird gelesen, und auch das Speichern von Hand ist ausgeschlossen. Der Reviewer-Test belegt das, ebenso dass kein Wert in Fehlertext oder Debug-Ausgabe steht.
- Der Name des Update-Tokens kann nach der Regel nicht entstehen (kein `apps/…`). Die Vault-Quelle des Update-Tokens als `credman:`-Name ist ein eigener Eintrag und kein Konflikt, wie beim gleichlautenden `vault:`-Verweis.
- Die Seite „Zugangsdaten“ speichert nur Namen der aktuellen Liste (`store_listed`). Ein `credman:`-Name nach der Regel steht in der Liste und ist dort speicherbar, ein Name von Hand nicht (Reviewer-Test).

**Was vorher ging, geht weiter.** Ein `credman:apps/…`-Name nach der Regel las schon vorher denselben Eintrag (gleicher Name dank Rückumwandlung). Neu sind nur drei Dinge: Das Zeilenende wird entfernt, die Fehlermeldung nennt Castellan und die Vault-Quelle, und Castellan füllt den Eintrag. Andere `credman:`-Namen und `env:` laufen unverändert über `resolve`. Der Wechsel des GitHub-Standards betrifft nur den Abschnitt „Unreleased“, eine Migration ist nicht nötig.

## Status der Befunde aus Versuch 4

| ID | Status | Nachweis |
|---|---|---|
| P1v4-N1 (Platzhalter der Quelle „Vault“ mit alter Struktur) | **behoben** (schon in `ef75ae2`) | `ui/src/settings/Field.svelte:317` zeigt `apps/server/name/api-scry#TOKEN`; die Doc-Kommentare `crates/config/src/secret_ref.rs:9` und `crates/secrets/src/lib.rs:51` nennen die neue Struktur. `c038503` stellt zusätzlich die Fehlertexte `VAULT_NO_FIELD`/`VAULT_NO_MOUNT` um (`secret_ref.rs:73-77`). |
| P1v4-N2 (Konfliktfelder in Typ-, nicht in Dateireihenfolge) | **offen** (niedrig) | `crates/config/src/standard.rs:512` („in the order of the configuration“) und `:537` („in configuration order“) sind unverändert. Der neue Test sagt selbst „In the order of the types in the configuration“ (`standard.rs:779`). |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Namensregel genau, Konflikte und Update-Token richtig, kein Vault-Rückgriff für credman:-Namen, Liste und Lesen stimmen in allen Formen überein, nichts Bestehendes bricht. Abzug für P1v5-N1: Der neue Platzhalter lädt zu einem credman:-Namen mit `#` ein, der ohne Hinweis außerhalb der Liste landet. |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle vier Punkte umgesetzt: GitHub-Standard, credman:-Namen nach der Regel (Liste, Lesen, Fehler, Konflikte), Platzhalter mit Vault-Quelle bei unveränderter Seite „Zugangsdaten“, Abgleichstest samt Update-Token-Test. Der Standard-Eintrag als Name gilt in der Wirkung wie leer (gleicher Eintrag, gleiche Quelle). |
| Sicherheit | 15 % | 9.0 | Keine Werte in Fehlern, Debug-Ausgaben oder der Liste (geprüft). Schreibbar von Hand werden nur Namen unter `apps/`, also enger als bei `vault:`. SECURITY.md nennt diesen zweiten Weg noch nicht (P1v5-N3). |
| Testqualität & Abdeckung | 15 % | 9.0 | Der Abgleichstest geht über `Secrets::resolve_field` mit aufzeichnendem Tresor und deckt je Feld leer, `vault:`, credman: nach der Regel, Standard als Name, credman: von Hand und `env:` ab, dazu einen Quelltext-Scan der Leser und die Abdeckung aller Typen. Alle drei Mutationen werden erkannt. Kleine Lücken: Der Test geht nicht durch `Ctx::credential` selbst (die `KIND`-Bindung kommt aus demselben Makro, das Risiko ist gering), und es gibt keinen UI-Test für credman:-Namen nach der Regel. |
| Codequalität & Architektur | 10 % | 9.0 | Eine Funktion je Regel (`credman_source`, `reference_source`), kein doppelter Code, Schichten sauber, Doc-Kommentare aktuell. Eine überlange Zeile im Doc-Kommentar von `needed` (`standard.rs:603`) ist rein kosmetisch. |
| Dokumentation | 10 % | 8.4 | CHANGELOG, Architektur, Konfiguration (eigene Tabellenzeile) und Integrationen sind richtig nachgezogen. Abzug: `docs/settings.md` zeigt noch den alten Platzhalter und sagt nichts zu credman:-Namen nach der Regel, SECURITY.md nennt nur `vault:` (P1v5-N3), P1v4-N2 ist weiter offen. |

**Rechnung:**
0.30 × 8.8 + 0.20 × 9.0 + 0.15 × 9.0 + 0.15 × 9.0 + 0.10 × 9.0 + 0.10 × 8.4
= 2.640 + 1.800 + 1.350 + 1.350 + 0.900 + 0.840 = **8.880 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

**P1v5-N1: Der abgetippte Platzhalter ergibt wieder einen credman:-Namen außerhalb der App-Liste**
- Datei:Zeile: `ui/src/settings/Field.svelte:105` (Quelle steht beim leeren Feld auf `credman`), `:314-315` (Platzhalter „Default: apps/…#TOKEN“); `ui/src/settings/secretRef.ts:50-58` (keine Prüfung); `crates/config/src/standard.rs:284-291` (`credman_source` gibt still `None`); `crates/secrets/src/lib.rs:239-246` (Hinweis „store it as … on the settings page Credentials“)
- Beschreibung: Das leere Zugangsfeld zeigt jetzt laut Spezifikation die Vault-Quelle mit `#` (`Standard: apps/server/gitea/api-scry#TOKEN`). Die Quellenauswahl daneben steht dabei auf „Windows-Tresor“. Tippt der Nutzer den gezeigten Standard ab, wird daraus `credman:apps/server/gitea/api-scry#TOKEN`. Weder Oberfläche noch `validate.rs` melden etwas. Der Name folgt nicht der Regel (`#`), steht nicht in der App-Liste und wird als Eintrag mit `#` gelesen, den Castellan nie anlegt. Ein von Castellan gefüllter Eintrag `apps/server/gitea/api-scry/TOKEN` wird dabei übergangen. Die Fehlermeldung empfiehlt, den Wert unter genau diesem Namen auf der Seite „Credentials“ zu speichern, was `store_listed` ablehnt. Das ist derselbe Weg wie die behobene Ursache („gezeigten Standard als credman: getippt, Eintrag fiel aus scry.json“), nur in umgekehrter Richtung, und er entsteht durch den Platzhalterwechsel in diesem Commit. Festgehalten in den Reviewer-Tests `gezeigter_standard_als_credman_name_faellt_aus_der_liste` (Rust) und `P1v5-N1 … wird ohne Hinweis als Tresor-Name übernommen` (UI).
- Auswirkung: Die Integration meldet dauerhaft „nicht gefunden“. Der Hinweis führt in eine Sackgasse. Es geht kein Wert verloren und nichts wird preisgegeben.
- Vorschlag: Ein `credman:`-Name, der mit `apps/` beginnt (ohne Groß/Klein) und nicht der Regel folgt, bekommt eine Warnung an Feld und Datei, z. B. „sieht aus wie eine Vault-Quelle: Quelle ‚Vault‘ wählen oder `/` statt `#` schreiben“. Diese Warnung sollte es in `validate.rs` und in `secretRefProblem` geben. Alternativ übernimmt die Oberfläche eine Eingabe mit `#` unter `apps/` bei Quelle „Windows-Tresor“ als `vault:`. Dazu gehört ein Test.

### Niedrig

**P1v5-N2: Das Feld sagt bei einem credman:-Namen nach der Regel „nur unter scry/ speicherbar“**
- Datei:Zeile: `ui/src/settings/Field.svelte:112`, `:325-326`; `ui/src/settings/texts.ts:216`
- Beschreibung: Für jeden `credman:`-Namen, der nicht mit `scry/` beginnt, zeigt das Feld „Scry can store a value only under a name that starts with "scry/"“. Ein Name nach der Regel (`credman:apps/server/gitea/api-scry/TOKEN`) steht jetzt aber in der App-Liste, Castellan füllt ihn, und auf der Seite „Credentials“ lässt er sich speichern. Festgehalten im UI-Reviewer-Test.
- Auswirkung: Der Text führt in die Irre und verschweigt, dass Castellan den Eintrag füllt.
- Vorschlag: Für Namen nach der Regel einen eigenen Hinweis zeigen, z. B. „Castellan legt diesen Eintrag aus Vault an (apps/…#FELD); von Hand im Bereich ‚Zugangsdaten‘“. Die Regel steht dafür auch in TS (wie `standardSource`).

**P1v5-N3: Doku zu Formularen und Sicherheit nicht nachgezogen**
- Datei:Zeile: `docs/settings.md:105`, `:113`; `SECURITY.md:48-50`
- Beschreibung: `docs/settings.md:105` nennt den Platzhalter noch als „Default: apps/server/proxmox/api-scry/TOKEN_SECRET“ (Eintragsname statt Vault-Quelle). Die Tabellenzeile „Windows Credential Manager“ (`:113`) erwähnt credman:-Namen nach der Regel nicht. SECURITY.md begründet die von Hand schreibbaren Namen nur mit „a `vault:` reference makes its entry name … writable by hand“. Ein `credman:apps/…`-Name nach der Regel tut jetzt dasselbe, beschränkt auf `apps/`.
- Auswirkung: Doku und Verhalten weichen ab, sicherheitlich ändert sich nichts.
- Vorschlag: Platzhalter auf `apps/…#TOKEN_SECRET` stellen, in der Tabelle auf `credman:apps/<pfad>/<FELD>` (configuration.md) verweisen und in SECURITY.md „a `vault:` reference or a `credman:` name under the rule“ schreiben.

## Was für 8.5 fehlt

Nichts, die Schwelle ist erreicht. Keine Punkte sind offen, die eine weitere Runde verlangen. P1v5-N1 sollte trotzdem bald behoben werden, weil der Nutzer sonst genau den Fehler wiederholen kann, den dieser Commit beseitigt. P1v5-N2, P1v5-N3 und P1v4-N2 sind Politur.

## Nicht ausgeführt

- **Windows-Prüfung** (`--target x86_64-pc-windows-gnu`) und **Tests der Crate `scry-app`** liefen nicht. Auf dem Prüfrechner war kaum Platz frei. Die geänderten Teile sind plattformunabhängig (`scry-config`, `scry-secrets`, `scry-update`, Tests in `scry-integrations`, UI), `scry-app` ist nicht berührt.
- **Kein Probestart** der App, kein Zusammenspiel mit Castellan, kein echtes Vault und kein echter Tresor. Verwendet wurden nur Attrappen, `MemoryStore` und ein aufzeichnender Tresor.

## Tests des Reviewers

Beide Dateien wurden vorübergehend in das Repository kopiert, ausgeführt und wieder entfernt. Alle Tests bestehen. Die Tests zu P1v5-N1 und P1v5-N2 halten das **heutige** Verhalten fest. Wer die Befunde behebt, dreht die Erwartungen um und übernimmt die Tests in die regulären Suites.

### `review-tests/phase-1-attempt-5.rs` (als `crates/secrets/tests/review_phase1_v5.rs`; nur vorhandene Abhängigkeiten: `scry-config`, `tokio`)

```rust
//! Reviewer-Tests Phase 1 (Nachtrag „Zugangsdaten aus Standardpfaden“), Versuch 5. Geprüfter
//! Stand: c038503 (GitHub-Standard unter extern/github, credman:-Namen nach der Regel,
//! Abgleichstest).
//!
//! Gehört als Integrationstest in die Crate `scry-secrets` (z. B.
//! `crates/secrets/tests/review_phase1_v5.rs`). Kein echtes Vault, kein echter Tresor: der
//! Tresor als `MemoryStore` (ohne Groß-/Kleinschreibung wie Windows).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use scry_config::standard;
use scry_config::{Config, SecretRef, Severity};
use scry_secrets::app_list::{self, AppList};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};

fn load(text: &str) -> scry_config::Loaded {
    scry_config::load_str(text)
}

fn config(text: &str) -> Config {
    let l = load(text);
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    l.config
}

fn r(s: &str) -> SecretRef {
    s.parse().unwrap()
}

fn listed(c: &Config) -> Vec<String> {
    AppList::from_config(c, true)
        .credentials
        .into_iter()
        .map(|e| e.target)
        .collect()
}

/// P1v5-N1: Der Platzhalter zeigt die Vault-Quelle mit `#`. Als `credman:` abgetippt folgt der
/// Name nicht der Regel: keine Diagnose, nicht in der App-Liste, gelesen wird ein Eintrag mit
/// `#`, den Castellan nie anlegt.
#[tokio::test]
async fn gezeigter_standard_als_credman_name_faellt_aus_der_liste() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/server/gitea/api-scry#TOKEN\"\n",
    );
    assert!(
        !listed(&c)
            .iter()
            .any(|t| t.starts_with("apps/server/gitea"))
    );
    let store = Arc::new(MemoryStore::new());
    store
        .write(
            "apps/server/gitea/api-scry/TOKEN",
            &SecretString::new("von-castellan"),
            None,
        )
        .unwrap();
    let s = Secrets::for_config(store, &c);
    let e = s
        .resolve_field(
            "gitea",
            "git",
            "token",
            Some(&r("credman:apps/server/gitea/api-scry#TOKEN")),
        )
        .await
        .unwrap_err();
    // Der von Castellan gefüllte Eintrag wird nicht gelesen.
    assert_eq!(e.code(), "not-found");
    assert!(!e.to_string().contains("von-castellan"));
}

/// Ein credman:-Name nach der Regel lässt sich auf der Seite „Zugangsdaten“ speichern (er steht
/// in der Liste), ein Name außerhalb der Regel nicht.
#[test]
fn credman_nach_der_regel_ist_auf_der_seite_speicherbar() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/server/team/api-scry/TOKEN\"\n\
         [[integrations.authentik]]\nname = \"auth\"\nurl = \"https://auth.example.internal\"\n\
         token = \"credman:scry/authentik\"\n",
    );
    let store = MemoryStore::new();
    let v = SecretString::new("wert");
    assert_eq!(
        app_list::store_listed(&store, &c, "APPS/server/team/api-scry/token", &v).unwrap(),
        Some("apps/server/team/api-scry/TOKEN".to_owned())
    );
    assert_eq!(
        app_list::store_listed(&store, &c, "scry/authentik", &v).unwrap(),
        None
    );
}

/// Der Standard-Eintrag als Name in einer zweiten Instanz und das leere Feld der ersten sind ein
/// Eintrag mit beiden Zwecken, kein Konflikt; in anderer Schreibweise ein Konflikt, keiner liest.
#[tokio::test]
async fn standard_als_name_und_leeres_feld_sind_ein_eintrag() {
    let c = config(
        "[[integrations.github]]\nname = \"a\"\n\
         [[integrations.github]]\nname = \"b\"\n\
         token = \"credman:apps/extern/github/scry-repos-read/TOKEN\"\n",
    );
    let list = AppList::from_config(&c, true);
    let gh: Vec<_> = list
        .credentials
        .iter()
        .filter(|e| {
            e.target
                .eq_ignore_ascii_case("apps/extern/github/scry-repos-read/TOKEN")
        })
        .collect();
    assert_eq!(gh.len(), 1);
    assert!(gh[0].purpose.contains("„a“") && gh[0].purpose.contains("„b“"));

    let l = load(
        "[[integrations.github]]\nname = \"a\"\n\
         [[integrations.github]]\nname = \"b\"\n\
         token = \"credman:apps/extern/github/Scry-repos-read/TOKEN\"\n",
    );
    let errors: Vec<_> = l
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert!(
        !listed(&l.config)
            .iter()
            .any(|t| t.eq_ignore_ascii_case("apps/extern/github/scry-repos-read/TOKEN"))
    );
    let store = Arc::new(MemoryStore::new());
    store
        .write(
            "apps/extern/github/scry-repos-read/TOKEN",
            &SecretString::new("geheim"),
            None,
        )
        .unwrap();
    let s = Secrets::for_config(store, &l.config);
    for (name, reference) in [
        ("a", None),
        (
            "b",
            Some(r("credman:apps/extern/github/Scry-repos-read/TOKEN")),
        ),
    ] {
        let e = s
            .resolve_field("github", name, "token", reference.as_ref())
            .await
            .unwrap_err();
        assert_eq!(e.code(), "conflict");
        assert!(!e.to_string().contains("geheim"));
        assert!(!format!("{e:?}").contains("geheim"));
    }
}

/// Die Quelle des Update-Tokens als Name nach der Regel ist ein eigener Eintrag und kein
/// Konflikt (wie der gleichlautende `vault:`-Verweis); `credman:latinum/github/releases` bleibt
/// ein Name von Hand (nicht gelistet außer als Update-Token, kein Konflikt).
#[test]
fn quelle_des_update_tokens_als_credman_name() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/extern/github/latinum-releases-read/TOKEN\"\n\
         [[integrations.authentik]]\nname = \"auth\"\nurl = \"https://auth.example.internal\"\n\
         token = \"credman:latinum/github/releases\"\n",
    );
    assert!(standard::conflicts(&c).is_empty());
    let t = listed(&c);
    assert!(t.contains(&"apps/extern/github/latinum-releases-read/TOKEN".to_owned()));
    assert_eq!(
        t.iter()
            .filter(|x| x.as_str() == standard::UPDATE_TOKEN_TARGET)
            .count(),
        1
    );
}

/// Ein Name nach der Regel liest wie der Standard: Zeilenende entfernt, nur Zeilenende ist
/// „leer“ (vorher als Name von Hand: Wert mit Zeilenende).
#[tokio::test]
async fn credman_nach_der_regel_entfernt_das_zeilenende() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/server/gitea/api-scry/TOKEN\"\n",
    );
    let store = Arc::new(MemoryStore::new());
    store
        .write(
            "apps/server/gitea/api-scry/TOKEN",
            &SecretString::new("tok\r\n"),
            None,
        )
        .unwrap();
    let s = Secrets::for_config(store.clone(), &c);
    let gitea = r("credman:apps/server/gitea/api-scry/TOKEN");
    assert_eq!(
        s.resolve_field("gitea", "git", "token", Some(&gitea))
            .await
            .unwrap()
            .expose(),
        "tok"
    );
    store
        .write(
            "apps/server/gitea/api-scry/TOKEN",
            &SecretString::new("\n"),
            None,
        )
        .unwrap();
    let e = s
        .resolve_field("gitea", "git", "token", Some(&gitea))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "empty");
}
```

### `review-tests/phase-1-attempt-5.test.ts` (zum Ausführen nach `ui/src/review/` kopieren)

```ts
// Reviewer-Tests Phase 1 (Nachtrag „Zugangsdaten aus Standardpfaden“), Versuch 5. Geprüfter
// Stand: c038503. Zum Ausführen nach ui/src/review/ kopieren.
//
// Hält P1v5-N1 fest: Das leere Feld zeigt die Vault-Quelle mit `#` als Platzhalter, die Quelle
// steht aber auf „Windows-Tresor“ (credman). Wer den gezeigten Standard abtippt, erhält
// `credman:apps/…#TOKEN`: keine Warnung, nicht nach der Regel, nicht in der App-Liste.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { setLanguage } from '../lib/i18n';
import SchemaForm from '../settings/SchemaForm.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

describe('P1v5-N1: gezeigter Standard als credman:-Name', () => {
  it('wird ohne Hinweis als Tresor-Name übernommen', async () => {
    setLanguage('en');
    render(SchemaForm, {
      props: { schema: schema.$defs.GiteaConfig, type: 'GiteaConfig', root: schema, value: { name: 'git', url: 'https://git.example.internal' } },
    });
    const input = screen.getByPlaceholderText('Default: apps/server/gitea/api-scry#TOKEN') as HTMLInputElement;
    const source = screen.getByRole('combobox', { name: 'Token: source' }) as HTMLSelectElement;
    // Die Quelle steht beim leeren Feld auf dem Windows-Tresor.
    expect(source.value).toBe('credman');
    await fireEvent.change(input, { target: { value: 'apps/server/gitea/api-scry#TOKEN' } });
    expect(source.value).toBe('credman');
    // Kein Problem gemeldet, obwohl der Name nicht der Regel folgt.
    expect(input.getAttribute('aria-invalid')).toBe('false');
    // Der einzige Hinweis spricht vom Präfix scry/.
    expect(screen.getByText(/only under a name that starts with "scry\/"/)).toBeTruthy();
  });

  it('auch ein Name nach der Regel bekommt den Hinweis „nur unter scry/“', async () => {
    setLanguage('en');
    render(SchemaForm, {
      props: {
        schema: schema.$defs.GiteaConfig,
        type: 'GiteaConfig',
        root: schema,
        value: { name: 'git', url: 'https://git.example.internal', token: 'credman:apps/server/gitea/api-scry/TOKEN' },
      },
    });
    // Der Eintrag steht in der App-Liste und lässt sich auf der Seite „Credentials“ speichern.
    expect(screen.getByText(/only under a name that starts with "scry\/"/)).toBeTruthy();
  });
});
```

Abgedeckt:

- `gezeigter_standard_als_credman_name_faellt_aus_der_liste` (P1v5-N1)
- `credman_nach_der_regel_ist_auf_der_seite_speicherbar`: `store_listed` nimmt den Namen nach der Regel an, auch in anderer Schreibweise, und lehnt einen Namen von Hand ab.
- `standard_als_name_und_leeres_feld_sind_ein_eintrag`: ein Eintrag mit beiden Zwecken. In anderer Schreibweise ist es ein Konflikt mit zwei Fehlern; das Feld ist nicht gelistet und wird nicht gelesen, kein Wert steht im Fehler oder in Debug-Ausgaben.
- `quelle_des_update_tokens_als_credman_name`: kein Konflikt, eigener Eintrag, das Update-Token genau einmal.
- `credman_nach_der_regel_entfernt_das_zeilenende`: liest wie der Standard, ein Wert nur aus Zeilenende ergibt `empty`.
- UI-Tests zu P1v5-N1 und P1v5-N2.

Hinweis zur Ablage: Der Prüf-Worktree ist entfernt. Die beiden Testdateien gibt es nur noch als Text in diesem Bericht und müssen bei Bedarf von dort unter `review-tests/` angelegt werden.
