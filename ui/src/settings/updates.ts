// What the page "Updates" shows: the problems of the updater in the active language, the lines of
// the status card and the quick choice of what is offered.

import { language } from '../lib/i18n';
import type { UpdateProblem, UpdateStatus } from '../lib/ipc';
import type { UiState } from '../lib/types';
import { tx } from './texts';

/** German texts of the updater's problem codes; `{name}` are the problem's values. */
export const problemTexts: Record<string, string> = {
  network: 'GitHub ist nicht erreichbar ({message}).',
  'bad-answer': 'GitHub hat eine unerwartete Antwort geschickt ({message}).',
  'bad-status': 'GitHub hat mit Status {status} geantwortet.',
  'rate-limited': 'GitHub hat die Anfrage abgelehnt (Status {status}); vermutlich ist das Limit an Anfragen pro Stunde erreicht.',
  'repo-private': 'Das Repository ist privat: Token in der Anmeldeinformationsverwaltung unter {target} hinterlegen.',
  'token-no-access': 'Token hat keinen Zugriff auf {repository}.',
  'token-invalid': 'Token ungültig oder abgelaufen; in der Anmeldeinformationsverwaltung unter {target} ersetzen.',
  'token-unreadable': 'Das Token unter {target} kann nicht gelesen werden ({detail}).',
  'no-update': 'Es gibt kein Update.',
  'not-offered': 'Version {version} wird nicht angeboten (verfügbar: {available}).',
  'not-installable': 'Diese Kopie wurde nicht mit dem Installationsprogramm installiert; Version {version} gibt es auf {page}.',
  elevated: 'Scry läuft mit Administratorrechten und installiert Updates nicht selbst.',
  busy: 'Gerade wird ein Update installiert.',
  'not-running': 'Der Updater läuft nicht.',
  'checksum-missing': 'Die Prüfsummen des Releases nennen {file} nicht; nichts wurde installiert.',
  'download-failed': '{file} konnte nicht geladen werden (Status {status}).',
  'redirect-refused': 'GitHub hat den Download von {file} an {host} geschickt; das wird nicht angenommen.',
  'too-large': 'Die Antwort ist größer als {max} KiB.',
  'size-mismatch': 'Das Installationsprogramm hat {size} statt {expected} Bytes; es wurde nicht installiert.',
  'checksum-mismatch': 'Das Installationsprogramm passt nicht zu seiner Prüfsumme; es wurde nicht installiert.',
  changed: '{path} wurde nach der Prüfung geändert; es wurde nicht installiert.',
  cancelled: 'Die Installation wurde abgebrochen.',
  'installer-failed': 'Das Installationsprogramm ist mit Code {code} gescheitert; Protokoll: {log}',
  'installer-not-run': 'Das Installationsprogramm wurde nicht gestartet ({detail}).',
  'bad-file-name': '„{name}“ ist kein Dateiname; es wurde nichts installiert.',
  io: 'Fehler beim Zugriff auf {path} ({detail}).',
  unsupported: 'Updates werden nur unter Windows installiert.',
};

function fill(template: string, args: Record<string, string>): string | null {
  let missing = false;
  const text = template.replace(/\{(\w+)\}/g, (_, name: string) => {
    const v = args[name];
    if (v === undefined) missing = true;
    return v ?? '';
  });
  return missing ? null : text;
}

/** The problem in the active language (English, or a value missing: the backend's own text). */
export function problemText(p: UpdateProblem): string {
  if (language() !== 'de') return p.message;
  const template = problemTexts[p.code];
  if (template === undefined) return p.message;
  return fill(template, { message: p.message, ...(p.args ?? {}) }) ?? p.message;
}

/** The text of an error thrown by an update command (a problem, or anything else). */
export function thrownText(e: unknown): string {
  if (typeof e === 'object' && e !== null && 'code' in e && 'message' in e) {
    const { code, message, args } = e as { code: unknown; message: unknown; args?: unknown };
    if (typeof code === 'string' && typeof message === 'string') {
      return problemText({ code, message, args: (args ?? undefined) as Record<string, string> | undefined });
    }
  }
  return String(e);
}

/** Bytes in MiB with one decimal. */
export function mib(bytes: number): string {
  const value = (bytes / (1024 * 1024)).toFixed(1);
  return language() === 'de' ? value.replace('.', ',') : value;
}

/** A Unix time as local date and time. */
export function formatTime(unix: number): string {
  return new Date(unix * 1000).toLocaleString(language() === 'de' ? 'de-DE' : 'en-GB', {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
}

/**
 * The installed version as people see it: `0.2.0 (build 27)` when the running Scry has a build
 * number, else the updater's SemVer version alone. The updater itself never sees the build number.
 */
export function installedVersion(current: string, ui: Pick<UiState, 'version' | 'version_label'> | null | undefined): string {
  return ui?.version === current && ui.version_label ? ui.version_label : current;
}

/** The line of the found version: offered, up to date or not checked yet. */
export function availableLine(s: UpdateStatus): string {
  if (s.available) {
    return tx(s.available.prerelease ? 'updates.available.pre' : 'updates.available', { version: s.available.version });
  }
  return s.last_check === null ? tx('updates.never') : tx('updates.current', { time: formatTime(s.last_check) });
}

/** What the updater is doing, with the progress of a download; null while idle. */
export function activityLine(s: UpdateStatus): string | null {
  switch (s.activity) {
    case 'checking':
      return tx('updates.checking');
    case 'downloading':
      return s.total
        ? tx('updates.downloading', { done: mib(s.downloaded), total: mib(s.total) })
        : tx('updates.downloading.unknown', { done: mib(s.downloaded) });
    case 'installing':
      return tx('updates.installing');
    default:
      return null;
  }
}

/** The share of the download done (0–1), or null without a known size. */
export function progress(s: UpdateStatus): number | null {
  if (s.activity !== 'downloading' || !s.total) return null;
  return Math.min(1, s.downloaded / s.total);
}

/** The command that stores a token where Scry looks for it; cmdkey asks for the token itself, so it
 * stays out of the shell history. */
export function cmdkeyCommand(target: string): string {
  return `cmdkey /generic:${target} /user:token /pass`;
}

/** The quick choice: off, releases or prereleases. */
export type Offer = 'off' | 'releases' | 'prereleases';

/** The quick choice the section `[update]` amounts to. */
export function offerOf(update: Record<string, unknown>): Offer {
  if (update.enabled === false) return 'off';
  return update.channel === 'prerelease' ? 'prereleases' : 'releases';
}

/** `[update]` with the quick choice `offer`; the interval and other values stay. */
export function withOffer(update: Record<string, unknown>, offer: Offer): Record<string, unknown> {
  if (offer === 'off') return { ...update, enabled: false };
  return { ...update, enabled: true, channel: offer === 'prereleases' ? 'prerelease' : 'stable' };
}
