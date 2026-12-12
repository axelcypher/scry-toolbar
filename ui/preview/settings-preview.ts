// Development preview of the settings window in a plain browser: the Tauri backend is replaced
// by test data (the real schema and a sample configuration). Not part of the build.
//   preview/settings.html?theme=dark&lang=de#integrations
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import schema from '../../schema/scry.schema.json';

const params = new URLSearchParams(location.search);
const theme = params.get('theme') === 'light' ? 'light' : 'dark';
const language = params.get('lang') === 'en' ? 'en' : 'de';

const config = {
  general: { hotkey: 'Alt+Space', autostart: true },
  appearance: { theme: 'system' },
  web: {
    engines: [
      { name: 'google', keyword: 'g', url: 'https://www.google.com/search?q={query}' },
      { name: 'github', keyword: 'gh', url: 'https://github.com/search?q={query}' },
    ],
  },
  vault: { url: 'https://vault.example.internal', auth: 'token', token: 'credman:scry/vault' },
  integrations: {
    proxmox: [
      { name: 'lab', url: 'https://pve.example.internal:8006', token_id: 'scry@pve!launcher', token_secret: 'credman:scry/proxmox' },
    ],
    homeassistant: [{ name: 'home', url: 'https://ha.example.internal:8123', token: 'credman:scry/ha' }],
    vault: [{ name: 'vault', url: 'https://vault.example.internal:8200' }],
    uptime_kuma: [{ name: 'status', url: 'https://status.example.internal', status_pages: ['homelab'] }],
    services: [{ name: 'photos', url: 'https://photos.example.internal' }],
  },
  ai: { enabled: true },
};

mockWindows('settings');
mockIPC((cmd) => {
  switch (cmd) {
    case 'settings_load':
      return {
        config,
        schema,
        diagnostics: [],
        revision: 'preview',
        config_file: String.raw`C:\Users\me\AppData\Roaming\Scry\scry.toml`,
        data_dir: String.raw`C:\Users\me\AppData\Local\Scry`,
        log_dir: String.raw`C:\Users\me\AppData\Local\Scry\logs`,
        autostart: { state: 'on', error: null },
      };
    case 'ui_state_get':
      return {
        version: '0.1.0', language, theme, accent: theme === 'light' ? '#1f1f1f' : '#f2f2f2', system_accent: theme === 'light' ? '#1f1f1f' : '#f2f2f2', backdrop: 'none', width: 720,
        visible_results: 8, font_scale: 1, animations: false, status_line: true, preview: true,
        hotkey: 'Alt+Space', hotkey_error: null, diagnostics: [],
      };
    case 'secrets_list':
      return [{ target: 'scry/proxmox', user_name: 'scry', comment: 'Scry' }, { target: 'scry/ha', user_name: 'scry', comment: 'Scry' }];
    case 'providers':
      return [
        ['apps', 'Anwendungen', null, true, false],
        ['files', 'Dateien', 'f', true, false],
        ['obsidian', 'Obsidian', 'o', true, false],
        ['calc', 'Rechner', '=', true, false],
        ['web.g', 'Google', 'g', false, false],
        ['windows', 'Fenster', 'w', true, true],
        ['system', 'System', 'sys', true, true],
        ['proxmox.lab', 'Proxmox lab', 'px', false, true],
      ].map(([id, name, keyword, global, changes]) => ({
        info: { id, name, keyword, global, remote: String(id).startsWith('proxmox.'), mode: 'full', weight: 1, icon: null, audit: true, changes },
        enabled: true,
        global,
        keyword,
        weight: 1,
        max_results: 20,
      }));
    case 'local_status':
      return { everything: { running: true, program: String.raw`C:\Program Files\Everything\Everything.exe` }, obsidian: { indexing: false, vaults: [{ name: 'homelab-docs', path: String.raw`D:\Notes\homelab-docs`, notes: 412 }], unreachable: [] }, apps: { reading: false, count: 231 } };
    case 'audit_entries':
      return [];
    case 'ai_check':
      return [
        { tool: 'claude', enabled: true, program: String.raw`C:\Users\me\.local\bin\claude.exe`, source: 'path', version: '2.1.0' },
        { tool: 'codex', enabled: true, program: String.raw`C:\Users\me\AppData\Roaming\npm\node_modules\@openai\codex\codex.exe`, source: 'npm-package', version: '0.160.1' },
      ];
    default:
      return null;
  }
}, { shouldMockEvents: true });

await import('../src/settings/main');

// ?expand=1: open every list entry (for screenshots of entry forms).
if (params.get('expand') === '1') {
  setTimeout(() => {
    for (const b of document.querySelectorAll<HTMLButtonElement>('.expander')) b.click();
    for (const d of document.querySelectorAll<HTMLDetailsElement>('details.advanced')) d.open = true;
  }, 1200);
  setTimeout(() => {
    for (const d of document.querySelectorAll<HTMLDetailsElement>('details.advanced')) d.open = true;
  }, 1800);
}
