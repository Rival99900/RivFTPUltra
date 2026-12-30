import { create } from 'zustand';
import type { Lang } from '../i18n';
import type { Key } from '../i18n/en';
import type { SortKey } from './format';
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
} from './types';
import type { News } from './versions';

export interface Settings {
  lang: Lang;
  theme: 'auto' | 'light' | 'dark';
  hiddenRemote: boolean;
  hiddenLocal: boolean;
  /** Megabytes per second, 0 for no limit. */
  speedLimit: number;
  /** Compare the content of each file after its transfer, when the server can. */
  verify: boolean;
  /** Deleting on a server moves to a bin that can be undone. */
  trash: boolean;
  /** Open the same pages again at the next start. */
  reopen: boolean;
  pages: SavedPage[];
  /** Favorite folders of this computer. */
  favorites: string[];
  updates: boolean;
  /** Leave behind what systems scatter in folders, such as `Thumbs.db`. */
  skipJunk: boolean;
  /** Names that never travel with their folder: `*.psd, node_modules`. */
  skipNames: string;
  /** The size of everything on screen, in percent. */
  zoom: number;
  /** The last version whose news were shown. */
  seen: string;
}

/** A newer version, and the way this copy can get it. */
export interface Update {
  version: string;
  how: 'itself' | 'android' | 'ios' | 'page';
  file: string | null;
  sum: string | null;
  page: string | null;
  news: News[];
  state: 'ready' | 'busy';
  percent: number;
}

export interface SavedPage {
  profile: string;
  local: string;
  remote: string;
}

export interface PaneState {
  path: string;
  entries: Entry[];
  /** Items found by the deep look, kept while the folder stays open. */
  extra: Entry[];
  loading: boolean;
  error: EngineError | null;
  selected: ReadonlySet<string>;
  /** The item the keyboard is on. */
  focus: string | null;
  filter: string;
  sort: SortKey;
  ascending: boolean;
  hidden: boolean;
  view: 'list' | 'gallery';
  space: Space | null;
  /** What the folders weigh, by name, once it was asked. */
  weights: Record<string, number>;
  /** Weighing them now. */
  weighing: boolean;
  /** The folders to go back to, and those to go forward to. */
  past: string[];
  future: string[];
}

/** A page: a server, with this computer or another server in front of it. */
export interface Tab {
  id: string;
  session: Session;
  local: PaneState;
  remote: PaneState;
  /** The page whose server takes the place of this computer. */
  across: string | null;
  /** The folder sent as it changes. */
  live: { id: string; local: string; remote: string } | null;
  /** The folder of the server that calls when something changes in it. */
  alarm: string | null;
}

export interface MenuItem {
  label: string;
  run: () => void;
  danger?: boolean;
  shortcut?: string;
  checked?: boolean;
}

export interface Toast {
  id: number;
  tone: 'good' | 'bad';
  title: string;
  help?: string;
  raw?: string;
  /** `deed` is the action of the history that this button takes back. */
  action?: { label: string; run: () => void; deed?: string };
}

export interface Target {
  side: Side;
  tab: string;
  path: string;
  entry: Entry;
}

/** One of two texts to compare. */
export interface TextSide {
  /** Null for a file of this computer. */
  session: string | null;
  path: string;
  place: string;
}

/** What the computer does once the last transfer is over. */
export type Then = 'nothing' | 'close' | 'sleep' | 'off';

export type Dialog =
  | { kind: 'settings' }
  | { kind: 'palette' }
  | {
      kind: 'ask';
      title: string;
      help?: string;
      label: string;
      value: string;
      placeholder?: string;
      confirm: string;
      secret?: boolean;
      /** An empty answer is an answer. */
      optional?: boolean;
      select?: number;
      done: (value: string) => void;
    }
  | {
      kind: 'confirm';
      title: string;
      help?: string;
      confirm: string;
      danger?: boolean;
      done: () => void;
    }
  | { kind: 'identity'; error: EngineError; profile: Profile; done: () => void }
  | { kind: 'batch'; tab: string; targets: Target[] }
  | { kind: 'shortcuts' }
  | { kind: 'rights'; tab: string; targets: Target[] }
  | { kind: 'editor'; target: Target }
  | { kind: 'deepLook'; tab: string }
  | { kind: 'search'; tab: string; hidden?: boolean }
  | { kind: 'spots'; tab: string }
  | { kind: 'info'; tab: string; targets: Target[] }
  | { kind: 'usage'; tab: string }
  | { kind: 'compare'; tab: string }
  | { kind: 'server'; tab: string }
  | { kind: 'toolbox'; tab: string }
  | { kind: 'changes'; tab: string }
  | { kind: 'recent'; tab: string }
  | { kind: 'health'; tab: string }
  | { kind: 'twins'; tab: string }
  | { kind: 'oneClick'; tab: string }
  | { kind: 'speed'; tab: string }
  | { kind: 'keep'; tab: string }
  | { kind: 'texts'; before: TextSide; after: TextSide }
  | { kind: 'finished'; failed: number }
  | { kind: 'follow'; target: Target }
  | { kind: 'phone'; items: Target[]; into: { tab: string; side: Side; path: string } | null }
  | {
      kind: 'work';
      title: string;
      name: string;
      args: Record<string, unknown>;
      done: (result: unknown) => void;
    }
  | { kind: 'update' }
  | { kind: 'news'; since?: string };

