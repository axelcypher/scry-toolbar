// Typed access to the backend commands and events.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  ActionOutcome,
  AiEvent,
  AiTool,
  AiToolStatus,
  ConversationView,
  Diagnostic,
  ExecError,
  Health,
  ProviderSummary,
  SearchUpdate,
  Shown,
  StatusLine,
  UiState,
} from './types';

export const api = {
  uiState: (): Promise<UiState> => invoke('ui_state_get'),
  status: (): Promise<StatusLine> => invoke('status_get'),
  search: (query: string): Promise<void> => invoke('search', { query }),
  execute: (itemId: string, actionId: string, confirmation: string | null, query: string): Promise<ActionOutcome> =>
    invoke('execute', { itemId, actionId, confirmation, query }),
  forget: (itemId: string): Promise<void> => invoke('forget', { itemId }),
  hide: (): Promise<void> => invoke('launcher_hide'),
  /** Sets the window height; returns the height the window can have on its monitor (0: unknown). */
  resize: (height: number): Promise<number> => invoke('launcher_resize', { height }),
  openSettings: (section?: string): Promise<void> => invoke('settings_open', { section: section ?? null }),
  /** Asks Claude Code or Codex; returns the conversation, the answer arrives as `ai-event`s. */
  aiAsk: (tool: AiTool | null, question: string): Promise<number> => invoke('ai_ask', { tool, question }),
  /** A follow-up; returns its turn (the number its `ai-event`s carry). */
  aiFollowUp: (conversation: number, question: string): Promise<number> =>
    invoke('ai_follow_up', { conversation, question }),
  /** Cancels the running question of a conversation (or all of them with `null`). */
  aiCancel: (conversation: number | null): Promise<void> => invoke('ai_cancel', { conversation }),
  aiConversation: (conversation: number): Promise<ConversationView | null> =>
    invoke('ai_conversation', { conversation }),
  /** Copies the last answer or the whole conversation (from the backend's copy). */
  aiCopy: (conversation: number, what: 'answer' | 'exchange'): Promise<void> =>
    invoke('ai_copy', { conversation, what }),
  /** Continues the conversation in a new console window; the launcher hides. */
  aiOpenTerminal: (conversation: number): Promise<void> => invoke('ai_open_terminal', { conversation }),
};

/** Returns `true` if `e` is an `ExecError` from the backend. */
export function isExecError(e: unknown): e is ExecError {
  return typeof e === 'object' && e !== null && 'error' in e && 'message' in e;
}

export function onAiEvent(cb: (e: AiEvent) => void): Promise<UnlistenFn> {
  return listen<AiEvent>('ai-event', (e) => cb(e.payload));
}

export function onSearchUpdate(cb: (u: SearchUpdate) => void): Promise<UnlistenFn> {
  return listen<SearchUpdate>('search-update', (e) => cb(e.payload));
}

export function onShown(cb: (s: Shown) => void): Promise<UnlistenFn> {
  return listen<Shown>('launcher-shown', (e) => cb(e.payload));
}

export function onHidden(cb: () => void): Promise<UnlistenFn> {
  return listen('launcher-hidden', () => cb());
}

export function onStatusChanged(cb: (s: StatusLine) => void): Promise<UnlistenFn> {
  return listen<StatusLine>('status-changed', (e) => cb(e.payload));
}

export function onConfigChanged(cb: (s: UiState) => void): Promise<UnlistenFn> {
  return listen<UiState>('config-changed', (e) => cb(e.payload));
}

// Settings window.

export interface SettingsSnapshot {
  config: Record<string, unknown>;
  schema: JsonSchema;
  diagnostics: Diagnostic[];
  /** Revision of the file the snapshot shows; saving is refused if the file changed since. */
  revision: string;
  config_file: string;
  data_dir: string;
  log_dir: string;
  autostart: { state: 'off' | 'on' | 'disabled-by-user'; error: string | null };
}

export type PathSegment = string | number;

export interface EditOp {
  path: PathSegment[];
  value?: unknown;
}

export type SaveResult =
  | { result: 'saved'; diagnostics: Diagnostic[] }
  | { result: 'invalid'; diagnostics: Diagnostic[] }
  | { result: 'conflict' }
  /** The changes would leave the file as it is. */
  | { result: 'unchanged' }
  | {
      result: 'failed';
      code: 'parse' | 'path' | 'io' | 'invalid' | 'conflict' | 'unchanged' | 'skipped-entries';
      message: string;
    };

