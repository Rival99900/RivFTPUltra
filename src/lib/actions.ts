import { explain, translate } from '../i18n';
import type { Key } from '../i18n/en';
import { asEngineError, call, listenToEngine } from './engine';
import {
  baseName,
  isHome,
  formatSize,
  freeName,
  isFolder,
  isVital,
  joinPath,
  nameTest,
  overSsh,
  parentPath,
  stamp,
  titleId,
  webLink,
} from './format';
import { alarmSaw } from './alarm';
import { record, rightsBefore, undo } from './history';
import { notesFollow } from './notes';
import { callForAttention } from './taskbar';
import {
  bankOf,
  closeDialog,
  findTab,
  get,
  newPane,
  openDialog,
  patchPane,
  patchTab,
  set,
  useStore,
  type PaneState,
  type Settings,
  type Target,
  type Toast,
} from './store';
import type {
  Deed,
  EngineError,
  Entry,
  Job,
  LogLine,
  Place,
  Profile,
  SavedTask,
  Session,
  Side,
  Space,
  Unfinished,
  Weight,
} from './types';

export const say = (key: Key, values?: Record<string, string | number>) =>
  translate(get().settings.lang, key, values);

// ------------------------------------------------------------------ messages

let nextToast = 1;

export function toast(
  tone: Toast['tone'],
  title: string,
  help?: string,
  raw?: string,
  action?: Toast['action'],
): void {
  const id = nextToast++;
  set((state) => ({ toasts: [...state.toasts.slice(-3), { id, tone, title, help, raw, action }] }));
  setTimeout(() => dismiss(id), tone === 'good' && !action ? 4000 : 12_000);
}

export const dismiss = (id: number) =>
  set((state) => ({ toasts: state.toasts.filter((item) => item.id !== id) }));

export function complain(problem: unknown): void {
  const error = asEngineError(problem);
  if (error.code === 'cancelled') return;
  const { lang } = get().settings;
  const { title, help } = explain(lang, error.code);
  const { need, free } = error.detail ?? {};
  const room =
    typeof need === 'number' && typeof free === 'number'
      ? say('roomNeeded', { need: formatSize(need, lang), free: formatSize(free, lang) })
      : '';
  toast('bad', title, [room, help].filter(Boolean).join(' '), error.message);
}

export async function attempt(work: () => Promise<void>): Promise<void> {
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
  sshConfig: string | null;
  mobile: boolean;
  platform: string;
  transfers: Job[];
  sessions: Session[];
  titles: Record<string, string>;
}

export async function start(): Promise<void> {
  await listenToEngine((name, data) => {
    if (name === 'log') remember(data as LogLine);
    if (name === 'transfers') receiveJobs(data as Job[]);
    if (name === 'update')
      set((state) => ({ update: state.update && { ...state.update, percent: data as number } }));
    if (name === 'share') shareListeners.get((data as ShareNews).id)?.(data as ShareNews);
    if (name === 'trouble') complain(data);
    if (name === 'sentBack') sentBack(data as SentBack);
    if (name === 'task') taskListeners.get((data as { task: string }).task)?.(data as Progress);
  });
  const memo = <T>(name: string, empty: T) =>
    call<T | null>('memo.load', { name }).then(
      (value) => value ?? empty,
      () => empty,
    );
  const [info, journal, notes, tasks, unfinished] = await Promise.all([
    call<Start>('app.start'),
    memo<Deed[]>('journal', []),
    memo<Record<string, Record<string, string>>>('notes', {}),
    memo<SavedTask[]>('tasks', []),
    memo<Unfinished[]>('left', []),
  ]);
  // Before 1.2.0, the app did not keep the version it had shown.
  const seen = info.settings?.seen ?? (Object.keys(info.settings ?? {}).length > 0 ? '1.1.0' : '');
  set((state) => ({
    ready: true,
    journal,
    notes,
    tasks,
    unfinished,
    settings: { ...state.settings, ...info.settings, seen },
    profiles: info.profiles,
    places: info.places,
    home: info.home,
    titles: info.titles,
    version: info.version,
    filezilla: info.filezilla,
    sshKeys: info.sshKeys,
    sshConfig: info.sshConfig,
    mobile: info.mobile,
    platform: info.platform,
    jobs: Object.fromEntries(info.transfers.map((job) => [job.id, job])),
  }));
  // Finished before the window was reloaded: the history has them already.
  info.transfers.filter((job) => job.state === 'done').forEach((job) => told.add(job.id));
  // The window was reloaded while servers were connected.
  info.sessions.forEach((session) => addTab(session));
  if (info.sessions.length === 0) void reopenPages();
  useStore.subscribe(rememberPages);
}

/** Opens the pages of the last time. A server that does not answer is only reported. */
async function reopenPages(): Promise<void> {
  const { settings, profiles } = get();
  if (!settings.reopen) return;
  for (const page of settings.pages) {
    const profile = profiles.find((item) => item.id === page.profile);
    if (profile) await connect(profile, { at: page, quiet: true });
  }
}

let remembered = '';