export interface State {
  ready: boolean;
  version: string;
  settings: Settings;
  profiles: Profile[];
  places: Place[];
  home: string;
  /** The names of games by their number, and of the accounts of consoles. */
  titles: Record<string, string>;
  filezilla: string | null;
  sshKeys: string[];
  sshConfig: string | null;
  /** Phones have no recycle bin, no keychain and no other program to open files. */
  mobile: boolean;
  platform: string;
  update: Update | null;
  /** The last actions, the most recent first. */
  journal: Deed[];
  notes: Record<string, Record<string, string>>;
  tasks: SavedTask[];
  unfinished: Unfinished[];
  whenDone: Then;
  tabs: Tab[];
  active: string;
  /** What Ctrl C or Ctrl X took, and the words that stand for it in the clipboard of the system. */
  clipboard: { targets: Target[]; cut: boolean; words: string | null } | null;
  /** The bank that receives the keyboard, and the one on screen on a phone. */
  side: Side;
  jobs: Record<number, Job>;
  preparing: number;
  log: LogLine[];
  toasts: Toast[];
  dialogs: Dialog[];
  menu: { x: number; y: number; items: (MenuItem | null)[] } | null;
  dock: 'transfers' | 'activity' | 'history' | null;
}

export const newPane = (path: string, hidden: boolean): PaneState => ({
  path,
  entries: [],
  extra: [],
  loading: true,
  error: null,
  selected: new Set(),
  focus: null,
  filter: '',
  sort: 'name',
  ascending: true,
  hidden,
  view: 'list',
  space: null,
  weights: {},
  weighing: false,
  past: [],
  future: [],
});

export const useStore = create<State>(() => ({
  ready: false,
  version: '',
  settings: {
    lang: navigator.language.toLowerCase().startsWith('fr') ? 'fr' : 'en',
    theme: 'auto',
    hiddenRemote: true,
    hiddenLocal: false,
    speedLimit: 0,
    verify: false,
    trash: true,
    reopen: false,
    pages: [],
    favorites: [],
    updates: true,
    skipJunk: false,
    skipNames: '',
    zoom: 100,
    seen: '',
  },
  profiles: [],
  places: [],
  home: '/',
  titles: {},
  filezilla: null,
  sshKeys: [],
  sshConfig: null,
  mobile: false,
  platform: '',
  update: null,
  journal: [],
  notes: {},
  tasks: [],
  unfinished: [],
  whenDone: 'nothing',
  clipboard: null,
  tabs: [],
  active: 'home',
  side: 'remote',
  jobs: {},
  preparing: 0,
  log: [],
  toasts: [],
  dialogs: [],
  menu: null,
  dock: 'transfers',
}));

export const get = useStore.getState;
export const set = useStore.setState;

export const findTab = (id: string) => get().tabs.find((tab) => tab.id === id);

/** The account of a server, whatever name was given to it. */
export const serverKey = ({ user, host, port }: Profile) => `${user}@${host}:${port}`.toLowerCase();

/** What a bank shows. The left one can hold another server, which is the remote side of its page. */
export function bankOf(page: Tab, bank: Side): { tab: Tab; side: Side } {
  const other = bank === 'local' && page.across ? findTab(page.across) : undefined;
  return other ? { tab: other, side: 'remote' } : { tab: page, side: bank };
}

/** The same for a component, which must follow the changes of the other page too. */
export function useBank(page: Tab, bank: Side): { tab: Tab; side: Side } {
  useStore((state) => page.across && state.tabs.find((tab) => tab.id === page.across));
  return bankOf(page, bank);
}

export const patchTab = (id: string, patch: Partial<Tab>) =>
  set((state) => ({ tabs: state.tabs.map((tab) => (tab.id === id ? { ...tab, ...patch } : tab)) }));

export function patchPane(tab: string, side: Side, patch: Partial<PaneState>): void {
  set((state) => ({
    tabs: state.tabs.map((item) =>
      item.id === tab ? { ...item, [side]: { ...item[side], ...patch } } : item,
    ),
  }));
}

export const openDialog = (dialog: Dialog) => set((state) => ({ dialogs: [...state.dialogs, dialog] }));
export const closeDialog = () => set((state) => ({ dialogs: state.dialogs.slice(0, -1) }));

export type { Key };

/** Macs have their own key where the others have Ctrl. */
export const keyText = (keys: string) =>
  get().platform === 'macos' ? keys.replaceAll(/Ctrl (?!Tab)/g, '⌘ ') : keys;
