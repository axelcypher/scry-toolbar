# Review Phase 5 – Network, home and services (Versuch 1)

**Note: 8.2 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-5`, Commit `601bd89`. Umfang sind die Phase-5-Commits aus
`git log --oneline 9e27d16..601bd89`, ohne die eingemergten Nacharbeiten zu Phase 4; die prüft
ein anderer Reviewer. Kern der Phase:

- `crates/config/src/integrations/home.rs`;
- zehn neue Module in `crates/integrations/src/` (`homeassistant`, `opnsense`, `unifi`,
  `synology`, `vault`, `authentik`, `uptime_kuma`, `traefik`, `gitea`, `github`) und `forge.rs`;
- die Änderungen an `common.rs`, `lib.rs` und `crates/net/src/{client,error}.rs`;
- `crates/integrations/tests/read_only.rs`;
- die Seite „Integrationen“ mit `labels.ts` und den Icons;
- die Doku (`integrations.md`, `configuration.md`, `SECURITY.md`, `CHANGELOG.md`).

## Zusammenfassung

Phase 5 liefert alle zehn Systeme der Roadmap mit Suche, Aktionen und Status, so wie es die
Inventartabelle vorsieht:

- **Home Assistant:** Entitäten mit Bereichen; Schalten, Helligkeit, Skripte, Szenen,
  Automatisierungen, Thermostat, Abdeckungen, Schlösser und Staubsauger; Status gewählter
  Entitäten und ausstehender Updates.
- **OPNsense:** Schnittstellen, Gateways, Dienste; Dienst neu starten oder starten; Gateways und
  Firmware.
- **UniFi Network:** Geräte und Clients über die lokale Integration API; Gerät neu starten.
- **Synology DSM:** Freigaben und Volumes; Volume- und Laufwerkszustand; Sitzung mit erneuter
  Anmeldung.
- **Vault:** Versiegelungszustand über `sys/health` ohne Token.
- **authentik:** Anwendungen und Outposts; Outpost-Zustand.
- **Uptime Kuma:** Monitore öffentlicher Statusseiten ohne Anmeldung.
- **Traefik:** HTTP-Router als Dienstkatalog nur aus einfachen `Host`-Regeln; Router- und
  Serverfehler.
- **Gitea/Forgejo und GitHub:** Repositories; Fehlschläge der Workflows auf dem
  Standard-Branch. GitHub fragt mit `ETag` und pausiert bei erschöpftem Ratenlimit.

Dazu kommen die Einstellungsseite für alle zehn Typen und „Verbindung prüfen“. Ein
Integrationstest belegt, dass Einträge mit `mode = "read-only"` über die Engine keine Änderung
anbieten oder ausführen.

Handwerklich ist das sorgfältig:

- Die API-Formen sind tolerant (Zahlen als Text, `null`-Listen, fehlende Felder, Platzhalter
  `~` bei OPNsense).
- Pfadsegmente werden kodiert. Aktionen prüfen Ziel und Argumente gegen die Inventur.
- Die Risikostufen passen: Abdeckung öffnen, Schloss aufschließen sowie Dienst- und
  Geräteneustart sind „gefährlich“.
- Adressen aus Antworten laufen durch `forge::web_address`: nur http(s), ohne Benutzerdaten.
  SSH-Adressen werden nur kopiert und nur, wenn sie wie eine aussehen.
- Jedes Token wird zusätzlich nackt zum Schwärzen angemeldet. Das DSM-Passwort und die
  Sitzungs-ID stehen nur in POST-Bodies (Reviewer-Test).
- Die Doku nennt für jedes System die nötigen Rechte und wie man das Konto oder Token anlegt.
- Alle Prüfläufe sind grün.

Für die Abnahme reicht es noch nicht:

- **Ein abgelehntes DSM-Passwort wird bei jeder Suche und jeder Abfrage erneut gesendet**
  (P5-H1). Sechs Suchen ergeben sechs Anmeldeversuche. DSMs „Auto Block“ sperrt die Adresse des
  Rechners nach wenigen Fehlversuchen, dann auch für den Browser und die Freigaben des Nutzers.
- **Die ersten fünf Module halten den Statusvertrag aus Phase 4 nicht ein** (P5-M1). Home
  Assistant, OPNsense, UniFi, Synology und Vault leeren in `poll` den Such-Cache: nach einer
  fehlgeschlagenen Abfrage gibt es keine letzte Liste und kein „stale“. Home Assistant, OPNsense
  und UniFi fragen im Status zudem dreimal. Die Doku sagt für alle Systeme das Gegenteil.
- **Teilausfälle verlieren ihre letzte Antwort** (P5-M2), anders als die Nacharbeit zu P4v2-M1.
  Bei authentik, Uptime Kuma, Traefik und Gitea/GitHub verschwinden die bestätigten Störungen
  eines einmal nicht lesbaren Teils. Bei OPNsense, UniFi und Synology lässt ein einzelner Teil
  sogar die ganze Abfrage scheitern.

## Status früherer Befunde

Für Phase 5 ist dies der erste Bericht; frühere Befunde gibt es nicht. Die Muster aus Phase 4
(P4-N3 „Status-Poll leert den Such-Cache“, P4-N9 „Status ohne Wiederholung“, P4v2-M1
„Teilausfälle behalten die letzte Antwort“) wurden für die neuen Module mitgeprüft. Sie sind
dort nur teilweise übernommen, siehe P5-M1 und P5-M2.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.6 | API-Formen und Zustandsabbildungen stimmen weitgehend. Sorgfältig gelöst: Sitzungserneuerung (106/107/119), 105 als fehlendes Recht, Vault-Codes als Rückfall, Seitenlogik (authentik `next`, Traefik `X-Next-Page`, Gitea `X-Total-Count`, UniFi `totalCount`), ETag/304, Pause bei erschöpftem Limit, keine Wiederholung bei langem `Retry-After`. Abzüge: wiederholte Fehlanmeldung bei DSM (H1), Cache und Wiederholungen in fünf Modulen (M1), Teilausfälle (M2), Türen und Fenster als „down“ (N1), verneinte Gruppen bei Traefik (N2), sekundäres Limit ohne Header (N3). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles aus Roadmap und Inventar ist da, dazu Einstellungsseite, Verbindungsprüfung und Nur-lesen für alle zehn Typen. Klein: Traefik-Router stehen neben den Lesezeichen von `services` statt in deren Katalog (doppelte Treffer, keine HTTP-/TLS-Prüfung der gefundenen Adressen, N6). Die Reparaturen von Home Assistant fehlen bewusst (WebSocket) und sind dokumentiert. |
| Sicherheit | 15 % | 8.4 | Secrets nur als `SecretRef`/`SecretString`, Header als sensibel markiert, nackte Werte zum Schwärzen angemeldet. Das DSM-Passwort und die Sitzung stehen nie in einer Adresse. Basic-Auth an einer Stelle. Adressen aus Antworten nur http(s) ohne Benutzerdaten, Traefik nur aus wörtlichen Hostnamen. Risiken und Nur-lesen sind über die Engine getestet. Abzug: H1 gefährdet die Verfügbarkeit des NAS für den Nutzer (Sperre der eigenen Adresse) und füllt das DSM-Protokoll mit Fehlanmeldungen. |
| Testqualität & Abdeckung | 15 % | 8.2 | 92 neue Tests (88 in den Modulen, `read_only.rs`, drei in `home.rs`) und 4 in `scry-net`. Alle mit realistischen Wiremock-Antworten, Fehlern, Schwärzung, Seiten und Zeitlimits. Zwei vollständige Läufe ohne Ausreißer. Lücken: Die Tests zur letzten Liste prüfen nur „erst Suche, dann Abfrage“, nie die Reihenfolge, in der der Cache geleert wird (M1). Keine Zählung der Statusanfragen in den ersten fünf Modulen, kein Test für Teilausfälle über zwei Abfragen (M2), keiner für eine abgelehnte Anmeldung über mehrere Suchen (H1). |
| Codequalität & Architektur | 10 % | 8.2 | Gleichförmige Module, `forge.rs` bündelt Gitea und GitHub sauber (`Repo`, `Verdict`, `RunMemory`). Klare Kommentare, Fachlogik bleibt in den Crates. Abzüge: zwei Generationen von Modulen nebeneinander (die ersten fünf ohne `common::clients`/`get_fresh`/`mark_stale`, M1); `present` steht in `opnsense.rs`, `unifi.rs` und `synology.rs` erneut neben `common::present`; die Statusabfragen von UniFi und OPNsense laden mehr als nötig (N5). |
| Dokumentation | 10 % | 8.0 | Je System ein guter Abschnitt mit Beispiel, Verhalten, Status und Rechten; `configuration.md` nennt alle Schlüssel; `CHANGELOG.md` ist vollständig. Abweichungen: Statusvertrag und Teilausfälle stimmen für viele Module nicht (M1, M2); „repairs“ im Schema; UniFi selbst gehostet oder nicht; doppelte Überschrift in `SECURITY.md`; Modellname in den Commit-Zeilen (N4). |

**Rechnung:** 0.30 · 7.6 + 0.20 · 9.0 + 0.15 · 8.4 + 0.15 · 8.2 + 0.10 · 8.2 + 0.10 · 8.0
= 2.28 + 1.80 + 1.26 + 1.23 + 0.82 + 0.80 = **8.19 → 8.2**

## Prüfläufe

Alle Läufe auf dem Stand `601bd89`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR` unter `%TEMP%\scry-target-p5`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün: 682 Tests bestanden, 9 ignoriert (Netzwerk/Everything/Hotkey), 0 fehlgeschlagen; davon 178 Unit-Tests in `scry-integrations` |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 24 Dateien, 182 Tests |