function rememberPages(): void {
  const { settings, tabs } = get();
  if (!settings.reopen) return;
  const pages = tabs
    .filter((tab) => tab.session.profile.id)
    .map((tab) => ({ profile: tab.session.profile.id, local: tab.local.path, remote: tab.remote.path }));
  const now = JSON.stringify(pages);
  if (now === remembered) return;
  remembered = now;
  saveSettings({ pages });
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

/** The pages of the project, opened in the browser. */
const LINKS = {
  kofi: 'https://ko-fi.com/rival960',
  github: 'https://github.com/Rival99900/RivFTPUltra',
};

export const openLink = (name: keyof typeof LINKS) =>
  attempt(async () => void (await call('link.open', { url: LINKS[name] })));

export const importServers = (from: 'filezilla' | 'sshConfig') =>
  attempt(async () => {
    const { added, withoutPassword, profiles } = await call<{
      added: number;
      withoutPassword: number;
      profiles: Profile[];
    }>(from === 'filezilla' ? 'profile.importFilezilla' : 'profile.importSsh', { path: get()[from] });
    set({ profiles, [from]: null });
    const title = added === 0 ? say('importedNone') : say('imported', { count: added });
    toast('good', title, withoutPassword ? say('importedLocked', { count: withoutPassword }) : undefined);
  });

export const label = (profile: Profile) => profile.name || profile.host;

interface ConnectOptions {
  password?: string;
  allowPlain?: boolean;
  /** Shows the server in front of this page, in the place of this computer. */
  across?: string;
  /** The folders to open first. */
  at?: { local: string; remote: string };
  /** Reports the problem instead of asking a question. */
  quiet?: boolean;
  /** Stays behind the page that is open. */
  behind?: boolean;
  /** What to do once connected, even after a question. */
  then?: (tab: string) => void;
}

/** Connects, and asks the questions that come up on the way. True once connected. */
export async function connect(profile: Profile, options: ConnectOptions = {}): Promise<boolean> {
  const session = crypto.randomUUID();
  const { password, allowPlain = false } = options;
  const again = (change: ConnectOptions = {}) => void connect(profile, { ...options, ...change });
  try {
    const opened = await call<Session>('session.open', {
      session,
      profile,
      password: password ?? null,
      allowPlain,
    });
    addTab(opened, options);
    options.then?.(opened.id);
    set((state) => ({
      profiles: state.profiles.map((item) =>
        item.id === profile.id ? { ...item, lastUsed: Math.floor(Date.now() / 1000) } : item,
      ),
    }));
    return true;
  } catch (problem) {
    const error = asEngineError(problem);
    // At home, the same question at each connection would only teach people to say yes.
    const remember = profile.id !== '' && isHome(profile.host);
    const identity = ['cert_unknown', 'cert_changed', 'host_unknown', 'host_changed'];
    if (options.quiet) {
      complain({ ...error, message: `${label(profile)}: ${error.message}` });
    } else if (identity.includes(error.code)) {
      openDialog({ kind: 'identity', error, profile, done: () => again() });
    } else if (error.code === 'plain_only') {
      openDialog({
        kind: 'confirm',
        title: say('plainTitle'),
        help: [say('plainHelp', { host: profile.host }), ...(remember ? [say('plainRemember')] : [])].join(
          ' ',
        ),
        confirm: say('plainContinue'),
        done: () => {
          if (!remember) return again({ allowPlain: true });
          void attempt(async () => {
            const saved = await saveProfile({ ...profile, protocol: 'ftp' });
            void connect(saved, { ...options, allowPlain: true });
          });
        },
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
        done: (next) => again({ password: next }),
      });
    } else {
      complain(error);
    }
    return false;
  }
}

function addTab(session: Session, { across, at, behind }: ConnectOptions = {}): void {
  const { settings, home, profiles } = get();
  const profile = profiles.find((item) => item.id === session.profile.id) ?? session.profile;
  const first = at?.remote || profile.remoteDir;
  const tab = {
    id: session.id,
    session: { ...session, profile },
    local: newPane(at?.local || profile.localDir || home, settings.hiddenLocal),
    remote: newPane(first || session.home, settings.hiddenRemote),
    across: null,
    live: null,
    alarm: null,
  };
  set((state) => ({
    tabs: [...state.tabs, tab],
    ...(behind ? {} : { active: session.id, side: 'remote' as const }),
  }));
  if (across && findTab(across)) {
    patchTab(across, { across: session.id });
    set({ active: across, side: 'local' });
  }
  void load(session.id, 'local');
  void load(session.id, 'remote').then(() => {
    // A first folder that no longer exists must not lock the door.
    if (findTab(session.id)?.remote.error && first) void go(session.id, 'remote', session.home);
  });
}

export function closeTab(id: string): void {
  set((state) => {
    const index = state.tabs.findIndex((tab) => tab.id === id);
    const tabs = state.tabs
      .filter((tab) => tab.id !== id)
      .map((tab) => (tab.across === id ? { ...tab, across: null } : tab));
    // Like in a browser, the next page takes its place.
    const next = (tabs[index] ?? tabs[index - 1])?.id ?? 'home';
    const clipboard = state.clipboard?.targets[0].tab === id ? null : state.clipboard;
    return { tabs, clipboard, active: state.active === id ? next : state.active };
  });
  void attempt(async () => void (await call('session.close', { session: id })));
}

/** The same server and the same folders in another page, with a connection of its own. */
export const duplicateTab = (id: string) =>
  attempt(async () => {
    const tab = findTab(id);
    if (!tab) return;
    const session = await call<Session>('session.twin', { session: id, as: crypto.randomUUID() });
    addTab(session, { at: { local: tab.local.path, remote: tab.remote.path } });
  });

/** Goes to the page before or after, the list of servers included. */
export function stepTab(step: number): void {
  const { tabs, active } = get();
  const ids = ['home', ...tabs.map((tab) => tab.id)];
  set({ active: ids[(ids.indexOf(active) + step + ids.length) % ids.length] });
}

/** Sends a folder of this computer each time something changes in it. */
export const toggleLive = (id: string) =>
  attempt(async () => {
    const tab = findTab(id);
    if (!tab) return;
    if (tab.live) {
      await call('watch.stop', { id: tab.live.id });
      patchTab(id, { live: null });
      return;
    }
    const [local, remote] = [tab.local.path, tab.remote.path];
    openDialog({
      kind: 'confirm',
      title: say('liveTitle'),
      help: say('liveHelp', { local, remote }),
      confirm: say('liveStart'),
      done: () =>
        void attempt(async () => {
          const watch = await call<string>('watch.start', { session: id, local, remote });
          patchTab(id, { live: { id: watch, local, remote } });
        }),
    });
  });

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
    if (side === 'remote') alarmSaw(tab, path, entries);
    void measure(tab, side, path);
    if (side === 'remote') void nameGames(tab, path, entries);
  } catch (problem) {
    if (findTab(tab)?.[side].path === path)
      patchPane(tab, side, { loading: false, error: asEngineError(problem), entries: [], extra: [] });
  }
}

