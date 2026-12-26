import { create } from 'zustand';
import type { Lang } from '../i18n';
import type { Key } from '../i18n/en';
import type { SortKey } from './format';
import type { EngineError, Entry, Job, LogLine, Place, Profile, Session, Side } from './types';

export interface Settings {
  lang: Lang;
  theme: 'auto' | 'light' | 'dark';
  hiddenRemote: boolean;
  hiddenLocal: boolean;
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
}

export interface Tab {
  id: string;
  session: Session;
  local: PaneState;
  remote: PaneState;
}

export interface MenuItem {
  label: string;
  run: () => void;
  danger?: boolean;
  shortcut?: string;
}

export interface Toast {
  id: number;
  tone: 'good' | 'bad';
  title: string;
  help?: string;
  raw?: string;
}

export interface Target {
  side: Side;
  tab: string;
  path: string;
  entry: Entry;
}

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
  | { kind: 'rights'; tab: string; targets: Target[] }
  | { kind: 'editor'; target: Target }
  | { kind: 'deepLook'; tab: string }
  | { kind: 'search'; tab: string }
  | { kind: 'usage'; tab: string }
  | { kind: 'compare'; tab: string }
  | { kind: 'server'; tab: string };

export interface State {
  ready: boolean;
  version: string;
  settings: Settings;
  profiles: Profile[];
  places: Place[];
  home: string;
  filezilla: string | null;
  sshKeys: string[];
  tabs: Tab[];
  active: string;
  /** The side that receives the keyboard. */
  side: Side;
  jobs: Record<number, Job>;
  preparing: number;
  log: LogLine[];
  toasts: Toast[];
  dialogs: Dialog[];
  menu: { x: number; y: number; items: (MenuItem | null)[] } | null;
  dock: 'transfers' | 'activity' | null;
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
});

export const useStore = create<State>(() => ({
  ready: false,
  version: '',
  settings: {
    lang: navigator.language.toLowerCase().startsWith('fr') ? 'fr' : 'en',
    theme: 'auto',
    hiddenRemote: true,
    hiddenLocal: false,
  },
  profiles: [],
  places: [],
  home: '/',
  filezilla: null,
  sshKeys: [],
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