Die Läufe fanden direkt nach dem Neubau statt, während ein zweiter Reviewer parallel baute. Es
gab keinen Ausfall. Ein zweiter Lauf von `scry-integrations` und `scry-net` war ebenfalls grün.
Flakiness wurde nicht beobachtet.

## Befunde

### Hoch

#### P5-H1 – Ein abgelehntes DSM-Passwort wird bei jeder Suche und jeder Abfrage erneut gesendet

- Datei:Zeile:
  - `crates/integrations/src/synology.rs:384-393`: `call` meldet sich an, sobald keine Sitzung
    besteht.
  - `crates/integrations/src/synology.rs:315-336`: `login` merkt sich keinen Fehlschlag.
  - `crates/integrations/src/common.rs:226-243`: Der Cache speichert nur Erfolge, also beginnt
    jeder neue Abruf wieder mit einer Anmeldung.
- Beschreibung: Lehnt DSM die Anmeldung ab (400 falsches Passwort, 401 deaktiviert, 407 Adresse
  gesperrt, 408–410 abgelaufen), versucht Scry es beim nächsten Abruf sofort wieder. Remote-Quellen
  sind global (`ProviderInfo::remote`) und werden nach 120 ms Entprellung bei fast jeder Eingabe
  gefragt (`crates/config/src/model.rs:244`), dazu jede Minute vom Status.
