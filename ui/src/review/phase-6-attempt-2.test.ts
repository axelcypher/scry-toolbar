// Reviewer-Tests Phase 6 (KI), Versuch 2 (Oberfläche).
//
// Übernommen aus review-tests/phase-6-attempt-2.test.ts (Abnahme Phase 6, Versuch 2; Bericht:
// docs/reviews/phase-6-attempt-2.md).
// Geprüfter Stand: `4448dc4`.
//
// Alle Tests bestehen am geprüften Stand und sichern die Behebung von P6-H1 und P6-M2 gegen
// weitere Vektoren ab (Mutations-XSS, Groß-/Kleinschreibung, Entitäten, DOM-Clobbering,
// Adressen der Web-Icons).

import { describe, expect, it } from 'vitest';
import { addFollowUp, applyAiEvent, assignConversation, confirmFollowUp, failLast, startAnswer } from '../launcher/answer';
import { remoteIconUrl } from '../lib/fileicon';
import { renderMarkdown } from '../lib/markdown';

/** Elemente und Attribute, die der Filter durchlassen darf (laut `markdown.ts`). */
const TAGS = new Set(
  'a abbr b blockquote br caption cite code dd del details div dl dt em h1 h2 h3 h4 h5 h6 hr i ins kbd li mark ol p pre q s samp small span strong sub summary sup table tbody td tfoot th thead tr u ul var wbr'.split(
    ' ',
  ),
);
const ATTRS = new Set(['title', 'align', 'colspan', 'rowspan', 'start', 'reversed', 'open']);

/** Alles, was nicht auf den Listen steht (ein `class="link"` an `a` ist erlaubt). */
function outside(html: string): string[] {
  const div = document.createElement('div');
  div.innerHTML = html;
  const bad: string[] = [];
  for (const el of div.querySelectorAll('*')) {
    const tag = el.tagName.toLowerCase();
    if (el.namespaceURI !== 'http://www.w3.org/1999/xhtml' || !TAGS.has(tag)) bad.push(`<${tag}>`);
    for (const a of [...el.attributes]) {
      if (ATTRS.has(a.name)) continue;
      if (tag === 'a' && a.name === 'class' && a.value === 'link') continue;
      bad.push(`${tag} ${a.name}=${a.value}`);
    }
  }
  return bad;
}

describe('P6-H1 nachgeprüft: weitere Vektoren', () => {
  it('Mutations-XSS und verschachtelte Namensräume ergeben nur erlaubtes HTML', () => {
    const vectors = [
      '<noscript><p title="</noscript><img src=x onerror=alert(1)>">',
      '<math><mtext><table><mglyph><style><img src=x onerror=alert(1)></style></mglyph></table></mtext></math>',
      '<svg></p><style><a id="</style><img src=1 onerror=alert(1)>">',
      '<form><math><mtext></form><form><mglyph><svg><mtext><style><path id="</style><img onerror=alert(1) src>">',
      '<table><caption><svg><foreignObject><p><img src=x onerror=alert(1)></p></foreignObject></svg></caption></table>',
      '<template><img src=x onerror=alert(1)></template>',
      '<details open ontoggle="alert(1)"><summary>s</summary>d</details>',
      '<DIV STYLE="background:url(https://tracker.example.internal/u)">gross</DIV>',
      '<a href="jav&#x09;ascript:alert(1)">tab</a> <a href="&#106;avascript:alert(1)">ent</a>',
      '<a href="https://tracker.example.internal/x" title="t" onmouseover="alert(1)">m</a>',
      '<img name="getElementById"><form name="cookie"><p id="body" name="x">clobber</p>',
      '<x-widget src="https://tracker.example.internal/c">eigen</x-widget>',
      '<frameset><frame src="https://tracker.example.internal/f"></frameset>',
      '<isindex action="https://tracker.example.internal/i"><keygen>',
      '<marquee onstart="alert(1)">m</marquee><dialog open>d</dialog>',
    ];
    for (const v of vectors) {
      const html = renderMarkdown(v);
      expect(outside(html), v).toEqual([]);
      // Als Tooltip (`title`) darf eine Adresse stehen, auch `javascript:`; sie ist nur Text.
      expect(html, v).not.toMatch(/\s(on[a-z]+|href|src|action|style)=/i);
    }
  });

  it('Markdown-Links jeder Form bleiben Text; der Tooltip ist nur Text', () => {
    const md = [
      '[ref][1]',
      '',
      '[1]: https://tracker.example.internal/ref "Titel"',
      '',
      '[quote](https://tracker.example.internal/q "x\\" onmouseover=\\"alert(1)")',
      '',
      'www.tracker.example.internal/auto und https://tracker.example.internal/bare',
      '',
      '[![bild](https://tracker.example.internal/b.png)](https://tracker.example.internal/link)',
    ].join('\n');
    const html = renderMarkdown(md);
    expect(outside(html)).toEqual([]);
    expect(html).not.toMatch(/\shref=|\ssrc=|onmouseover="/i);
    const div = document.createElement('div');
    div.innerHTML = html;
    const titles = [...div.querySelectorAll('a')].map((a) => a.getAttribute('title'));
    expect(titles).toContain('https://tracker.example.internal/ref');
    expect(titles).toContain('https://tracker.example.internal/link');
    // Das Bild im Link ist sein Alt-Text.
    expect(div.textContent).toContain('bild');
  });

  it('Web-Icons: die Adresse kommt unverändert beim Backend an, auch mit &, #, + und Leerzeichen', () => {
    for (const address of [
      'https://cdn.example.internal/a.svg?x=1&u=https://tracker.example.internal/',
      'https://cdn.example.internal/a b+c.png#frag',
      'https://cdn.example.internal/%2e%2e/ü.png',
    ]) {
      const url = new URL(remoteIconUrl(address));
      expect(url.origin).toBe('http://scry-icon.localhost');
      expect(url.pathname).toBe('/remote');
      expect([...url.searchParams.keys()]).toEqual(['u']);
      expect(url.searchParams.get('u')).toBe(address);
    }
  });
});

describe('P6-M2 nachgeprüft: Zuordnung der Züge', () => {
  it('zwei abgelehnte Rückfragen hintereinander: die dritte bekommt Zug 1 und ihre Antwort', () => {
    let a = assignConversation(startAnswer('codex', 'eins', 'cx'), 5);
    a = applyAiEvent(a, { type: 'done', conversation: 5, turn: 0, text: 'erste', session_id: 't' });
    for (const q of ['zu lang', 'aus']) {
      a = addFollowUp(a, q);
      a = failLast(a, { code: 'too-long', message: 'x' });
    }
    expect(a.exchanges).toHaveLength(1);
    expect(a.refused?.question).toBe('aus');
    a = addFollowUp(a, 'drei');
    a = confirmFollowUp(a, 1)!;
    expect(a).not.toBeNull();
    a = applyAiEvent(a, { type: 'delta', conversation: 5, turn: 1, text: 'dritte' });
    a = applyAiEvent(a, { type: 'done', conversation: 5, turn: 1, text: 'dritte', session_id: 't' });
    expect(a.exchanges.map((e) => [e.question, e.answer, e.status])).toEqual([
      ['eins', 'erste', 'done'],
      ['drei', 'dritte', 'done'],
    ]);
  });

  it('Ereignisse einer fremden Unterhaltung ändern nichts', () => {
    let a = assignConversation(startAnswer('claude', 'eins', 'cc'), 7);
    a = applyAiEvent(a, { type: 'delta', conversation: 8, turn: 0, text: 'fremd' });
    expect(a.exchanges[0]!.answer).toBe('');
  });
});
