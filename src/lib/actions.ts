import { explain, translate } from '../i18n';
import type { Key } from '../i18n/en';
import { asEngineError, call, listenToEngine } from './engine';
import { formatSize, isFolder, joinPath, parentPath } from './format';
import {
  closeDialog,
  findTab,
  get,
  newPane,
  openDialog,
  patchPane,
  set,
  type PaneState,
  type Settings,
  type Target,
  type Toast,
} from './store';
import type { EngineError, Entry, Job, LogLine, Place, Profile, Session, Side } from './types';

export const say = (key: Key, values?: Record<string, string | number>) =>
  translate(get().settings.lang, key, values);

// ------------------------------------------------------------------ messages

let nextToast = 1;

export function toast(tone: Toast['tone'], title: string, help?: string, raw?: string): void {
  const id = nextToast++;
  set((state) => ({ toasts: [...state.toasts.slice(-3), { id, tone, title, help, raw }] }));
  setTimeout(() => dismiss(id), tone === 'good' ? 4000 : 12_000);
}

export const dismiss = (id: number) =>
  set((state) => ({ toasts: state.toasts.filter((item) => item.id !== id) }));

export function complain(problem: unknown): void {
  const error = asEngineError(problem);
  if (error.code === 'cancelled') return;
  const { title, help } = explain(get().settings.lang, error.code);
  toast('bad', title, help, error.message);
}

async function attempt(work: () => Promise<void>): Promise<void> {
  try {
    await work();
  } catch (error) {
    complain(error);
  }
}

// ------------------------------------------------------------------ start

interface Start {
  settings: Partial<Settings>;
  profiles: Profile[];
  places: Place[];
  home: string;
  version: string;
  filezilla: string | null;
  sshKeys: string[];
  transfers: Job[];
  sessions: Session[];
}

export async function start(): Promise<void> {
  await listenToEngine((name, data) => {
    if (name === 'log') remember(data as LogLine);
    if (name === 'transfers') receiveJobs(data as Job[]);
    if (name === 'task') taskListeners.get((data as { task: string }).task)?.(data as Progress);
  });
  const info = await call<Start>('app.start');
  set((state) => ({
    ready: true,
    settings: { ...state.settings, ...info.settings },
    profiles: info.profiles,
    places: info.places,
    home: info.home,
    version: info.version,
    filezilla: info.filezilla,
    sshKeys: info.sshKeys,
    jobs: Object.fromEntries(info.transfers.map((job) => [job.id, job])),
  }));
  // The window was reloaded while servers were connected.
  info.sessions.forEach(addTab);
}

export function saveSettings(patch: Partial<Settings>): void {
  set((state) => ({ settings: { ...state.settings, ...patch } }));
  void attempt(async () => void (await call('settings.save', { settings: get().settings })));
}

// The log can be very talkative: it is added in batches.
let pending: LogLine[] = [];

function remember(line: LogLine): void {
  if (pending.push(line) > 1) return;
  setTimeout(() => {
    const lines = pending;
    pending = [];
    set((state) => ({ log: [...state.log, ...lines].slice(-1500) }));
  }, 120);
}

// ------------------------------------------------------------------ servers

export async function saveProfile(profile: Profile, password?: string): Promise<Profile> {
  const answer = await call<{ profile: Profile; warning: EngineError | null }>('profile.save', {
    profile,
    password: password || null,
  });
  if (answer.warning) complain(answer.warning);
  set((state) => ({
    profiles: [...state.profiles.filter((item) => item.id !== answer.profile.id), answer.profile],
  }));
  return answer.profile;
}

export function removeProfile(profile: Profile): void {
  openDialog({
    kind: 'confirm',
    title: say('removeServer', { name: profile.name || profile.host }),
    help: say('removeServerHelp'),
    confirm: say('remove'),
    danger: true,
    done: () =>
      void attempt(async () => {
        await call('profile.delete', { id: profile.id });
        set((state) => ({ profiles: state.profiles.filter((item) => item.id !== profile.id) }));
      }),
  });
}

export const importFilezilla = () =>
  attempt(async () => {
    const { added, withoutPassword, profiles } = await call<{
      added: number;
      withoutPassword: number;
      profiles: Profile[];
    }>('profile.importFilezilla', { path: get().filezilla });
    set({ profiles, filezilla: null });
    const title = added === 0 ? say('importedNone') : say('imported', { count: added });
    toast('good', title, withoutPassword ? say('importedLocked', { count: withoutPassword }) : undefined);
  });