export interface CredentialInfo {
  target: string;
  user_name: string | null;
  comment: string | null;
}

/** An entry of Scry's app list for Castellan with its state; never a value. */
export interface CredentialRow {
  /** Name of the entry in the Windows Credential Manager. */
  target: string;
  /** Source in Vault: `<mount>/<path>#<field>`. */
  source: string;
  purpose: string;
  present: boolean;
}

export interface CertificateInfo {
  fingerprint_sha256: string;
  chain_length: number;
  untrusted_reason: string | null;
}

export interface VaultHealth {
  initialized: boolean;
  sealed: boolean;
  standby: boolean;
  version: string | null;
}

export interface TwitchState {
  login: string | null;
  streamlink: string | null;
  cavea: string | null;
  chatterino: string | null;
}

export interface TwitchCode {
  user_code: string;
  verification_uri: string;
  expires_in: number;
}

/** What a connection check of an integration found (`integration_check`). */
export interface ConnectionReport {
  /** Checks the system reported. */
  checks: number;
  worst: Health;
  /** The checks that are not ok, worst first (at most five). */
  problems: { title: string; health: Health; detail?: string }[];
}

export interface AuditEntry {
  at: number;
  provider: string;
  item_id: string;
  item_title: string;
  action_id: string;
  action_title: string;
  risk: 'safe' | 'change' | 'dangerous';
  outcome: 'started' | 'ok' | 'failed' | 'refused';
  message: string | null;
}

/** A JSON schema node as generated by schemars (draft 2020-12). */
export interface JsonSchema {
  type?: string | string[];
  description?: string;
  title?: string;
  default?: unknown;
  enum?: unknown[];
  const?: unknown;
  oneOf?: JsonSchema[];
  anyOf?: JsonSchema[];
  allOf?: JsonSchema[];
  $ref?: string;
  properties?: Record<string, JsonSchema>;
  required?: string[];
  items?: JsonSchema;
  minimum?: number;
  maximum?: number;
  format?: string;
  pattern?: string;
  examples?: unknown[];
  $defs?: Record<string, JsonSchema>;
  additionalProperties?: boolean | JsonSchema;
  /** Scry's mark for texts where empty switches something off instead of meaning "default". */
  'x-empty-disables'?: boolean;
  /** Scry's mark for paths: chosen in a dialog (`folder`, `program`) or typed (`relative`). */
  'x-path'?: 'folder' | 'program' | 'relative';
  /** Scry's mark for durations: the range the loader accepts (`["100ms", "30s"]`). */
  'x-range'?: [string, string];
  /**
   * Scry's mark for credential fields: the standard source in Vault (`apps/server/{name}/api-scry#TOKEN`,
   * `{name}` for the instance name); empty reads the Credential Manager entry named after it.
   */
  'x-standard'?: string;
}

/** What the local sources found (the "local sources" page). */
export interface LocalStatus {
  everything: { running: boolean; program: string | null };
  obsidian: { indexing: boolean; vaults: { name: string; path: string; notes: number }[]; unreachable: string[] };
  apps: { reading: boolean; count: number };
}

