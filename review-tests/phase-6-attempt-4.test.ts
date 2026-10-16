// Reviewer-Tests Phase 6 (KI), Versuch 4 (Oberfläche) – Nachtrag zu `d068804`.
//
// Gehört nach `ui/src/review/phase-6-attempt-4.test.ts` (Bericht: docs/reviews/phase-6-attempt-4.md).
// Geprüfter Stand: `21186dd`.
//
// Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und schlagen am geprüften
// Stand fehl; sie belegen die Befunde des Berichts. Die übrigen bestehen und sichern ab.

import { afterEach, describe, expect, it } from 'vitest';
import { addFollowUp, applyAiEvent, assignConversation, startAnswer } from '../launcher/answer';
import { aiErrorText, setLanguage } from '../lib/i18n';

afterEach(() => setLanguage('en'));

describe('Sitzung nach tool-used', () => {
  it('ein späterer Zug mit neuer Sitzung setzt sie wieder; ein Fehler eines anderen Zugs löscht nichts außer bei tool-used', () => {
    let a = assignConversation(startAnswer('codex', 'eins', null), 3);
    a = applyAiEvent(a, { type: 'done', conversation: 3, turn: 0, text: 'erste', session_id: 'A' });
    a = addFollowUp(a, 'zwei');
    a = applyAiEvent(a, { type: 'failed', conversation: 3, turn: 1, error: { code: 'tool-used', message: 'x' } });
    expect(a.sessionId).toBeNull();
    expect(a.exchanges[0]!.status).toBe('done');
    expect(a.exchanges[0]!.answer).toBe('erste');
    a = addFollowUp(a, 'drei');
    a = applyAiEvent(a, { type: 'done', conversation: 3, turn: 2, text: 'dritte', session_id: 'C' });
    expect(a.sessionId).toBe('C');
    a = addFollowUp(a, 'vier');
    a = applyAiEvent(a, { type: 'failed', conversation: 3, turn: 3, error: { code: 'rate-limited', message: 'x' } });
    expect(a.sessionId).toBe('C');
  });
});

describe('Text zu tool-used', () => {
  it('nennt das Programm und das sofortige Ende', () => {
    setLanguage('de');
    expect(aiErrorText({ code: 'tool-used', message: 'x' }, 'codex')).toMatch(/Codex.*sofort beendet/);
    setLanguage('en');
    expect(aiErrorText({ code: 'tool-used', message: 'x' }, 'codex')).toMatch(/Codex.*ended it at once/);
  });

  // Seit der Positivliste kommt `tool-used` auch mit `ai.codex_read_files = true` (ein Unteragent,
  // ein MCP-Werkzeug, eine Dateiänderung, eine neue Art). Der Text sagt dann „ohne Dateizugriff“
  // und „Befehl oder Datei“, obwohl Befehle erlaubt waren und etwas anderes gestartet wurde.
  it('befund_ der Text passt auch mit Freigabe und für andere Werkzeuge als Befehle', () => {
    setLanguage('de');
    const de = aiErrorText({ code: 'tool-used', message: 'Codex started a collab_tool_call item, which Scry does not allow' }, 'codex');
    expect(de).not.toMatch(/ohne Dateizugriff/);
    setLanguage('en');
    const en = aiErrorText({ code: 'tool-used', message: 'Codex started a collab_tool_call item, which Scry does not allow' }, 'codex');
    expect(en).not.toMatch(/without file access/);
  });
});