export const isConsole = (tab: string) => {
  const profile = findTab(tab)?.session.profile;
  if (!profile || overSsh(profile.protocol)) return false;
  return (
    profile.template === 'console' ||
    (isHome(profile.host) && /ps[45]|playstation|console/i.test(profile.name))
  );
};

const USERS = '/user/home';

/** What a folder of a console stands for: the name of a game, or of an account. */
export function titleOf(titles: Record<string, string>, path: string, name: string): string | undefined {
  const game = titleId(name);
  return game ? titles[game] : titles[`${path}/${name}`];
}

/** Numbers without a name, so that each one is only asked once for each page. */
const nameless = new Set<string>();

async function nameGames(tab: string, path: string, entries: Entry[]): Promise<void> {
  if (!isConsole(tab)) return;
  const { titles } = get();
  const names = entries
    .map((entry) => (path === USERS && isFolder(entry) ? entry.name : (titleId(entry.name) ?? '')))
    .filter((name) => name && !titleOf(titles, path, name) && !nameless.has(tab + name));
  const missing = [...new Set(names)];
  // A few at a time: the first names show while the others are on their way.
  for (let at = 0; at < missing.length; at += 8) {
    if (findTab(tab)?.remote.path !== path) return;
    const some = missing.slice(at, at + 8);
    const found = await call<Record<string, string>>('console.labels', {
      session: tab,
      path,
      names: some,
    }).catch(() => null);
    if (!found) return;
    some.filter((name) => !found[name]).forEach((name) => nameless.add(tab + name));
    const next = Object.entries(found).map(([name, text]) => [titleId(name) ?? `${path}/${name}`, text]);
    set((state) => ({ titles: { ...state.titles, ...Object.fromEntries(next) } }));
  }
}

/** Servers that cannot tell their free space are only asked once. */
const silent = new Set<string>();

async function measure(tab: string, side: Side, path: string): Promise<void> {
  if (side === 'remote' && silent.has(tab)) return;
  const args = side === 'local' ? { path } : { session: tab, path };
  const space = await call<Space | null>(`${side}.space`, args).catch(() => null);
  if (!space && side === 'remote') silent.add(tab);
  if (findTab(tab)?.[side].path === path) patchPane(tab, side, { space });
}

/** Opens a folder. The one before stays within reach, like in a browser. */
export async function go(
  tab: string,
  side: Side,
  path: string,
  history?: Pick<PaneState, 'past' | 'future'>,
): Promise<void> {
  const pane = findTab(tab)?.[side];
  const from = pane?.path;
  const steps =
    history ??
    (pane && from !== path
      ? { past: [...pane.past, pane.path].slice(-50), future: [] }
      : { past: pane?.past ?? [], future: pane?.future ?? [] });
  // Going up puts the keyboard on the folder we come from.
  const focus =
    from && parentPath(side, from) === path ? (from.split(/[\\/]/).filter(Boolean).pop() ?? null) : null;
  patchPane(tab, side, {
    ...steps,
    path,
    filter: '',
    extra: [],
    entries: [],
    error: null,
    weights: {},
    weighing: false,
    focus,
    selected: focus ? new Set([focus]) : new Set(),
  });
  await load(tab, side, path);
}

export function travel(tab: string, side: Side, way: 'back' | 'forward'): void {
  const pane = findTab(tab)?.[side];
  if (!pane) return;
  const { past, future, path } = pane;
  const back = way === 'back';
  const next = back ? past.at(-1) : future[0];
  if (next === undefined) return;
  void go(
    tab,
    side,
    next,
    back
      ? { past: past.slice(0, -1), future: [path, ...future] }
      : { past: [...past, path], future: future.slice(1) },
  );
}

export function goUp(tab: string, side: Side): void {
  const pane = findTab(tab)?.[side];
  const parent = pane && parentPath(side, pane.path);
  if (parent) void go(tab, side, parent);
}

export function refresh(id: string): void {
  const page = findTab(id);
  if (!page) return;
  for (const bank of ['local', 'remote'] as const) {
    const { tab, side } = bankOf(page, bank);
    void load(tab.id, side);
  }
}

/** Nothing can be changed on the server while it is locked. The engine refuses too. */
export const setReadOnly = (id: string, on: boolean) =>
  attempt(async () => {
    const tab = findTab(id);
    if (!tab) return;
    await call('session.readOnly', { session: id, on });
    patchTab(id, { session: { ...tab.session, readOnly: on } });
    toast('good', say(on ? 'lockOn' : 'lockOff'), say(on ? 'lockOnHelp' : 'lockOffHelp'));
  });

