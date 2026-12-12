// Types mirroring the serialised Rust structures (scry-core, scry-config, app).

export type Icon =
  | { type: 'builtin'; value: string }
  | { type: 'file'; value: string }
  | { type: 'url'; value: string }
  | { type: 'glyph'; value: string };

export type Tone = 'neutral' | 'info' | 'ok' | 'warning' | 'error';

export interface Badge {
  text: string;
  tone: Tone;
}

export type Preview =
  | { type: 'table'; value: [string, string][] }
  | { type: 'markdown'; value: string }
  | { type: 'text'; value: string }
  | { type: 'image'; value: string };

export type Risk = 'safe' | 'change' | 'dangerous';

export type ActionKind =
  | { type: 'open'; target: string }
  | { type: 'launch'; program: string; args: string[]; cwd: string | null; elevated: boolean }
  | { type: 'copy'; text: string }
  | { type: 'reveal'; path: string }
  | { type: 'set-query'; text: string }
  | { type: 'invoke'; command: string; args: unknown };

export interface Action {
  id: string;
  title: string;
  risk: Risk;
  kind: ActionKind;
  shortcut?: string;
  icon?: Icon;
}

export interface Item {
  id: string;
  title: string;
  subtitle?: string;
  icon?: Icon;
  badges?: Badge[];
  keywords?: string[];
  actions: Action[];
  /** The actions other ways of opening run (ids of `actions`); unset: the defaults. */
  gestures?: Gestures;
  preview?: Preview;
  relevance?: number;
}

/** Ways of opening a result besides Enter, each naming the id of the action it runs. */
export interface Gestures {
  click?: string;
  middle_click?: string;
  ctrl_enter?: string;
  shift_enter?: string;
}

export interface Ranked {
  item: Item;
  provider: string;
  provider_name: string;
  score: number;
  confirm_default: boolean;
}

export interface ProviderError {
  kind: 'config' | 'unavailable' | 'unauthorized' | 'unsupported' | 'invalid-request' | 'failed';
  message: string;
  code?: string;
}

export type ProviderState =
  | { state: 'pending' }
  | { state: 'done'; results: number; ms: number }
  | { state: 'failed'; error: ProviderError; ms: number }
  | { state: 'timed-out' };

export type ProviderProgress = { id: string; name: string } & ProviderState;

export interface Query {
  raw: string;
  text: string;
  keyword: string | null;
  generation: number;
}

export interface SearchUpdate {
  generation: number;
  query: Query;
  items: Ranked[];
  providers: ProviderProgress[];
  scope: string[];
  fallback: boolean;
  done: boolean;
}

export interface ActionOutcome {
  message?: string;
  close: boolean;
  refresh: boolean;
  set_query?: string;
  /** A standard message the interface words itself (`copied`). */
  code?: string;
}

/** Why an action did not run (flat object, see `ExecError` in scry-core). */
export interface ExecError {
  error:
    | 'unknown-item'
    | 'unknown-action'
    | 'confirmation-required'
    | 'read-only'
    | 'provider'
    | 'platform'
    | 'not-allowed'
    | 'audit-unavailable';
  message: string;
  risk?: Risk;
  prompt?: string;
  token?: string;
  provider?: string;
  kind?: string;
  /** Platform errors: `not-found`, `clipboard-busy`, `timeout`, `unavailable`, `failed`. */
  code?: string;
  target?: string;
  detail?: string;
}

export interface Diagnostic {
  severity: 'warning' | 'error';
  path: string;
  line: number | null;
  /** English text; the fallback where the code has no translation. */
  message: string;
  /** Stable code of the message (see `scry_config::load::Diagnostic`). */
  code?: string;
  /** What Scry does about the problem, worded after the message. */
  effects?: string[];
  /** Values of the placeholders of the code and the effects. */
  args?: Record<string, string>;
}

export interface UiState {
  /** The SemVer version (`0.2.0`, `0.2.0-rc.1`); the updater compares this one. */
  version: string;
  /** What people see: `0.2.0 (build 27)`, or `0.2.0` for a local build. */
  version_label: string;
  language: 'de' | 'en';
  theme: 'dark' | 'light';
  /** The colour in use: the configured one, else the default of the theme (white, near-black when light). */
  accent: string;
  /** What an unset `appearance.accent` falls back to: white (dark) or near-black (light), not Windows' colour. */
  system_accent: string;
  backdrop: 'none' | 'mica' | 'acrylic' | 'blur';
  width: number;
  visible_results: number;
  font_scale: number;
  animations: boolean;
  status_line: boolean;
  preview: boolean;
  hotkey: string;
  hotkey_error: HotkeyProblem | null;
  diagnostics: Diagnostic[];
}

export type Health = 'ok' | 'unknown' | 'degraded' | 'down';

/** The homelab's health for the launcher's status line. */
export interface StatusLine {
  empty: boolean;
  worst: Health | null;
  ok: number;
  degraded: number;
  down: number;
  unknown: number;
  problems: { source: string; title: string; health: Health; detail: string | null }[];
  text: string;
}

/** Why the launcher hotkey is not registered. */
export interface HotkeyProblem {
  code: 'in-use' | 'invalid' | 'unavailable' | 'failed';
  hotkey: string;
  detail: string | null;
}

export interface ProviderInfo {
  id: string;
  name: string;
  keyword: string | null;
  global: boolean;
  remote: boolean;
  mode: 'full' | 'read-only';
  weight: number;
  icon: Icon | null;
  /** Actions are recorded in the audit log. */
  audit: boolean;
  /** Has actions that change something: only then does the read-only mode hide anything. */
  changes: boolean;
}

export interface ProviderSummary {
  info: ProviderInfo;
  enabled: boolean;
  global: boolean;
  keyword: string | null;
  weight: number;
  max_results: number;
}

export interface Shown {
  reset: boolean;
  query: string | null;
}

/** One of the AI command line programs. */
export type AiTool = 'claude' | 'codex';

/** Why an AI command or question failed (code of `scry_ai::ErrorCode` or `platform.<kind>`). */
export interface AiFailure {
  code: string;
  /** English text; the fallback where the code has no translation. */
  message: string;
  /** The program's own words (shortened). */
  detail?: string;
  exit_code?: number;
}

/** Progress of a question (`ai-event`), in order: started, deltas and warnings, done or failed. */
export type AiEvent =
  | { type: 'started'; conversation: number; turn: number; tool: AiTool }
  | { type: 'delta'; conversation: number; turn: number; text: string }
  | { type: 'warning'; conversation: number; turn: number; code?: string; text: string }
  | { type: 'done'; conversation: number; turn: number; text: string; session_id: string | null }
  | { type: 'failed'; conversation: number; turn: number; error: AiFailure };

/** A conversation as the backend keeps it (`ai_conversation`). */
export interface ConversationView {
  id: number;
  tool: AiTool;
  exchanges: ({ question: string; answer: string } & (
    | { state: 'running' }
    | { state: 'done' }
    | { state: 'failed'; error: AiFailure }
  ))[];
  resumable: boolean;
  terminal: boolean;
}

/** What the settings window shows about a program (`ai_check`). */
export interface AiToolStatus {
  tool: AiTool;
  enabled: boolean;
  program?: string;
  source?: 'configured' | 'path' | 'npm-package';
  version?: string;
  error?: AiFailure;
}