- Auswirkung: Nach einer Passwortänderung am NAS schickt jedes Tippen im Launcher einen weiteren
  Fehlversuch. DSMs „Auto Block“ (Systemsteuerung → Sicherheit → Konto) sperrt dann die Adresse
  des Rechners, typisch nach 10 Versuchen in 5 Minuten. Die Sperre gilt auch für den Browser und
  die SMB-Freigaben des Nutzers. Ein 407 verlängert die Sperre, weil Scry weiter anklopft.
  Mindestens füllt sich das DSM-Protokoll mit Fehlanmeldungen samt Benachrichtigungen. Beleg:
  `befund_synology_a_rejected_password_is_not_tried_on_every_search` zählt 6 Anmeldeversuche in
  6 Suchen.
- Vorschlag: Eine abgelehnte Anmeldung (400–410) merken, mit ihrer Fehlermeldung, und bis zum
  Neuladen der Konfiguration oder einer Wartezeit nicht wiederholen. Sinnvoll sind mindestens
  einige Minuten, aufsteigend; „Verbindung prüfen“ darf es sofort erneut versuchen. Bis dahin
  den gemerkten Fehler zurückgeben. Dasselbe ist für 401 bei Home Assistant erwägenswert, dessen
  `ip_ban_enabled` mit `login_attempts_threshold` ebenfalls sperrt, wenn es eingerichtet ist.