/** Weighs each folder of the list, and writes the result in place of the empty size. */
export const weighFolders = (id: string, side: Side) =>
  attempt(async () => {
    const pane = findTab(id)?.[side];
    if (!pane || pane.weighing) return;
    const { path } = pane;
    const here = () => findTab(id)?.[side].path === path;
    patchPane(id, side, { weighing: true, weights: {} });
    try {
      for (const entry of allEntries(pane).filter(isFolder)) {
        if (!here()) return;
        const target = joinPath(side, path, entry.name);
        const weight =
          side === 'local'
            ? await call<Weight>('local.measure', { paths: [target] })
            : await runTask<Weight>('task.measure', {
                session: id,
                path,
                targets: [{ path: target, kind: 'dir' }],
              });
        const now = findTab(id)?.[side];
        if (now && here()) patchPane(id, side, { weights: { ...now.weights, [entry.name]: weight.size } });
      }
    } finally {
      if (here()) patchPane(id, side, { weighing: false });
    }
  });

/** What the pane shows, which is what a selection can hold. */
const inSight = (pane: PaneState) => allEntries(pane).filter((entry) => pane.hidden || !entry.hidden);

export function invertSelection(tab: string, side: Side): void {
  const pane = findTab(tab)?.[side];
  if (!pane) return;
  const names = inSight(pane)
    .map((entry) => entry.name)
    .filter((name) => !pane.selected.has(name));
  patchPane(tab, side, { selected: new Set(names) });
}

/** Selects every name that looks like `*.jpg`. */
export function selectByName(tab: string, side: Side): void {
  openDialog({
    kind: 'ask',
    title: say('selectLike'),
    help: say('selectLikeHelp'),
    label: say('name'),
    value: '',
    placeholder: '*.jpg, *.png',
    confirm: say('select'),
    done: (pattern) => {
      const pane = findTab(tab)?.[side];
      if (!pane) return;
      const test = nameTest(pattern);
      const names = inSight(pane)
        .map((entry) => entry.name)
        .filter(test);
      patchPane(tab, side, { selected: new Set(names), focus: names[0] ?? pane.focus, filter: '' });
      if (names.length === 0) toast('good', say('nothingMatches', { text: pattern }));
    },
  });
}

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
  if (entry.kind === 'link' || entry.hidden === 'closed') {
    // It may lead to a folder or to a file: the server knows.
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
        if (side === 'local') await call(what === 'folder' ? 'local.mkdir' : 'local.create', { path });
        else await call(what === 'folder' ? 'remote.mkdir' : 'remote.create', { session: tab, path });
        recordMade(tab, side, 'created', [path]);
        await load(tab, side);
        patchPane(tab, side, { selected: new Set([name]), focus: name });
      }),
  });
}

/** What was made can go to the bin, except on a phone, which has none. */
function recordMade(tab: string, side: Side, what: 'created' | 'copied' | 'unpacked', paths: string[]): void {
  const undo = side === 'local' && get().mobile ? null : ({ do: 'bin', paths } as const);
  record(tab, side, what, { name: baseName(paths[0]), count: paths.length }, undo);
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
      careful([target], () => void move([target], side, parentPath(side, path) ?? '/', name));
    },
  });
}

/** Asks once more before touching what a console needs to start. */
export function careful(items: Target[], run: () => void): void {
  const vital = items.find((item) => item.side === 'remote' && isConsole(item.tab) && isVital(item.path));
  if (!vital) return run();
  openDialog({
    kind: 'confirm',
    title: say('vitalTitle', { name: vital.entry.name }),
    help: say('vitalHelp'),
    confirm: say('vitalContinue'),
    danger: true,
    done: run,
  });
}

/** Moves items inside the same side, or renames one of them. */
export const move = (items: Target[], side: Side, folder: string, name?: string) =>
  attempt(async () => {
    const tab = items[0].tab;
    const moves: { from: string; to: string }[] = [];
    try {
      for (const item of items) {
        const to = joinPath(side, folder, name ?? item.entry.name);
        if (side === 'local') await call('local.rename', { from: item.path, to });
        else await call('remote.rename', { session: tab, from: item.path, to });
        moves.push({ from: item.path, to });
      }
      if (name) patchPane(tab, side, { selected: new Set([name]), focus: name });
      else toast('good', say('moved'));
    } finally {
      if (moves.length > 0) {
        const values = { name: items[0].entry.name, count: moves.length, to: name ?? folder };
        record(tab, side, name ? 'renamed' : 'moved', values, { do: 'move', moves });
        notesFollow(tab, side, moves);
      }
      await load(tab, side);
    }
  });

export function remove(items: Target[], forGood = false): void {
  if (items.length === 0) return;
  const { side, tab, entry } = items[0];
  const many = items.length > 1;
  const values = { name: entry.name, count: items.length };
  const { settings, mobile } = get();
  if (side === 'local') {
    const title = mobile
      ? say(many ? 'deleteMany' : 'deleteOne', values)
      : say(many ? 'deleteLocalMany' : 'deleteLocal', values);
    openDialog({
      kind: 'confirm',
      title,
      help: say(mobile ? 'deleteForGoodHelp' : 'deleteLocalHelp'),
      confirm: say('delete'),
      danger: true,
      done: () =>
        void attempt(async () => {
          await call('local.delete', { paths: items.map((item) => item.path) });
          record(tab, side, mobile ? 'erased' : 'binned', values);
          await load(tab, side);
        }),
    });
    return;
  }
  careful(items, () => {
    if (settings.trash && !forGood && !inTrash(items[0])) void putInTrash(items);
    else confirmErase(items, say('deleteRemoteHelp'));
  });
}

const inTrash = (item: Target) => item.path.includes('/.rivftp-trash');

function confirmErase(items: Target[], help: string): void {
  const many = items.length > 1;
  openDialog({
    kind: 'confirm',
    title: say(many ? 'deleteRemoteMany' : 'deleteRemote', {
      name: items[0].entry.name,
      count: items.length,
    }),
    help,
    confirm: say('delete'),
    danger: true,
    done: () => void erase(items),
  });
}