export const label = (profile: Profile) => profile.name || profile.host;

/** Connects, and asks the questions that come up on the way. True once connected. */
export async function connect(profile: Profile, password?: string, allowPlain = false): Promise<boolean> {
  const session = crypto.randomUUID();
  const again = (next?: string, plain = allowPlain) => void connect(profile, next ?? password, plain);
  try {
    const opened = await call<Session>('session.open', {
      session,
      profile,
      password: password ?? null,
      allowPlain,
    });
    addTab(opened);
    set((state) => ({
      profiles: state.profiles.map((item) =>
        item.id === profile.id ? { ...item, lastUsed: Date.now() / 1000 } : item,
      ),
    }));
    return true;
  } catch (problem) {
    const error = asEngineError(problem);
    const identity = ['cert_unknown', 'cert_changed', 'host_unknown', 'host_changed'];
    if (identity.includes(error.code)) {
      openDialog({ kind: 'identity', error, profile, done: () => again() });
    } else if (error.code === 'plain_only') {
      openDialog({
        kind: 'confirm',
        title: say('plainTitle'),
        help: say('plainHelp', { host: profile.host }),
        confirm: say('plainContinue'),
        done: () => again(undefined, true),
      });
    } else if (['need_password', 'login', 'key_locked'].includes(error.code)) {
      openDialog({
        kind: 'ask',
        title: say('passwordTitle', { name: label(profile) }),
        help: error.code === 'login' ? say('passwordAgain') : undefined,
        label: say(error.code === 'key_locked' ? 'passphrase' : 'password'),
        value: '',
        secret: true,
        confirm: say('connect'),
        done: (next) => again(next),
      });
    } else {
      complain(error);
    }
    return false;
  }
}

function addTab(session: Session): void {
  const { settings, home, profiles } = get();
  const profile = profiles.find((item) => item.id === session.profile.id) ?? session.profile;
  const tab = {
    id: session.id,
    session,
    local: newPane(profile.localDir || home, settings.hiddenLocal),
    remote: newPane(profile.remoteDir || session.home, settings.hiddenRemote),
  };
  set((state) => ({ tabs: [...state.tabs, tab], active: session.id, side: 'remote' }));
  void load(session.id, 'local');
  void load(session.id, 'remote').then(() => {
    // A first folder that no longer exists must not lock the door.
    if (findTab(session.id)?.remote.error && profile.remoteDir) void go(session.id, 'remote', session.home);
  });
}

export function closeTab(id: string): void {
  set((state) => {
    const tabs = state.tabs.filter((tab) => tab.id !== id);
    const next = tabs.at(-1)?.id ?? 'home';
    return { tabs, active: state.active === id ? next : state.active };
  });
  void attempt(async () => void (await call('session.close', { session: id })));
}

// ------------------------------------------------------------------ folders

export async function load(tab: string, side: Side, path = findTab(tab)?.[side].path): Promise<void> {
  if (path === undefined) return;
  patchPane(tab, side, { loading: true });
  try {
    const { entries } = await call<{ entries: Entry[] }>(
      side === 'local' ? 'local.list' : 'remote.list',
      side === 'local' ? { path } : { session: tab, path },
    );
    const before = findTab(tab)?.[side];
    // Another folder was opened in the meantime.
    if (!before || before.path !== path) return;
    const names = new Set(entries.map((entry) => entry.name));
    const extra = before.extra.filter((entry) => !names.has(entry.name));
    const known = new Set([...names, ...extra.map((entry) => entry.name)]);
    patchPane(tab, side, {
      entries,
      extra,
      loading: false,
      error: null,
      selected: new Set([...before.selected].filter((name) => known.has(name))),
    });
  } catch (problem) {
    if (findTab(tab)?.[side].path === path)
      patchPane(tab, side, { loading: false, error: asEngineError(problem), entries: [], extra: [] });
  }
}

export async function go(tab: string, side: Side, path: string): Promise<void> {
  const from = findTab(tab)?.[side].path;
  // Going up puts the keyboard on the folder we come from.
  const focus =
    from && parentPath(side, from) === path ? (from.split(/[\\/]/).filter(Boolean).pop() ?? null) : null;
  patchPane(tab, side, {
    path,
    filter: '',
    extra: [],
    entries: [],
    error: null,
    focus,
    selected: focus ? new Set([focus]) : new Set(),
  });
  await load(tab, side, path);
}

export function goUp(tab: string, side: Side): void {
  const pane = findTab(tab)?.[side];
  const parent = pane && parentPath(side, pane.path);
  if (parent) void go(tab, side, parent);
}