export const settingsApi = {
  load: (): Promise<SettingsSnapshot> => invoke('settings_load'),
  save: (ops: EditOp[], revision: string | null): Promise<SaveResult> => invoke('settings_save', { ops, revision }),
  /** Tells the backend whether closing the window would lose changes. */
  setDirty: (dirty: boolean): Promise<void> => invoke('settings_dirty', { dirty }),
  /** Closes the window without asking again; with `quit`, Scry ends (the user chose "Quit"). */
  close: (quit = false): Promise<void> => invoke('settings_close', { quit }),
  /** Scry's own credentials (prefix `scry/`). */
  listSecrets: (): Promise<CredentialInfo[]> => invoke('secrets_list'),
  setSecret: (target: string, value: string): Promise<void> => invoke('secrets_set', { target, value }),
  deleteSecret: (target: string): Promise<boolean> => invoke('secrets_delete', { target }),
  /** The entries Scry needs under the shared rule (its app list for Castellan), with their state. */
  listCredentials: (): Promise<CredentialRow[]> => invoke('credentials_list'),
  /** Stores a value typed by hand under an entry of that list (anything else is refused). */
  setCredential: (target: string, value: string): Promise<void> => invoke('credentials_set', { target, value }),
  vaultHealth: (): Promise<VaultHealth> => invoke('vault_health'),
  /** Asks the saved integration `name` of type `kind` once. */
  checkIntegration: (kind: string, name: string): Promise<ConnectionReport> => invoke('integration_check', { kind, name }),
  inspectCertificate: (url: string): Promise<CertificateInfo> => invoke('certificate_inspect', { url }),
  /** The saved Twitch entry `name`: who is signed in, and Streamlink as found. */
  twitchState: (name: string): Promise<TwitchState> => invoke('twitch_state', { name }),
  /** Asks Twitch for a code and opens its confirmation page in the browser. */
  twitchSignIn: (name: string): Promise<TwitchCode> => invoke('twitch_sign_in', { name }),
  /** Waits until the code is confirmed (the account name), declined, expired or cancelled. */
  twitchSignInWait: (name: string): Promise<string> => invoke('twitch_sign_in_wait', { name }),
  twitchSignInCancel: (name: string): Promise<void> => invoke('twitch_sign_in_cancel', { name }),
  twitchSignOut: (name: string): Promise<boolean> => invoke('twitch_sign_out', { name }),
  audit: (limit?: number): Promise<AuditEntry[]> => invoke('audit_entries', { limit: limit ?? null }),
  clearHistory: (): Promise<ActionOutcome> => invoke('history_clear'),
  reload: (): Promise<ActionOutcome> => invoke('config_reload'),
  open: (which: 'config' | 'config-folder' | 'logs' | 'data'): Promise<void> => invoke('open_location', { which }),
  providers: (): Promise<ProviderSummary[]> => invoke('providers'),
  uiState: (): Promise<UiState> => invoke('ui_state_get'),
  localStatus: (): Promise<LocalStatus> => invoke('local_status'),
  /** Windows' own dialog to choose a folder or a program; `null` when cancelled. */
  pickPath: (kind: 'folder' | 'program', title: string): Promise<string | null> =>
    invoke('settings_pick_path', { kind, title }),
  /** Finds Claude Code and Codex with the saved settings and asks them for their version. */
  aiCheck: (): Promise<AiToolStatus[]> => invoke('ai_check'),
};

/** A problem of the updater: a stable code, the English text and the values in it. */
export interface UpdateProblem {
  code: string;
  message: string;
  args?: Record<string, string>;
}

/** A release newer than the running version (`scry_update::ReleaseInfo`). */
export interface ReleaseInfo {
  version: string;
  tag: string;
  name: string;
  /** Markdown, cut to 8 KiB. */
  notes: string;
  page: string;
  published_at: string | null;
  prerelease: boolean;
  installer: string;
  installer_size: number;
}

export type UpdateActivity = 'idle' | 'checking' | 'downloading' | 'installing';

/** The updater's status (`scry_update::UpdateStatus`). */
export interface UpdateStatus {
  current: string;
  enabled: boolean;
  channel: 'stable' | 'prerelease';
  interval_hours: number;
  activity: UpdateActivity;
  available: ReleaseInfo | null;
  /** Unix time of the last successful check. */
  last_check: number | null;
  next_check: number | null;
  last_error: UpdateProblem | null;
  install_error: UpdateProblem | null;
  /** The version installed with exit code 3010: Windows must be restarted to finish. */
  restart_required: string | null;
  downloaded: number;
  total: number | null;
  /** Installed with the MSI: only then Scry installs an update itself. */
  installable: boolean;
  elevated: boolean;
  /** Whether the last request carried a token (null: not known yet). */
  token: boolean | null;
  token_target: string;
  checks: number;
  installs: number;
  releases_page: string;
  repository: string;
}

export const updateApi = {
  status: (): Promise<UpdateStatus> => invoke('update_status'),
  check: (): Promise<void> => invoke('update_check'),
  install: (version: string): Promise<void> => invoke('update_install', { version }),
  openPage: (url: string): Promise<void> => invoke('update_open_page', { url }),
};

export function onSection(cb: (section: string) => void): Promise<UnlistenFn> {
  return listen<string>('settings-section', (e) => cb(e.payload));
}

/** What the backend asks the settings window before it closes. */
export interface CloseRequest {
  /** The user chose "Quit": after the answer Scry ends, not only the window. */
  quit: boolean;
}

/** The user tried to close the settings window (or to quit Scry) with unsaved changes. */
export function onCloseRequested(cb: (request: CloseRequest) => void): Promise<UnlistenFn> {
  return listen<CloseRequest | null>('settings-close-requested', (e) => cb({ quit: e.payload?.quit === true }));
}