/** Deleting on a server only moves things aside, so it needs no question: it can be undone. */
async function putInTrash(items: Target[]): Promise<void> {
  const { tab } = items[0];
  try {
    const moved = await call<unknown[]>('trash.put', { session: tab, paths: items.map((item) => item.path) });
    const { name } = items[0].entry;
    const values = { name, count: items.length };
    const deed = record(tab, 'remote', 'binned', values, { do: 'restore', items: moved });
    toast(
      'good',
      items.length === 1 ? say('binnedOne', { name }) : say('binned', { count: items.length }),
      undefined,
      undefined,
      { label: say('undo'), run: () => void undo(deed), deed },
    );
  } catch (problem) {
    if (asEngineError(problem).code !== 'no_trash') return complain(problem);
    // Some accounts and most consoles cannot have a bin.
    confirmErase(items, say('noTrashHelp'));
  } finally {
    await load(tab, 'remote');
  }
}

const erase = (items: Target[]) =>
  attempt(async () => {
    const { tab } = items[0];
    const path = findTab(tab)?.remote.path ?? '/';
    const list = items.map((item) => ({ path: item.path, kind: item.entry.kind }));
    try {
      const { failed } = await runTask<{ failed: { error: EngineError }[] }>('task.delete', {
        session: tab,
        path,
        targets: list,
      });
      const count = items.length - failed.length;
      if (count > 0) record(tab, 'remote', 'erased', { name: items[0].entry.name, count });
      if (failed.length === 0) toast('good', say('deleted'));
      else {
        const { help } = explain(get().settings.lang, failed[0].error.code);
        toast('bad', say('deletedPartly', { count: failed.length }), help, failed[0].error.message);
      }
    } finally {
      await load(tab, 'remote');
    }
  });

/** Gives new rights, to everything inside the folders too when it is asked. */
export const changeRights = (items: Target[], mode: number, reach: string) =>
  attempt(async () => {
    const { tab, path } = items[0];
    const list = items.map((item) => ({ path: item.path, kind: item.entry.kind }));
    const before = rightsBefore(
      tab,
      items.map((item) => ({ path: item.path, name: item.entry.name, kind: item.entry.kind })),
    );
    try {
      const { done, failed } = await runTask<{ done: number; failed: { error: EngineError }[] }>(
        'task.rights',
        { session: tab, path, targets: list, mode, reach },
      );
      // What is inside a folder had rights that nobody wrote down.
      if (done > 0)
        record(
          tab,
          'remote',
          'rights',
          { name: items[0].entry.name, count: done },
          reach === 'chosen' ? before : null,
        );
      if (failed.length > 0) {
        const { help } = explain(get().settings.lang, failed[0].error.code);
        toast('bad', say('rightsPartly', { count: failed.length }), help, failed[0].error.message);
      } else if (done > 1) toast('good', say('rightsDone', { count: done }));
    } finally {
      await load(tab, 'remote');
    }
  });

export const openTrash = (tab: string) =>
  attempt(async () => {
    const near = findTab(tab)?.remote.path;
    const path = await call<string>('trash.folder', { session: tab, path: near });
    try {
      await call('remote.list', { session: tab, path });
    } catch (problem) {
      if (asEngineError(problem).code === 'connection_lost') throw problem;
      return toast('good', say('trashEmpty'));
    }
    patchPane(tab, 'remote', { sort: 'name', ascending: false });
    await go(tab, 'remote', path);
  });

/** A second copy next to the first. */
export const duplicate = (items: Target[]) =>
  attempt(async () => {
    const { tab, side } = items[0];
    const pane = findTab(tab)?.[side];
    if (!pane) return;
    if (side === 'local') return copyHere(items, tab, pane.path);
    const taken = new Set(allEntries(pane).map((entry) => entry.name));
    const made: string[] = [];
    try {
      for (const item of items) {
        const name = freeName(item.entry.name, taken);
        taken.add(name);
        await call('remote.copy', { session: tab, from: item.path, to: joinPath(side, pane.path, name) });
        made.push(name);
      }
    } finally {
      if (made.length > 0)
        recordMade(
          tab,
          side,
          'copied',
          made.map((name) => joinPath(side, pane.path, name)),
        );
      await load(tab, side);
      if (made.length > 0) patchPane(tab, side, { selected: new Set(made), focus: made[0] });
    }
  });

/** Copies inside this computer. */
async function copyHere(items: Target[], tab: string, into: string): Promise<void> {
  const paths = items.map((item) => item.path);
  const made = await call<string[]>('local.copy', { paths, into }).finally(() => load(tab, 'local'));
  if (findTab(tab)?.local.path === into) patchPane(tab, 'local', { selected: new Set(made), focus: made[0] });
  recordMade(
    tab,
    'local',
    'copied',
    made.map((name) => joinPath('local', into, name)),
  );
  toast('good', say('copiedHere', { count: made.length }));
}

