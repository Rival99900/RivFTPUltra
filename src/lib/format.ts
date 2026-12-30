import type { Entry, Side } from './types';

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export type SortKey = 'name' | 'size' | 'mtime' | 'mode';

export function sortEntries(
  entries: Entry[],
  key: SortKey,
  ascending: boolean,
  weights: Record<string, number> = {},
): Entry[] {
  const value = (entry: Entry) =>
    key === 'name' ? 0 : ((key === 'size' && isFolder(entry) ? weights[entry.name] : entry[key]) ?? 0);
  const rank = (entry: Entry) => (isFolder(entry) ? 0 : 1);
  const compare = (a: Entry, b: Entry) => {
    if (key === 'name') return collator.compare(a.name, b.name);
    return value(a) - value(b) || collator.compare(a.name, b.name);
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
    .match(/^(?:(ftpes|ftps|ftp|sftp|scp|ssh):\/\/)?(?:([^@/]*)@)?(\[[^\]]+\]|[^:/\s]+)(?::(\d+))?(\/.*)?$/i);
  if (!match) return null;
  const [, scheme, login, host, port, path] = match;
  const [user, password] = (login ?? '').split(/:(.*)/s);
  const protocols = {
    ftp: 'auto',
    ftps: 'ftps',
    ftpes: 'ftps',
    sftp: 'sftp',
    scp: 'scp',
    ssh: 'sftp',
  } as const;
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

/** `photo.jpg` becomes `photo (2).jpg`, or the next number that is free. */
export function freeName(name: string, taken: ReadonlySet<string>): string {
  const dot = name.lastIndexOf('.');
  const [stem, end] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
  let number = 2;
  while (taken.has(`${stem} (${number})${end}`)) number += 1;
  return `${stem} (${number})${end}`;
}

/** `2026-12-27 16.08.12`: sorts well, and every system accepts it in a name. */
export function stamp(date = new Date()): string {
  const two = (number: number) => String(number).padStart(2, '0');
  const day = [date.getFullYear(), two(date.getMonth() + 1), two(date.getDate())].join('-');
  return `${day} ${[date.getHours(), date.getMinutes(), date.getSeconds()].map(two).join('.')}`;
}

/** Folders that web hosts give as the root of the site. */
const siteRoots = ['public_html', 'www', 'htdocs', 'httpdocs', 'web', 'html'];

export function webLink(site: string, root: string, path: string): string {
  const parts = path.split('/').filter(Boolean);
  const known = parts.findIndex((part) => siteRoots.includes(part));
  const base = root.split('/').filter(Boolean);
  const inside = base.every((part, index) => parts[index] === part) ? base.length : 0;
  const rest = parts
    .slice(Math.max(known + 1, inside))
    .map(encodeURIComponent)
    .join('/');
  const start = /^https?:\/\//i.test(site) ? site : `https://${site}`;
  return `${start.replace(/\/+$/, '')}/${rest}`;
}

export interface BatchRule {
  find: string;
  replace: string;
  before: string;
  after: string;
  letters: 'same' | 'lower' | 'upper';
  /** The first number, or null for no numbering. */
  from: number | null;
}

/** The new name of the item at this place in the list. Extensions are left alone. */
export function batchName(
  name: string,
  folder: boolean,
  index: number,
  count: number,
  rule: BatchRule,
): string {
  const dot = folder ? -1 : name.lastIndexOf('.');
  const [stem, end] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
  let next = rule.find ? stem.replaceAll(rule.find, rule.replace) : stem;
  if (rule.letters === 'lower') next = next.toLowerCase();
  if (rule.letters === 'upper') next = next.toUpperCase();
  let number = '';
  if (rule.from !== null) {
    const width = String(rule.from + count - 1).length;
    number = String(rule.from + index).padStart(width, '0');
  }
  return `${rule.before}${next}${rule.after}${number}${end}`;
}

/** Names that would be empty, impossible, or used twice. */
export function badNames(names: string[], others: Iterable<string>): Set<string> {
  const seen = new Set([...others].map((name) => name.toLowerCase()));
  const bad = new Set<string>();
  for (const name of names) {
    if (!name.trim() || /[/\\]/.test(name) || seen.has(name.toLowerCase())) bad.add(name);
    seen.add(name.toLowerCase());
  }
  return bad;
}

/** A device of the home network, by its address. */
export const isHome = (host: string) => /^(10|127|192\.168|172\.(1[6-9]|2\d|3[01]))\.[\d.]+$/.test(host);

/** The number of a game at the start of a name: `CUSA01234_01.09.json`. */
export const titleId = (name: string) => /^[A-Z]{4}\d{5}(?![A-Za-z0-9])/.exec(name)?.[0] ?? null;

/** Folders that a console needs to start: one mistake there can be expensive. */
export const isVital = (path: string) =>
  /^\/(system|system_ex|system_data|preinst2?|update|dev|hostapp|eap_\w+)(\/|$)/.test(path) ||
  /^\/([^/]+|user\/[^/]+|user\/home\/[^/]+)\/?$/.test(path);

/** What is typed in the field of a port or of a count, kept between two bounds. */
export const wholeNumber = (text: string, most: number) =>
  Math.min(most, Math.max(0, Math.trunc(Number(text) || 0)));

/** Both ways of moving files over SSH. */
export const overSsh = (protocol: string) => /^(sftp|scp)$/i.test(protocol);

/** `*.jpg, photo?` as a test of the whole name. Words without a star are looked for anywhere. */
export function nameTest(pattern: string): (name: string) => boolean {
  const tests = pattern
    .split(/[,;]/)
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => {
      const text = part.replace(/[.+^${}()|[\]\\]/g, '\\$&');
      const whole = /[*?]/.test(part);
      const rule = text.replaceAll('*', '.*').replaceAll('?', '.');
      return new RegExp(whole ? `^${rule}$` : rule, 'is');
    });
  return (name) => tests.some((test) => test.test(name));
}