### Mittel

#### P5-M1 – Home Assistant, OPNsense, UniFi, Synology und Vault halten den Statusvertrag aus Phase 4 nicht ein

- Datei:Zeile:
  - `crates/integrations/src/homeassistant.rs:609` und `:961`;
  - `crates/integrations/src/opnsense.rs:255` und `:634`;
  - `crates/integrations/src/unifi.rs:227` und `:534`;
  - `crates/integrations/src/synology.rs:287` und `:758`;
  - `crates/integrations/src/vault.rs:299`.
  - Die Zusage steht in `docs/integrations.md:41-42` („A poll asks the system once, without
    retries“) und `:58-59` („also after a failed status poll; such results carry the badge
    *stale*“).
- Beschreibung: Die fünf zuerst geschriebenen Module nutzen nur den wiederholenden Client
  (`common::http`). In `poll` rufen sie `cache.invalidate()` und dann `cache.get()` auf. Die
  späteren fünf Module dagegen nutzen `common::clients`, `get_fresh` und `mark_stale`, wie die
  Nacharbeit zu P4-N3 und P4-N9 es eingeführt hat. Folgen bei den ersten fünf:
  1. Eine fehlgeschlagene Statusabfrage verwirft die letzte Liste. Die nächste Suche scheitert
     mit einem Fehler, statt die letzte Liste mit „stale“ zu zeigen. Der Statustakt (30–60 s)
     ist kürzer als die Rückfallzeit (10 × TTL), deshalb greift der Rückfall praktisch nie.
  2. Home Assistant, OPNsense und UniFi fragen im Status bei 5xx oder Zeitüberschreitung bis zu
     dreimal. Ein toter Server wird erst nach bis zu 3 × Zeitlimit plus Pausen gemeldet.
     Synology ist nur zufällig nicht betroffen (nur POST); Vault nutzt `check_http`.
  3. `mark_stale` fehlt in allen fünf Suchen.
  Die eigenen Tests (`homeassistant.rs:1599`, `opnsense.rs:1052`, `unifi.rs:852`,
  `synology.rs:1134`) fragen erst die Suche und dann den Status ab und übersehen das deshalb.
- Auswirkung: Fällt Home Assistant, die Firewall, die UniFi-Konsole oder das NAS kurz aus, sind
  ihre Treffer nach der nächsten Statusabfrage weg, statt mit „veraltet“ stehen zu bleiben. Der
  Status meldet einen Ausfall später als zugesagt, und die Doku stimmt für die Hälfte der
  Phase-5-Systeme nicht. Belege: `befund_home_assistant_search_keeps_the_last_list_after_a_failed_poll`,
  `befund_opnsense_…`, `befund_unifi_…`, `befund_synology_…` sowie
  `befund_home_assistant_and_opnsense_polls_ask_once` mit je 3 statt 1 Anfrage.