/** Renames many items. Names that only change places go through a third one. */
export const renameAll = (changes: { target: Target; name: string }[]) =>
  attempt(async () => {
    const { tab, side, path } = changes[0].target;
    const folder = parentPath(side, path) ?? '/';
    const rename = async (from: string, to: string) => {
      const move = { from: joinPath(side, folder, from), to: joinPath(side, folder, to) };
      await call(`${side}.rename`, { session: tab, ...move });
      moves.push(move);
    };
    const old = new Set(changes.map(({ target }) => target.entry.name));
    const later: [string, string][] = [];
    const moves: { from: string; to: string }[] = [];
    try {
      for (const { target, name } of changes) {
        const from = target.entry.name;
        // Changing only capital letters is a clash too, on many systems.
        const clash = [...old].some((other) => other.toLowerCase() === name.toLowerCase());
        const step = clash ? `.rivftp-${later.length}-${name}` : name;
        await rename(from, step);
        old.delete(from);
        if (clash) later.push([step, name]);
      }
      for (const [step, name] of later) await rename(step, name);
      toast('good', say('renamedMany', { count: changes.length }));
      patchPane(tab, side, { selected: new Set(changes.map(({ name }) => name)) });
    } finally {
      if (moves.length > 0) {
        record(tab, side, 'renamedMany', { count: changes.length }, { do: 'move', moves });
        moves.forEach((move) => notesFollow(tab, side, [move]));
      }
      await load(tab, side);
    }
  });

// ------------------------------------------------------------------ favorites, links, programs

export const favoritesOf = (tab: string, side: Side) =>
  side === 'local' ? get().settings.favorites : (findTab(tab)?.session.profile.bookmarks ?? []);

export function toggleFavorite(tab: string, side: Side, path: string): void {
  const before = favoritesOf(tab, side);
  const next = before.includes(path) ? before.filter((item) => item !== path) : [...before, path];
  if (side === 'local') return saveSettings({ favorites: next });
  const page = findTab(tab);
  if (!page) return;
  const profile = { ...page.session.profile, bookmarks: next };
  // Every page of this server shows the same favorites.
  set((state) => ({
    tabs: state.tabs.map((item) =>
      item.id === tab || (profile.id && item.session.profile.id === profile.id)
        ? { ...item, session: { ...item.session, profile } }
        : item,
    ),
  }));
  const saved = get().profiles.find((item) => item.id === profile.id);
  if (saved) void attempt(async () => void (await saveProfile({ ...saved, bookmarks: next })));
}

/** Opens something with another program of this computer. */
export const openOutside = (what: { url: string } | { path: string }) =>
  attempt(async () => void (await call('url' in what ? 'link.open' : 'local.open', what)));

/** The address of a file of a website, when the form gave the address of the site. */
export function linkOf(target: Target): string | null {
  const tab = findTab(target.tab);
  if (!tab || target.side === 'local') return null;
  const { webAddress, remoteDir } = tab.session.profile;
  return webAddress ? webLink(webAddress, remoteDir || tab.session.home, target.path) : null;
}

export const editOutside = (target: Target) =>
  attempt(async () => {
    await call('file.editOutside', { session: target.tab, path: target.path });
    toast('good', say('editingOutside', { name: target.entry.name }), say('editingOutsideHelp'));
  });

interface SentBack {
  session: string;
  path: string;
  error: EngineError | null;
}

function sentBack({ session, path, error }: SentBack): void {
  if (error) {
    const { title, help } = explain(get().settings.lang, error.code);
    return toast('bad', `${baseName(path)}: ${title}`, help, error.message);
  }
  toast('good', say('sentBack', { name: baseName(path) }));
  refreshSoon(session, 'remote');
}

// ------------------------------------------------------------------ copy and paste

export function take(items: Target[], cut: boolean): void {
  if (items.length === 0) return;
  const words = items.map((item) => item.path).join('\n');
  set({ clipboard: { targets: items, cut, words: null } });
  // The clipboard of the system knows too: whatever is copied elsewhere later takes over.
  navigator.clipboard?.writeText(words).then(
    () => set((state) => ({ clipboard: state.clipboard && { ...state.clipboard, words } })),
    () => {},
  );
  toast('good', say(cut ? 'cutDone' : 'copyDone', { count: items.length }), say('pasteHelp'));
}

export function paste(tab: string, side: Side): void {
  const { clipboard } = get();
  const pane = findTab(tab)?.[side];
  if (!clipboard || !pane) return;
  const { targets: items, cut } = clipboard;
  const [first] = items;
  const inPlace = first.side === side && (side === 'local' || first.tab === tab);
  if (inPlace && parentPath(side, first.path) === pane.path) {
    if (!cut) void duplicate(items);
    return;
  }
  if (inPlace && cut) {
    set({ clipboard: null });
    careful(items, () => void move(items, side, pane.path).then(() => refreshSoon(tab, side)));
  } else if (first.side === 'local' && side === 'local') {
    void attempt(() => copyHere(items, tab, pane.path));
  } else {
    flow(items, { tab, side }, pane.path);
    // Nothing is erased on the other side: a file is worth more than a quick move.
    if (cut) toast('good', say('cutKept'), say('cutKeptHelp'));
  }
}

/** Files up to this size fit in the clipboard without freezing the window. */
const CLIP = 64 * 1024 * 1024;

const base64Of = (blob: Blob) =>
  new Promise<string>((done, fail) => {
    const reader = new FileReader();
    reader.onload = () => done(String(reader.result).split(',', 2)[1] ?? '');
    reader.onerror = () => fail(reader.error);
    reader.readAsDataURL(blob);
  });

const saveClip = (tab: string, side: Side, blob: Blob, name: string) =>
  attempt(async () => {
    const pane = findTab(tab)?.[side];
    if (!pane) return;
    if (blob.size > CLIP) throw { code: 'too_large', message: name };
    const path = joinPath(side, pane.path, name);
    const session = side === 'remote' ? tab : null;
    await call('clip.save', { session, path, base64: await base64Of(blob) });
    recordMade(tab, side, 'created', [path]);
    await load(tab, side);
    patchPane(tab, side, { selected: new Set([name]), focus: name });
    toast('good', say('clipSaved', { name }));
  });

