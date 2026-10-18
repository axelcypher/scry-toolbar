// Review phase 2, attempt 18: layout measurement of the launcher in headless Edge with a limited
// work area. Target: ui/preview/launcher-layout.ts (together with phase-2-attempt-16-layout.html
// as ui/preview/launcher-layout.html), served by `npx vite --config preview/vite.preview.config.ts`.
// Driven by phase-2-attempt-18-layout.sh. Not part of the build; removed after the review.
// Based on phase-2-attempt-17-layout.ts; new: avail2, back, positions of follow-up and footer
// relative to the launcher's top (to see whether they are inside `avail`).
//
// URL parameters (as in attempt 16, plus):
//   avail2=<px>         afterwards `launcher_resize` answers this, and `launcher-shown` comes
//                       (the launcher is shown again on another monitor, same content)
//   back=1              after the AI answer, Escape goes back to the search (and results again)
//   avail=<logical px>  what `launcher_resize` answers (the monitor's work area; 0 = unknown)
//   ai=1                the first result asks the AI; Enter opens the answer view, a long answer
//   confirm=1           the first action needs a confirmation (Enter shows the prompt)
//   answer=<lines>      lines of the AI answer (default 200)
// The page writes its measurements as JSON into <pre id="measure">: besides the heights, every
// height sent to `launcher_resize` (to see whether the loop settles) and whether the content fits
// into `avail` (`fits`).
import { emit } from '@tauri-apps/api/event';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { mount } from 'svelte';
import '../src/styles/base.css';
import Launcher from '../src/launcher/Launcher.svelte';

const p = new URLSearchParams(location.search);
const num = (k: string, d: number) => Number(p.get(k) ?? d);
const rows = num('rows', 8);
const n = num('n', 1);
const lines = num('lines', 200);
const fail = num('fail', 0);
let avail = num('avail', 0);
const avail2 = num('avail2', 0);
const back = p.get('back') === '1';
const ai = p.get('ai') === '1';
const confirmIt = p.get('confirm') === '1';
const answerLines = num('answer', 200);

const resized: number[] = [];

const ui = {
  version: '0.1.0', language: 'de', theme: 'dark', accent: '#7c5cff', system_accent: '#7c5cff',
  backdrop: 'none', width: window.innerWidth, visible_results: rows, font_scale: 1, animations: false,
  status_line: p.get('status') === '1', preview: p.get('preview') !== '0', hotkey: 'Alt+Space',
  hotkey_error: p.get('notice') === '1' ? { code: 'in-use', hotkey: 'Alt+Space', detail: null } : null,
  diagnostics: [],
};
const status = p.get('status') === '1'
  ? { empty: false, worst: 'degraded', ok: 10, degraded: 1, down: 0, unknown: 0, problems: [{ source: 'px', title: 'pve', health: 'degraded', detail: 'slow' }], text: 'x' }
  : { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };

const note = Array.from({ length: lines }, (_, i) => `## Abschnitt ${i}\n\nZeile ${i} einer langen Obsidian-Notiz mit etwas Text.`).join('\n\n');
const item = (i: number) => ({
  item: {
    id: `obsidian:note-${i}`,
    title: `Notiz ${i}`,
    subtitle: 'homelab-docs',
    preview: i === 0 && lines > 0 ? { type: 'markdown', value: note } : undefined,
    actions: ai && i === 0
      ? [{ id: 'ask', title: 'Fragen', risk: 'safe', kind: { type: 'invoke', command: 'ai.ask', args: { tool: 'claude', question: 'Wie geht es dem Homelab?' } } }]
      : [
          { id: 'open', title: 'Öffnen', risk: confirmIt ? 'dangerous' : 'safe', kind: { type: 'open', target: 'obsidian://x' } },
          { id: 'copy', title: 'Kopieren', risk: 'safe', kind: { type: 'copy', text: 'x' } },
        ],
  },
  provider: 'obsidian', provider_name: 'Obsidian', score: 1, confirm_default: false,
});
const providers = Array.from({ length: fail }, (_, i) => ({
  id: `px.${i}`, name: `Proxmox ${i}`, state: 'failed', ms: 10,
  error: { kind: 'unavailable', message: 'connection refused' },
}));