- Vorschlag: Die fünf Module auf das Muster der späteren umstellen:
  - `common::clients`;
  - `fetch(&self, http)`;
  - `cache.get_fresh(|| self.fetch(&self.check))` in `poll`;
  - `common::mark_stale` in `search`.
  Für Synology braucht der Status-Client dieselbe Sitzung. Für Vault reicht `get_fresh`, weil
  der Rückfall dort ohnehin „nicht erreichbar“ ist. Die Reviewer-Tests übernehmen.

#### P5-M2 – Teilausfälle verlieren ihre letzte Antwort oder lassen die ganze Abfrage scheitern

- Datei:Zeile:
  - Ein Teil fällt aus, und seine bestätigten Störungen verschwinden:
    - `crates/integrations/src/authentik.rs:379-396` (Anwendungen oder Outposts);
    - `crates/integrations/src/uptime_kuma.rs:366-381` (eine Statusseite);
    - `crates/integrations/src/traefik.rs:417-435` (die Dienste);
    - `crates/integrations/src/gitea.rs:274-289` und `crates/integrations/src/github.rs:474-490`
      (ein Besitzer). Dazu verwirft `crates/integrations/src/forge.rs:512-516` die Urteile der
      Repositories, die dann fehlen.
  - Ein Teil reißt das Ganze mit:
    - `crates/integrations/src/opnsense.rs:664`: Fehler des Firmware-Status außer 401/403;
    - `crates/integrations/src/opnsense.rs:310-319`: Gateways oder Dienste;
    - `crates/integrations/src/unifi.rs:309-313`: Clients;
    - `crates/integrations/src/synology.rs:510-519`: ein Freigaben- oder Speicherfehler außer
      105, etwa 102/103 bei einer anderen DSM-Version.
  - Die Zusage steht in `docs/integrations.md:50-56` („When one part of a system fails to answer
    once, what it held last time stays in place … its confirmed problems do not vanish“).
- Beschreibung: Komodo, Kubernetes und PBS übernehmen seit der Nacharbeit zu P4v2-M1 einen
  ausgefallenen Teil aus `cache.last()`. Die Phase-5-Module tun das nicht. Bei authentik, Uptime
  Kuma, Traefik und den Forges erscheint nur eine „unbekannt“-Prüfung für die Liste. Die
  bestätigten Störungen der Outposts, Monitore, Dienste oder Repositories darin verschwinden
  samt Historie und brauchen danach wieder zwei Abfragen. Bei OPNsense, UniFi und Synology fehlt
  die Behandlung ganz: Ein nicht lesbarer Teil (Clients, Dienste, Firmware-Status, Storage)
  lässt Suche und Status des ganzen Systems scheitern.
- Auswirkung: Ein einziger Fehler einer Liste reicht, damit ein bestätigt ausgefallener Monitor
  oder Outpost für zwei Abfragen aus Statuszeile und Tray verschwindet. Bei UniFi nimmt ein
  Fehler der Client-Liste die Prüfungen aller Access Points mit. Belege:
  `befund_authentik_outpost_problems_stay_when_the_list_fails_once`,
  `befund_uptime_kuma_monitors_stay_when_their_page_fails_once`,
  `befund_opnsense_gateways_stay_when_the_firmware_status_fails`.
- Vorschlag: Für jeden Teil (Liste, Seite, Besitzer) bei einem Fehler den Stand aus
  `cache.last()` übernehmen und den Teil weiter als nicht lesbar melden, wie in `komodo.rs:561`.
  Bei OPNsense, UniFi und Synology die Teile getrennt behandeln: Firmware-Fehler als „unbekannt“,
  Clients oder Dienste als eigene Prüfung. Den Status möglichst nur aus den nötigen Listen
  holen, siehe N5.

### Niedrig

#### P5-N1 – Home Assistant: Türen, Fenster und Bewegungsmelder gelten bei „aus“ als ausgefallen

- Datei:Zeile: `crates/integrations/src/homeassistant.rs:457-464`; Doku
  `docs/integrations.md:332`.