/** What was copied in another program becomes a file here: a screenshot, a text, or files. */
export function pasteContent(tab: string, side: Side, files: File[], text: string): void {
  // A picture has no name of its own, and the system calls it `image.png`.
  const named = files.filter((file) => !/^image\.\w+$/.test(file.name));
  if (named.length > 0) {
    void (async () => {
      for (const file of named) await saveClip(tab, side, file, file.name);
    })();
    return;
  }
  const picture = files.at(0);
  const blob = picture ?? (text.trim() ? new Blob([text], { type: 'text/plain' }) : null);
  if (!blob) return toast('good', say('clipEmpty'), say('clipEmptyHelp'));
  const end = picture ? (picture.type.split('/')[1] ?? 'png').replace('jpeg', 'jpg') : 'txt';
  const value = `${say(picture ? 'clipPicture' : 'clipText')} ${stamp()}.${end}`;
  openDialog({
    kind: 'ask',
    title: say(picture ? 'clipPictureTitle' : 'clipTextTitle'),
    label: say('name'),
    value,
    select: value.lastIndexOf('.'),
    confirm: say('saveFile'),
    done: (name) => void saveClip(tab, side, blob, name),
  });
}

/** The same from a menu, where no key was pressed: the system may ask for an agreement. */
export async function pasteFromSystem(tab: string, side: Side): Promise<void> {
  try {
    const items = await navigator.clipboard.read();
    const files: File[] = [];
    let text = '';
    for (const item of items) {
      const type = item.types.find((name) => name.startsWith('image/'));
      if (type) files.push(new File([await item.getType(type)], `image.${type.split('/')[1]}`, { type }));
      else if (item.types.includes('text/plain')) text = await (await item.getType('text/plain')).text();
    }
    pasteContent(tab, side, files, text);
  } catch {
    toast('bad', say('clipClosed'), say('clipClosedHelp'));
  }
}

/** Starts the transfers that bring these items into a folder of either side. */
export function flow(items: Target[], to: { tab: string; side: Side }, into: string): void {
  if (items.length === 0) return;
  const [first] = items;
  const list = items.map(({ path, entry }) => ({
    path,
    kind: entry.kind,
    size: entry.size,
    mtime: entry.mtime,
  }));
  if (to.side === 'local') void transfer(first.tab, 'download', list, into);
  else if (first.side === 'local') void transfer(to.tab, 'upload', list, into);
  else void transfer(to.tab, 'relay', list, into, 'ask', first.tab);
}

export const copyPath = (path: string) =>
  attempt(async () => {
    await navigator.clipboard.writeText(path);
    toast('good', say('copied'), undefined, path);
  });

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
  /** While the duplicates are compared. */
  compared?: number;
  /** While a file is followed. */
  text?: string;
  again?: boolean;
}

/** What happens on the page that a phone opened. */
export interface ShareNews {
  id: string;
  step: 'seen' | 'sending' | 'sent' | 'receiving' | 'received' | 'failed';
  name?: string;
  error?: EngineError;
}

export const shareListeners = new Map<string, (news: ShareNews) => void>();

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
  /** Another name at the destination. */
  name?: string;
}

export const transfer = (
  tab: string,
  way: Job['way'],
  items: Item[],
  into: string,
  choice = 'ask',
  source?: string,
) =>
  attempt(async () => {
    if (items.length === 0) return;
    set((state) => ({ preparing: state.preparing + 1, dock: 'transfers' }));
    try {
      const count = await call<number>('transfer.start', {
        session: tab,
        source,
        way,
        items,
        into,
        choice,
      });
      if (count === 0) {
        toast('good', say('nothingToSend'));
        refresh(tab);
      }
    } finally {
      set((state) => ({ preparing: state.preparing - 1 }));
    }
  });

/** Brings items of a server as one ZIP in the folder of this computer that is open. */
export function pack(items: Target[]): void {
  if (items.length === 0) return;
  const { tab, path, entry } = items[0];
  const page = findTab(tab);
  if (!page) return;
  const into = page.local.path;
  const one = items.length === 1;
  const folder = baseName(parentPath('remote', path) ?? '/').replaceAll('/', '');
  openDialog({
    kind: 'work',
    title: say('packTitle'),
    name: 'task.pack',
    args: {
      session: tab,
      path,
      targets: items.map((item) => ({ path: item.path, kind: item.entry.kind })),
      into,
      name: `${one ? entry.name : `${folder || label(page.session.profile)} ${stamp()}`}.zip`,
    },
    done: (result) => {
      const { name, files } = result as { name: string; files: number };
      record(tab, 'local', 'packed', { name });
      void load(tab, 'local');
      const show = async () => {
        set({ active: tab, side: 'local' });
        patchTab(tab, { across: null });
        if (findTab(tab)?.local.path !== into) await go(tab, 'local', into);
        patchPane(tab, 'local', { selected: new Set([name]), focus: name, filter: '' });
      };
      toast('good', say('packed', { name }), say('fileCount', { count: files }), undefined, {
        label: say('show'),
        run: () => void show(),
      });
    },
  });
}

/** Opens a ZIP in a new folder next to it, on the server or here. */
export function unpack({ tab, side, path }: Target): void {
  openDialog({
    kind: 'work',
    title: say('unpackTitle'),
    name: side === 'remote' ? 'task.unpack' : 'local.unpack',
    args: { session: tab, path },
    done: (result) => {
      const { name, files, refused } = result as { name: string; files: number; refused: number };
      recordMade(tab, side, 'unpacked', [joinPath(side, parentPath(side, path) ?? '/', name)]);
      void load(tab, side).then(() => patchPane(tab, side, { selected: new Set([name]), focus: name }));
      const help = [
        say('fileCount', { count: files }),
        refused > 0 && say('unpackRefused', { count: refused }),
      ].filter(Boolean);
      toast('good', say('unpacked', { name }), help.join('. '));
    },
  });
}