mockWindows('launcher');
mockIPC(
  (cmd, args) => {
    if (cmd === 'ui_state_get') return ui;
    if (cmd === 'status_get') return status;
    if (cmd === 'launcher_resize') {
      resized.push((args as { height: number }).height);
      return avail;
    }
    if (cmd === 'ai_ask') return 1;
    if (cmd === 'ai_conversation') return null;
    if (cmd === 'execute' && confirmIt) {
      throw { error: 'confirmation-required', message: 'confirm', token: 'tok', risk: 'dangerous' };
    }
    return null;
  },
  { shouldMockEvents: true },
);

const target = document.getElementById('app');
if (target) mount(Launcher, { target });
// A second observer of the same element: does the browser report every change of its height?
const observed: number[] = [];
const watchRoot = document.querySelector('main.launcher');
if (watchRoot) new ResizeObserver(() => observed.push(Math.ceil(watchRoot.getBoundingClientRect().height))).observe(watchRoot);

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const key = (k: string, extra: KeyboardEventInit = {}) => {
  window.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, ...extra }));
  window.dispatchEvent(new KeyboardEvent('keyup', { key: k, bubbles: true, ...extra }));
};

async function run(): Promise<void> {
  await wait(300);
  await emit('search-update', {
    generation: 1,
    query: { raw: 'notiz', text: 'notiz', keyword: null, generation: 1 },
    items: Array.from({ length: n }, (_, i) => item(i)),
    providers,
    scope: [],
    fallback: false,
    done: true,
  });
  await wait(400);
  if (p.get('details') === '1') {
    key('i', { ctrlKey: true });
    await wait(300);
  }
  if (p.get('panel') === '1') {
    key('Tab');
    await wait(300);
  }
  if (ai || confirmIt) {
    key('Enter');
    await wait(400);
  }
  if (ai) {
    const text = Array.from({ length: answerLines }, (_, i) => `Absatz ${i}: alles in Ordnung, nur pve ist langsam.`).join('\n\n');
    await emit('ai-event', { type: 'started', conversation: 1, turn: 0, tool: 'claude' });
    await emit('ai-event', { type: 'done', conversation: 1, turn: 0, text, session_id: 's' });
    await wait(600);
  }
  const searchUpdate = () => emit('search-update', {
    generation: 2,
    query: { raw: 'notiz', text: 'notiz', keyword: null, generation: 2 },
    items: Array.from({ length: n }, (_, i) => item(i)),
    providers,
    scope: [],
    fallback: false,
    done: true,
  });
  if (ai && back) {
    key('Escape');
    await wait(300);
    await searchUpdate();
    await wait(400);
  }
  if (avail2 > 0) {
    avail = avail2;
    resized.push(-1);
    await emit('launcher-shown', { reset: false, query: null });
    await wait(300);
    if (!ai) await searchUpdate();
    await wait(400);
  }
  // Let the ResizeObserver loop run out: a few rendered frames with time in between.
  const frame = () => Promise.race([new Promise((r) => requestAnimationFrame(() => r(null))), wait(150)]);
  for (let i = 0; i < 6; i++) {
    await frame();
    await wait(100);
  }
  const root = document.querySelector('main.launcher') as HTMLElement;
  const rootTop = root.getBoundingClientRect().top;
  const h = (sel: string) => {
    const e = root.querySelector(sel) as HTMLElement | null;
    if (!e) return null;
    const r = e.getBoundingClientRect();
    return { h: Math.round(r.height), scroll: e.scrollHeight, client: e.clientHeight, top: Math.round(r.top - rootTop), bottom: Math.round(r.bottom - rootTop) };
  };
  const rootH = Math.ceil(root.getBoundingClientRect().height);
  const out = {
    innerWidth: window.innerWidth,
    avail,
    avail2,
    root: rootH,
    fits: avail > 0 ? rootH <= avail : null,
    resized,
    observed,
    listMax: (document.querySelector('.body') as HTMLElement | null)?.style.getPropertyValue('--list-max') ?? null,
    bar: h('.bar'),
    status: h('.status-line'),
    body: h('.body'),
    results: h('.results'),
    preview: h('.preview'),
    problems: h('.problems'),
    confirm: h('.confirm'),
    footer: h('.footer'),
    panel: h('.panel'),
    answer: h('.answer'),
    log: h('.log'),
    logMax: (root.querySelector('.log') as HTMLElement | null)?.style.maxHeight ?? null,
    followup: h('.followup'),
  };
  const pre = document.createElement('pre');
  pre.id = 'measure';
  pre.textContent = JSON.stringify(out);
  document.body.appendChild(pre);
}

void run();