- Beschreibung: Jede `binary_sensor`-Klasse außer den genannten Gefahren- und Problemklassen
  folgt der Regel „aus heißt weg“. Das passt für `connectivity`, `power`, `running`, `plug` und
  `presence`. Bei `door`, `garage_door`, `window`, `opening`, `motion`, `occupancy`, `vibration`
  und `sound` heißt `off` aber geschlossen oder ruhig. Bei `lock` heißt `on` sogar
  aufgeschlossen.
- Auswirkung: Wer das Garagentor in `status_entities` aufnimmt, sieht es geschlossen als
  „down“ und offen als „ok“, also genau umgekehrt. Beleg:
  `befund_home_assistant_a_closed_door_is_not_down`.
- Vorschlag: `off` als Ausfall nur für die Klassen, bei denen das stimmt
  (`connectivity`, `power`, `plug`, `running`, `presence`). Öffnungsklassen offen als „degraded“,
  `lock` `on` als „degraded“; unbekannte Klassen als „ok“ mit Zustandstext. Die Tabelle in der
  Doku entsprechend fassen.

#### P5-N2 – Traefik: eine in Klammern verneinte Regel liefert trotzdem eine Adresse

- Datei:Zeile: `crates/integrations/src/traefik.rs:242`.
- Beschreibung: Erkannt wird nur `!` direkt vor `Host(`. Bei `!(Host(`old.example.internal`))`
  oder `!(Host(…) || Host(…))` gilt der Host als Adresse des Routers.
- Auswirkung: Selten. Der Treffer öffnet dann einen Host, den der Router gerade ausschließt.
  Beleg: `befund_traefik_a_negated_group_gives_no_address`.
- Vorschlag: Regeln mit einer Verneinung vor einer öffnenden Klammer, die das `Host(` umschließt,
  überspringen. Einfacher und genauso sicher: jede Regel mit `!` vor einer Klammer ganz
  verwerfen.

#### P5-N3 – GitHub: sekundäres Limit ohne Header gilt als fehlendes Recht

- Datei:Zeile: `crates/net/src/client.rs:413-446`, `crates/integrations/src/github.rs:330-340`.
- Beschreibung: GitHub beschreibt für das sekundäre Limit auch 403/429 ohne `Retry-After` und
  ohne `x-ratelimit-remaining: 0`, mit dem Hinweis „wait for at least one minute“. Ein solcher
  403 wird zu `Forbidden`. Scry fragt beim nächsten Abruf sofort wieder. In den Runs erscheint
  die Prüfung „das Token darf die Workflow-Läufe nicht lesen“, bei Besitzern „nicht lesbar“.
- Auswirkung: Selten, verlängert aber die Sperre und zeigt eine falsche Ursache. Beleg:
  `befund_github_secondary_limit_without_headers_pauses` (2 statt 1 Anfrage).
- Vorschlag: Bei GitHub einen 403, dessen `message` „rate limit“ enthält, als `RateLimited` ohne
  Wartezeit werten und `DEFAULT_PAUSE` anwenden.

#### P5-N4 – Doku und Kommentare

- Datei:Zeile:
  - `crates/config/src/integrations/home.rs:42-43` und `schema/scry.schema.json:809`: „besides
    pending updates and repairs“. Reparaturen sind nicht Teil des Status (so auch
    `docs/integrations.md:339-340`).
  - `crates/config/src/integrations/home.rs:84` nennt „a UniFi OS console or a self-hosted
    controller“, `docs/configuration.md` und `integrations.md` nur die UniFi-OS-Konsole. Ob ein
    selbst gehosteter Controller `/proxy/network/integration/v1` anbietet, ist nicht belegt.
  - `SECURITY.md:36` und `:73`: zweimal „## Homelab integrations“. Der zweite Abschnitt sagt in
    `:96-97`, die Links der Prüfungen kämen aus der konfigurierten Adresse. Bei Gitea und GitHub
    kommen sie aus der Antwort (`html_url` des Laufs, geprüft über `web_address`).
  - `docs/integrations.md:41-59`: siehe M1 und M2.
  - Alle 25 Commits ohne Merge in `9e27d16..601bd89` tragen in der `Co-Authored-By`-Zeile einen
    Modellnamen. `CLAUDE.md` („Keine Modellnamen in Code, Doku oder Commit-Nachrichten“) verbietet
    das.
