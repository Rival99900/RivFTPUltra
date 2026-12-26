import type { Entry, Side } from './types';

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export type SortKey = 'name' | 'size' | 'mtime' | 'mode';

export function sortEntries(entries: Entry[], key: SortKey, ascending: boolean): Entry[] {
  const rank = (entry: Entry) => (isFolder(entry) ? 0 : 1);
  const compare = (a: Entry, b: Entry) => {
    if (key === 'name') return collator.compare(a.name, b.name);
    return (a[key] ?? 0) - (b[key] ?? 0) || collator.compare(a.name, b.name);
  };
  // Folders stay on top whatever the order.
  return [...entries].sort((a, b) => rank(a) - rank(b) || (ascending ? compare(a, b) : compare(b, a)));
}

export const isFolder = (entry: Entry) => entry.kind === 'dir';

export function formatSize(bytes: number, lang: string): string {
  const units = lang === 'fr' ? ['o', 'Ko', 'Mo', 'Go', 'To'] : ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toLocaleString(lang, { maximumFractionDigits: digits })}\u00a0${units[unit]}`;
}

export function formatDate(seconds: number | null, lang: string, now = Date.now()): string {
  if (!seconds) return '';
  const date = new Date(seconds * 1000);
  const recent = Math.abs(now - date.getTime()) < 300 * 86_400_000;
  return date.toLocaleString(
    lang,
    recent
      ? { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }
      : { day: 'numeric', month: 'short', year: 'numeric' },
  );
}

export function formatDuration(seconds: number, lang: string): string {
  if (!Number.isFinite(seconds)) return '';
  if (seconds < 60) return `${Math.max(1, Math.round(seconds))} s`;
  if (seconds < 3600) return `${Math.round(seconds / 60)} min`;
  const hours = Math.floor(seconds / 3600);
  const minutes = String(Math.round((seconds % 3600) / 60)).padStart(2, '0');
  return lang === 'fr' ? `${hours} h ${minutes}` : `${hours} h ${minutes} min`;
}

export function formatMode(mode: number | null): string {
  if (mode === null) return '';
  const letters = 'rwxrwxrwx';
  return [...letters].map((letter, index) => (mode & (0o400 >> index) ? letter : '-')).join('');
}

const windowsPath = (path: string) => /^[a-z]:|^\\\\/i.test(path);

export function joinPath(side: Side, dir: string, name: string): string {
  const slash = side === 'local' && windowsPath(dir) ? '\\' : '/';
  return dir.endsWith(slash) || dir === '' ? dir + name : dir + slash + name;
}

export function parentPath(side: Side, path: string): string | null {
  const slash = side === 'local' && windowsPath(path) ? '\\' : '/';
  const trimmed = path.length > 1 && path.endsWith(slash) ? path.slice(0, -1) : path;
  const at = trimmed.lastIndexOf(slash);
  if (at < 0 || trimmed === '/') return null;
  if (slash === '\\') return at <= 2 ? (path.length > 3 ? trimmed.slice(0, 3) : null) : trimmed.slice(0, at);
  return at === 0 ? '/' : trimmed.slice(0, at);
}

/** Each step of a path, from the root to the folder itself. */
export function crumbs(side: Side, path: string): { name: string; path: string }[] {
  const steps: { name: string; path: string }[] = [];
  let at: string | null = path;
  while (at !== null) {
    const parent = parentPath(side, at);
    const name = at.split(/[\\/]/).filter(Boolean).pop();
    steps.unshift({ name: name ?? '/', path: at });
    at = parent;
  }
  return steps;
}

export const baseName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/** Reads what people paste: `ftp://user@host:2121/folder`, `sftp://host`, or a plain name. */
export function parseAddress(text: string) {
  const match = text
    .trim()
    .match(/^(?:(ftpes|ftps|ftp|sftp|ssh):\/\/)?(?:([^@/]*)@)?(\[[^\]]+\]|[^:/\s]+)(?::(\d+))?(\/.*)?$/i);
  if (!match) return null;
  const [, scheme, login, host, port, path] = match;
  const [user, password] = (login ?? '').split(/:(.*)/s);
  const protocols = { ftp: 'auto', ftps: 'ftps', ftpes: 'ftps', sftp: 'sftp', ssh: 'sftp' } as const;
  const number = Number(port ?? 0);
  return {
    protocol:
      number === 22 && !scheme
        ? 'sftp'
        : protocols[(scheme?.toLowerCase() ?? 'ftp') as keyof typeof protocols],
    user: decode(user ?? ''),
    password: password === undefined ? undefined : decode(password),
    host: host.replace(/^\[|\]$/g, ''),
    port: number,
    path: path && path !== '/' ? decode(path) : '',
  };
}

function decode(text: string): string {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}