export const refresh = (tab: string) => {
  void load(tab, 'local');
  void load(tab, 'remote');
};

/** Every item of the pane, whatever is filtered out on screen. */
export const allEntries = (pane: PaneState) => [...pane.entries, ...pane.extra];

export function targets(tab: string, side: Side): Target[] {
  const pane = findTab(tab)?.[side];
  if (!pane) return [];
  return allEntries(pane)
    .filter((entry) => pane.selected.has(entry.name))
    .map((entry) => ({ side, tab, entry, path: joinPath(side, pane.path, entry.name) }));
}

export async function openEntry(target: Target): Promise<void> {
  const { entry, side, tab, path } = target;
  if (isFolder(entry)) return go(tab, side, path);
  if (entry.kind === 'link') {
    // A link may lead to a folder or to a file: the server knows.
    await attempt(async () => {
      try {
        if (side === 'remote') await call('remote.list', { session: tab, path });
        else await call('local.list', { path });
      } catch (error) {
        if (asEngineError(error).code === 'connection_lost') throw error;
        openDialog({ kind: 'editor', target });
        return;
      }
      await go(tab, side, path);
    });
    return;
  }
  openDialog({ kind: 'editor', target });
}

// ------------------------------------------------------------------ changes

export function create(tab: string, side: Side, what: 'folder' | 'file'): void {
  const pane = findTab(tab)?.[side];
  if (!pane) return;
  openDialog({
    kind: 'ask',
    title: say(what === 'folder' ? 'newFolder' : 'newFile'),
    label: say('name'),
    value: '',
    confirm: say('create'),
    done: (name) =>
      void attempt(async () => {
        const path = joinPath(side, pane.path, name);
        if (side === 'local') await call('local.mkdir', { path });
        else await call(what === 'folder' ? 'remote.mkdir' : 'remote.create', { session: tab, path });
        await load(tab, side);
        patchPane(tab, side, { selected: new Set([name]), focus: name });
      }),
  });
}

export function rename(target: Target): void {
  const { entry, side, path } = target;
  const dot = entry.name.lastIndexOf('.');
  openDialog({
    kind: 'ask',
    title: say('renameTitle', { name: entry.name }),
    label: say('name'),
    value: entry.name,
    // The extension stays out of the selection.
    select: dot > 0 && !isFolder(entry) ? dot : entry.name.length,
    confirm: say('rename'),
    done: (name) => {
      if (name === entry.name) return;
      void move([target], side, parentPath(side, path) ?? '/', name);
    },
  });
}

/** Moves items inside the same side, or renames one of them. */
export const move = (items: Target[], side: Side, folder: string, name?: string) =>
  attempt(async () => {
    const tab = items[0].tab;
    try {
      for (const item of items) {
        const to = joinPath(side, folder, name ?? item.entry.name);
        if (side === 'local') await call('local.rename', { from: item.path, to });
        else await call('remote.rename', { session: tab, from: item.path, to });
      }
      if (name) patchPane(tab, side, { selected: new Set([name]), focus: name });
      else toast('good', say('moved'));
    } finally {
      await load(tab, side);
    }
  });

export function remove(items: Target[]): void {
  if (items.length === 0) return;
  const { side, tab, entry } = items[0];
  const many = items.length > 1;
  const values = { name: entry.name, count: items.length };
  if (side === 'local') {
    openDialog({
      kind: 'confirm',
      title: say(many ? 'deleteLocalMany' : 'deleteLocal', values),
      help: say('deleteLocalHelp'),
      confirm: say('delete'),
      danger: true,
      done: () =>
        void attempt(async () => {
          await call('local.delete', { paths: items.map((item) => item.path) });
          await load(tab, side);
        }),
    });
    return;
  }
  openDialog({
    kind: 'confirm',
    title: say(many ? 'deleteRemoteMany' : 'deleteRemote', values),
    help: say('deleteRemoteHelp'),
    confirm: say('delete'),
    danger: true,
    done: () =>
      void attempt(async () => {
        const path = findTab(tab)?.remote.path ?? '/';
        const list = items.map((item) => ({ path: item.path, kind: item.entry.kind }));
        try {
          const { failed } = await runTask<{ failed: { error: EngineError }[] }>('task.delete', {
            session: tab,
            path,
            targets: list,
          });
          if (failed.length === 0) toast('good', say('deleted'));
          else {
            const { help } = explain(get().settings.lang, failed[0].error.code);
            toast('bad', say('deletedPartly', { count: failed.length }), help, failed[0].error.message);
          }
        } finally {
          await load(tab, 'remote');
        }
      }),
  });
}