- Vorschlag: Texte angleichen, die beiden Abschnitte in `SECURITY.md` zusammenführen. Künftige
  Commits ohne Modellnamen; die bestehende Geschichte nur umschreiben, wenn der Auftraggeber es
  wünscht.

#### P5-N5 – Last der Statusabfragen und Speicher

- Datei:Zeile:
  - `crates/integrations/src/unifi.rs:532-535`: Der Status holt jede Minute alle Clients, bis
    5000 in 25 Seiten, braucht aber nur die Geräte.
  - `crates/integrations/src/opnsense.rs:632-651`: Schnittstellen und Dienste für eine
    Gateway-Prüfung.
  - `crates/integrations/src/github.rs:354-360`: bis zu 128 vollständige Antworten im Speicher.
    Eine Seite mit 100 Repositories hat bei GitHub etwa 0,5 MB.
  - `crates/integrations/src/homeassistant.rs:682-690`: Fehler der Bereiche außer 401/403 werden
    nicht gemerkt; dann geht bei jeder Suche erneut ein Template-POST hinaus.
- Auswirkung: Spürbar nur in großen Netzen; widerspricht aber der Vorgabe „geringe Last“.
- Vorschlag: Für den Status nur die nötigen Listen holen und die übrigen dem Such-Cache lassen.
  Bei GitHub nur die ETags der ersten Seiten und Runs behalten oder nach Größe begrenzen.

#### P5-N6 – Traefik-Router stehen neben dem Dienstkatalog statt in ihm

- Datei:Zeile: `crates/integrations/src/traefik.rs:572-585`; Roadmap „routers → service
  catalogue“.
- Beschreibung: Die gefundenen Router sind eigene Treffer mit Öffnen und Kopieren. Sie werden
  weder mit den Lesezeichen aus `services` abgeglichen noch per HTTP/TLS geprüft.
- Auswirkung: Eine App, die als Lesezeichen und als Router existiert, erscheint zweimal. Für die
  gefundenen Adressen gibt es keine Erreichbarkeit und kein TLS-Ablaufdatum. Die Formulierung
  der Roadmap ist auslegbar, deshalb nur Niedrig.
- Vorschlag: Treffer mit derselben Adresse wie ein Lesezeichen zusammenführen oder ausblenden.
  Optional eine Einstellung, die gefundene Adressen wie `services` prüft.

## Riskante API-Annahmen

Ohne echte Systeme nicht prüfbar; sie sollten mit einem echten Gerät oder Mitschnitt bestätigt
werden:

1. **Synology DSM 6.2:** Die Anmeldung geht über `webapi/entry.cgi`. Unter DSM 6 nennt
   `SYNO.API.Info` für `SYNO.API.Auth` meist `auth.cgi`. Die Doku verspricht „DSM 6.2 and 7“.
   Sicherer wäre es, den Pfad über `SYNO.API.Info` zu erfragen.
2. **Synology `SYNO.Storage.CGI.Storage` `load_info` v1:** nicht offiziell dokumentiert. Andere
   Fehlercodes als 105 (etwa 102/103) lassen die ganze Inventur scheitern (M2).
3. **UniFi selbst gehostet:** siehe N4. Die Integration API v1 mit `X-API-KEY` ist für
   UniFi-OS-Konsolen belegt.
4. **OPNsense `core/service/search` per GET** ohne `rowCount`: Es wird angenommen, dass die
   Voreinstellung alle Zeilen liefert. Ältere Versionen könnten seitenweise antworten (25/50).
