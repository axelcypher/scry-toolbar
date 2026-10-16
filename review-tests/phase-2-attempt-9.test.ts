// Reviewer-Tests Phase 2, Nachtrag (Versuch 9), Oberfläche.
//
// Gehört nach `ui/src/review/phase-2-attempt-9.test.ts` (Bericht: docs/reviews/phase-2-attempt-9.md).
// Geprüfter Stand: `21186dd` (Texte, Anführungszeichen, Namen der Bereiche, Regeln der Verweise
// aus `d068804`).
//
// Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und schlagen am geprüften
// Stand fehl; sie belegen die Befunde des Berichts. Die übrigen bestehen und sichern ab.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import { fields } from '../settings/labels';
import { commandErrorTexts } from '../settings/messages';
import { secretRefProblem } from '../settings/secretRef';
import { tx } from '../settings/texts';
import { describePath } from '../settings/where';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));
const config = {
  integrations: { homeassistant: [{ name: 'ha' }, {}] },
  web: { engines: [{ name: 'Google' }] },
  obsidian: { vaults: [{ name: 'notes' }] },
};

afterEach(() => setLanguage('en'));

describe('Namen der Bereiche (P2v8-N4)', () => {
  it('lokale Quellen in beiden Sprachen, mit dem Feld dahinter', () => {
    setLanguage('de');
    expect(describePath('files.everything', schema, config, 'de')).toMatch(/^Lokale Quellen › Dateien \(Everything\) › \S/);
    expect(describePath('web.engines[0].url', schema, config, 'de')).toMatch(/^Lokale Quellen › Websuche › .+ › „Google“ › /);
    expect(describePath('obsidian.vaults[0].path', schema, config, 'de')).toMatch(/^Lokale Quellen › Obsidian › .+ › „notes“ › /);
    setLanguage('en');
    expect(describePath('files.everything', schema, config, 'en')).toMatch(/^Local sources › Files \(Everything\) › \S/);
    expect(describePath('web.engines[0].url', schema, config, 'en')).toMatch(/^Local sources › Web search › .+ › "Google" › /);
  });

  // `[providers]` ist im Schema eine Tabelle mit `additionalProperties` (`ProviderSettings`); `describePath`
  // steigt nur über `properties` ab. Die Beschriftungen aus `labels.ts` (`ProviderSettings.weight`:
  // „Gewicht“) greifen deshalb nicht; `enabled` heißt nur zufällig richtig. Schon vor `d068804` so.
  it('befund_ unter einer Quelle tragen die Felder ihre Beschriftung', () => {
    setLanguage('de');
    const p = describePath('providers.files.weight', schema, config, 'de');
    expect(p).toMatch(/^Quellen › Dateien \(Everything\) › /);
    expect(p).toBe('Quellen › Dateien (Everything) › Gewicht');
  });

  it('ein Eintrag ohne Namen heißt „Eintrag n“ in beiden Sprachen', () => {
    setLanguage('de');
    expect(describePath('integrations.homeassistant[1].token', schema, config, 'de')).toBe('Integrationen › Home Assistant › Eintrag 2 › Token');
    setLanguage('en');
    expect(describePath('integrations.homeassistant[1].token', schema, config, 'en')).toMatch(/^Integrations › Home Assistant › \S.* 2 › Token$/);
  });

  it('ein Abschnitt namens providers tiefer im Pfad ist kein Quellen-Abschnitt', () => {
    setLanguage('de');
    // Nur die oberste Ebene ist ein Bereich; `general.providers` gibt es nicht und bleibt roh.
    expect(describePath('general.providers', schema, config, 'de')).toBe('Allgemein › providers');
  });

  // Die Seite „Quellen“ zeigt jede Quelle mit ihrem Namen (`p.info.name`). Für Quellen der
  // Integrationen bleibt im Pfad die Kennung stehen; der Vorschlag aus Versuch 8 (die Namen aus
  // `providers()`) ist nur für die vier lokalen umgesetzt.
  it('befund_ eine Quelle einer Integration heißt im Pfad wie auf der Seite Quellen', () => {
    setLanguage('de');
    // Die Kennung einer Integration ist `<typ>.<name>` (`common::provider_id`), der Pfad also `providers.proxmox.cluster.weight`.
    expect(describePath('providers.proxmox.cluster.weight', schema, config, 'de')).toMatch(/^Quellen › Proxmox VE/);
  });
});

describe('Regeln der Verweise (P2v8-N3)', () => {
  it('Bytes und C1-Steuerzeichen wie im Backend', () => {
    expect(secretRefProblem('credman', 'ä'.repeat(128))).toBeNull();
    expect(secretRefProblem('credman', 'ä'.repeat(129))).toBe('secret.problem.credman-long');
    expect(secretRefProblem('credman', '€'.repeat(85) + 'x')).toBeNull(); // 256 Bytes
    expect(secretRefProblem('credman', '€'.repeat(86))).toBe('secret.problem.credman-long'); // 258 Bytes
    expect(secretRefProblem('credman', '😀'.repeat(64))).toBeNull(); // 256 Bytes, 128 UTF-16-Einheiten
    expect(secretRefProblem('credman', '😀'.repeat(65))).toBe('secret.problem.credman-long');
    for (const c of ['\u0080', '\u0085', '\u009f', '\u007f', '\u0000']) {
      expect(secretRefProblem('credman', `scry/a${c}b`), c.charCodeAt(0).toString(16)).toBe('secret.problem.credman-long');
    }
    // U+00A0 und U+00AD sind keine Steuerzeichen (`char::is_control` ist nur Cc).
    expect(secretRefProblem('credman', 'scry/a b')).toBeNull();
    expect(secretRefProblem('credman', 'scry/a­b')).toBeNull();
  });

  // Das Backend schneidet mit `str::trim` (Unicode White_Space, U+0085 eingeschlossen) ab, die
  // Oberfläche mit `String.prototype.trim` (ohne U+0085). Ein Name mit U+0085 am Ende gilt im
  // Backend als `scry/a` (Rust-Test `backend_schneidet_u0085_am_rand_ab`), am Feld als Fehler.
  it('befund_ U+0085 am Rand wird wie im Backend abgeschnitten', () => {
    expect(secretRefProblem('credman', 'scry/a\u0085')).toBeNull();
  });

  // Gezählt werden jetzt Bytes; der Text sagt weiter „256 druckbare Zeichen“. 129 Umlaute sind
  // 129 Zeichen und werden mit diesem Text abgelehnt.
  it('befund_ die Meldung zu einem zu langen Namen spricht von Bytes', () => {
    setLanguage('de');
    expect(tx('secret.problem.credman-long')).toMatch(/Byte/);
    setLanguage('en');
    expect(tx('secret.problem.credman-long')).toMatch(/byte/);
  });
});

describe('Texte (P2v8-N2)', () => {
  it('deutsche Texte sagen Windows-Anmeldeinformationsverwaltung, nicht Credential Manager', () => {
    for (const [key, text] of Object.entries(commandErrorTexts)) {
      expect(text, key).not.toMatch(/Credential Manager/);
    }
    for (const [key, entry] of Object.entries(fields)) {
      const de = entry.help?.de ?? '';
      expect(de, key).not.toMatch(/Credential Manager/);
    }
  });

  it('der Satz unter dem Feld spricht von einem Wert, nicht nur vom Passwort', () => {
    setLanguage('de');
    expect(tx('secret.about.credman')).toMatch(/^Der Wert \(Passwort, Token oder Schlüssel\)/);
    setLanguage('en');
    expect(tx('secret.about.credman')).toMatch(/^The value \(password, token or key\)/);
  });
});