export async function copyPath(path: string): Promise<void> {
  await navigator.clipboard.writeText(path);
  toast('good', say('copied'), undefined, path);
}

// ------------------------------------------------------------------ long jobs

export interface Progress {
  task: string;
  at?: string | number;
  of?: number;
  folders?: number;
  files?: number;
  size?: number;
  done?: number;
  hits?: { dir: string; entry: Entry }[];
}

const taskListeners = new Map<string, (progress: Progress) => void>();

export async function runTask<T>(
  name: string,
  args: Record<string, unknown>,
  onProgress?: (progress: Progress) => void,
  onStart?: (cancel: () => void) => void,
): Promise<T> {
  const task = crypto.randomUUID();
  if (onProgress) taskListeners.set(task, onProgress);
  onStart?.(() => void call('task.cancel', { task }));
  try {
    return await call<T>(name, { ...args, task });
  } finally {
    taskListeners.delete(task);
  }
}

// ------------------------------------------------------------------ transfers

export interface Item {
  path: string;
  kind: Entry['kind'];
  size?: number;
  mtime?: number | null;
  into?: string;
}

export const transfer = (tab: string, way: Job['way'], items: Item[], into: string, choice = 'ask') =>
  attempt(async () => {
    if (items.length === 0) return;
    set((state) => ({ preparing: state.preparing + 1, dock: 'transfers' }));
    try {
      const count = await call<number>('transfer.start', { session: tab, way, items, into, choice });
      if (count === 0) {
        toast('good', say('nothingToSend'));
        refresh(tab);
      }
    } finally {
      set((state) => ({ preparing: state.preparing - 1 }));
    }
  });

/** Sends or gets the selection of one side into the folder open on the other side. */
export function transferSelection(tab: string, from: Side, into?: string): void {
  const state = findTab(tab);
  if (!state) return;
  const items = targets(tab, from).map(({ path, entry }) => ({
    path,
    kind: entry.kind,
    size: entry.size,
    mtime: entry.mtime,
  }));
  const way = from === 'local' ? 'upload' : 'download';
  void transfer(tab, way, items, into ?? (way === 'upload' ? state.remote.path : state.local.path));
}

export const answerConflicts = (ids: number[], choice: string) =>
  attempt(async () => void (await call('transfer.answer', { ids, choice })));

export const controlJobs = (action: 'pause' | 'resume' | 'cancel', ids: number[]) =>
  attempt(async () => void (await call(`transfer.${action}`, { ids })));

export const clearJobs = () =>
  attempt(async () => {
    const jobs = await call<Job[]>('transfer.clear');
    set({ jobs: Object.fromEntries(jobs.map((job) => [job.id, job])) });
  });

const over = (job: Job) => !['waiting', 'running', 'conflict'].includes(job.state);

function receiveJobs(changed: Job[]): void {
  const before = get().jobs;
  const jobs = { ...before };
  const touched = new Map<string, Set<Side>>();
  for (const job of changed) {
    if (job.state === 'done' && before[job.id]?.state !== 'done') {
      const sides = touched.get(job.session) ?? new Set();
      touched.set(job.session, sides.add(job.way === 'upload' ? 'remote' : 'local'));
    }
    jobs[job.id] = job;
  }
  set({ jobs });

  for (const [session, sides] of touched) for (const side of sides) refreshSoon(session, side);

  const wasBusy = Object.values(before).some((job) => !over(job));
  const list = Object.values(jobs);
  if ((wasBusy || touched.size > 0) && list.every(over)) {
    const done = changed.filter((job) => job.state === 'done');
    if (done.length > 0) {
      const count = list.filter((job) => job.state === 'done').length;
      toast(
        'good',
        count === 1 ? say('allDoneOne', { name: done[0].name }) : say('allDone', { count }),
        count === 1 ? formatSize(done[0].size, get().settings.lang) : undefined,
      );
    }
  }
}

const refreshing = new Map<string, ReturnType<typeof setTimeout>>();

/** A hundred small files must not refresh the folder a hundred times. */
function refreshSoon(tab: string, side: Side): void {
  const key = tab + side;
  if (refreshing.has(key)) return;
  refreshing.set(
    key,
    setTimeout(() => {
      refreshing.delete(key);
      if (findTab(tab)) void load(tab, side);
    }, 700),
  );
}

export { closeDialog };