5. **OPNsense-Seiten** `ui/routing/configuration` und `ui/core/service`: erst ab 24.1. Ältere
   Versionen öffnen eine 404-Seite.
6. **Gitea `/users/<org>/repos`:** Für Organisationen antwortet Gitea hier mit 200 und den
   sichtbaren Repositories. Der Rückfall auf `/orgs/<owner>/repos` wird praktisch nie genutzt.
   Das ist harmlos, solange `/users/` private Repositories mit Zugriff einschließt.
7. **Uptime Kuma 2.x:** Die Endpunkte `/api/status-page/<slug>` und `/heartbeat/<slug>` und die
   Form `heartbeatList`/`uptimeList` (`<id>_24`) sind für 1.23 belegt. Für 2.0 sollte ein
   Mitschnitt geprüft werden.
8. **GitHub sekundäres Limit ohne Header:** siehe N3.

## Was für 8.5 fehlt

1. **P5-H1**: Abgelehnte DSM-Anmeldungen merken und nicht bei jeder Suche und Abfrage
   wiederholen; Test mit mehreren Suchen und Abfragen.
2. **P5-M1**: Home Assistant, OPNsense, UniFi, Synology und Vault auf `clients`, `get_fresh` und
   `mark_stale` umstellen; Tests in der Reihenfolge „Suche, Abfrage scheitert, Suche“ und mit
   gezählten Statusanfragen.
3. **P5-M2**: Teilausfälle in allen Phase-5-Modulen aus `cache.last()` überbrücken. OPNsense,
   UniFi und Synology sollen Teile getrennt melden statt ganz zu scheitern.
4. Die Reviewer-Tests übernehmen. N1–N4 sind klein und sollten mit erledigt werden.

## Reviewer-Tests

- `review-tests/phase-5-attempt-1.rs`, gehört nach
  `crates/integrations/tests/review_phase5_v1.rs` (nur Abhängigkeiten von `scry-integrations`):
  16 Tests.
  - 12 `befund_`-Tests schlagen erwartungsgemäß fehl:
    - H1 (6 Anmeldungen in 6 Suchen);
    - M1 (letzte Liste nach fehlgeschlagener Abfrage bei Home Assistant, OPNsense, UniFi und
      Synology; 3 statt 1 Statusanfrage bei Home Assistant und OPNsense);
    - M2 (authentik-Outpost, Uptime-Kuma-Monitor, OPNsense-Gateways ohne Firmware-Status);
    - N1, N2, N3.
  - 4 bestehen:
    - Adressen aus Antworten nur http(s) ohne Benutzerdaten; `javascript:`, `file:`, `ftp:`,
      `blank://` und SSH-Adressen mit Optionen werden verworfen.
    - Synology: Passwort und Sitzungs-ID nie in einer Adresse, nur POST, eine Anmeldung für
      Suche und Status.
    - Vault: 503 hinter einem Proxy, der die Parameter verwirft, ist „versiegelt“, mit genau
      einer Anfrage.
    - Traefik: Hosts aus einfachen Regeln neben `PathPrefix`; `HostRegexp`, Platzhalter und
      `!Host` werden verworfen.
- Ausgeführt als vorübergehende Kopie am Zielort, die wieder entfernt ist. Mit der Kopie waren
  `cargo clippy -p scry-integrations --test review_phase5_v1 -- -D warnings` und `rustfmt
  --check` grün.
- Eine TypeScript-Datei gibt es nicht. Die Änderungen an der Oberfläche (zehn Typen,
  Beschriftungen, GitHub ohne Adresse) sind durch `pages.test.ts` abgedeckt; einen Befund gab es
  dort nicht.
- Kein echtes System wurde angesprochen, auch nicht github.com: Alle Server waren
  Wiremock-Instanzen auf `127.0.0.1`. Die App wurde nicht gestartet; die Phase-5-Teile der
  Oberfläche sind über Komponententests geprüft.
