// Review phase 2, attempt 16: layout measurement of the launcher in headless Edge.
// Target: ui/preview/launcher-layout.ts (together with phase-2-attempt-16-layout.html as
// ui/preview/launcher-layout.html), served by `npx vite --config preview/vite.preview.config.ts`.
// Driven by phase-2-attempt-16-layout.sh. Not part of the build; removed after the review.
//
// URL parameters:
//   rows=<visible_results>  n=<results>  lines=<lines of the markdown preview>
//   details=1 (Ctrl+I)  fail=<failed providers>  status=1 (status line)  panel=1 (Tab)
//   notice=1 (hotkey error notice)  preview=0|1 (appearance.preview)
// The page writes its measurements as JSON into <pre id="measure">.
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
    preview: i === 0 ? { type: 'markdown', value: note } : undefined,
    actions: [
      { id: 'open', title: 'Öffnen', risk: 'safe', kind: { type: 'open', target: 'obsidian://x' } },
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
      return null;
    }
    return null;
  },
  { shouldMockEvents: true },
);

const target = document.getElementById('app');
if (target) mount(Launcher, { target });

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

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
  await wait(300);
  if (p.get('details') === '1') {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'i', ctrlKey: true, bubbles: true }));
    await wait(300);
  }
  if (p.get('panel') === '1') {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true }));
    await wait(300);
  }
  const h = (sel: string) => {
    const e = document.querySelector(sel) as HTMLElement | null;
    return e ? { h: Math.round(e.getBoundingClientRect().height), scroll: e.scrollHeight, client: e.clientHeight, top: Math.round(e.getBoundingClientRect().top) } : null;
  };
  const root = document.querySelector('main.launcher') as HTMLElement;
  const out = {
    innerWidth: window.innerWidth,
    root: Math.ceil(root.getBoundingClientRect().height),
    lastResize: resized.at(-1) ?? null,
    listMax: (document.querySelector('.body') as HTMLElement | null)?.style.getPropertyValue('--list-max') ?? null,
    bar: h('.bar'),
    status: h('.status-line'),
    notice: h('.notice'),
    body: h('.body'),
    results: h('.results'),
    preview: h('.preview'),
    problems: h('.problems'),
    footer: h('.footer'),
    panel: h('.panel'),
    previewBesideList: (() => {
      const a = document.querySelector('.results')?.getBoundingClientRect();
      const b = document.querySelector('.preview')?.getBoundingClientRect();
      return a && b ? Math.round(a.top) === Math.round(b.top) && b.left >= a.right - 1 : null;
    })(),
  };
  const pre = document.createElement('pre');
  pre.id = 'measure';
  pre.textContent = JSON.stringify(out);
  document.body.appendChild(pre);
}

void run();