/** Brings the selection of one bank into the folder open on the other bank. */
export function transferSelection(id: string, from: Side, into?: string): void {
  const page = findTab(id);
  if (!page) return;
  const source = bankOf(page, from);
  const target = bankOf(page, from === 'local' ? 'remote' : 'local');
  const to = { tab: target.tab.id, side: target.side };
  flow(targets(source.tab.id, source.side), to, into ?? target.tab[target.side].path);
}

export const answerConflicts = (ids: number[], choice: string) =>
  attempt(async () => void (await call('transfer.answer', { ids, choice })));

/** Opens the folder where a file arrived, and puts the light on it. */
export async function showJob(job: Job): Promise<void> {
  const side: Side = job.way === 'download' ? 'local' : 'remote';
  const { active, tabs } = get();
  const page = findTab(job.session) ?? (side === 'local' ? (findTab(active) ?? tabs[0]) : undefined);
  if (!page) return toast('bad', say('err_no_session'), say('err_no_session_help'));
  const path = side === 'local' ? job.local : job.remote;
  const folder = parentPath(side, path) ?? '/';
  set({ active: page.id, side });
  if (side === 'local' && page.across) patchTab(page.id, { across: null });
  if (page[side].path === folder) await load(page.id, side);
  else await go(page.id, side, folder);
  const name = baseName(path);
  patchPane(page.id, side, { selected: new Set([name]), focus: name, filter: '' });
}

export const controlJobs = (action: 'pause' | 'resume' | 'cancel', ids: number[]) =>
  attempt(async () => void (await call(`transfer.${action}`, { ids })));

/** These ones leave before all the others that wait. */
export const goFirst = (ids: number[]) => attempt(async () => void (await call('transfer.first', { ids })));

/** Forgets what the last visit left in the middle. The files stay where they are. */
export const forgetUnfinished = () =>
  attempt(async () => {
    set({ unfinished: [] });
    await call('memo.save', { name: 'left', value: [] });
  });

function groupBy<T, K>(list: T[], key: (item: T) => K): Map<K, T[]> {
  const groups = new Map<K, T[]>();
  for (const item of list) groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
  return groups;
}

/** Connects again to each server, and goes on from where the last visit stopped. */
export async function resumeUnfinished(): Promise<void> {
  const { unfinished, profiles } = get();
  const groups = groupBy(unfinished, (item) => item.profile);
  for (const [id, items] of groups) {
    const go = (tab: string) => {
      for (const way of ['download', 'upload'] as const)
        for (const [choice, some] of groupBy(
          items.filter((item) => item.way === way),
          (item) => item.choice,
        )) {
          const [from, to]: Side[] = way === 'download' ? ['remote', 'local'] : ['local', 'remote'];
          const list = some.map((item) => ({
            path: item[from],
            kind: 'file' as const,
            size: item.size,
            mtime: item.mtime,
            into: parentPath(to, item[to]) ?? '/',
            name: baseName(item[to]),
          }));
          void transfer(tab, way, list, '', choice);
        }
      // Only now: a server that does not answer keeps its place in the list.
      const rest = get().unfinished.filter((item) => item.profile !== id);
      set({ unfinished: rest });
      void call('memo.save', { name: 'left', value: rest }).catch(complain);
    };
    const open = get().tabs.find((tab) => tab.session.profile.id === id);
    const profile = profiles.find((item) => item.id === id);
    if (open) go(open.id);
    else if (profile) await connect(profile, { then: go });
    else {
      toast('bad', say('taskOrphan'), say('unfinishedOrphan'));
      const rest = get().unfinished.filter((item) => item.profile !== id);
      set({ unfinished: rest });
      void call('memo.save', { name: 'left', value: rest }).catch(complain);
    }
  }
}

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
      touched.set(job.session, sides.add(job.way === 'download' ? 'local' : 'remote'));
    }
    jobs[job.id] = job;
  }
  set({ jobs });

  for (const [session, sides] of touched) for (const side of sides) refreshSoon(session, side);
  tellTransfers(jobs);

  const wasBusy = Object.values(before).some((job) => !over(job));
  const list = Object.values(jobs);
  if ((wasBusy || touched.size > 0) && list.every(over) && get().preparing === 0) {
    // A pause is a choice: the person is there.
    if (get().whenDone !== 'nothing' && !list.some((job) => job.state === 'paused'))
      openDialog({ kind: 'finished', failed: list.filter((job) => job.state === 'failed').length });
    const done = changed.filter((job) => job.state === 'done');
    if (done.length > 0) {
      callForAttention();
      const count = list.filter((job) => job.state === 'done').length;
      toast(
        'good',
        count === 1 ? say('allDoneOne', { name: done[0].name }) : say('allDone', { count }),
        count === 1 ? formatSize(done[0].size, get().settings.lang) : undefined,
      );
    }
  }
}

/** The files that arrived and that the history does not know yet. */
const told = new Set<number>();

/** Once everything is still, one line for each way instead of one for each file. */
function tellTransfers(jobs: Record<number, Job>): void {
  const list = Object.values(jobs);
  if (!list.every(over)) return;
  const groups = new Map<string, Job[]>();
  for (const job of list) {
    if (job.state !== 'done' || told.has(job.id)) continue;
    told.add(job.id);
    const key = `${job.session} ${job.way}`;
    groups.set(key, [...(groups.get(key) ?? []), job]);
  }
  for (const [first, ...others] of groups.values())
    record(first.session, 'remote', first.way === 'download' ? 'got' : 'sent', {
      name: first.name,
      count: others.length + 1,
    });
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
