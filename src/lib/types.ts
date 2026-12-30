declare module 'react' {
  interface CSSProperties {
    /** The color that the person gave to a server. */
    '--mark'?: string;
  }
}

export type Kind = 'file' | 'dir' | 'link';
export type Hidden = 'dot' | 'server' | 'system' | 'unlisted' | 'closed';
export type Side = 'local' | 'remote';

export interface Entry {
  name: string;
  kind: Kind;
  size: number;
  mtime: number | null;
  precise: boolean;
  mode: number | null;
  owner: string | null;
  group: string | null;
  target: string | null;
  hidden: Hidden | null;
}

export type Protocol = 'auto' | 'ftp' | 'ftps' | 'ftps-implicit' | 'sftp' | 'scp';
export type Template = 'website' | 'ssh' | 'console' | 'nas' | 'other';

export interface Profile {
  id: string;
  name: string;
  template: Template;
  protocol: Protocol;
  host: string;
  port: number;
  user: string;
  /** A path, or `@agent`. */
  keyFile: string;
  /** The id of the SSH server to go through. */
  jump: string;
  remoteDir: string;
  localDir: string;
  parallel: number;
  active: boolean;
  savePassword: boolean;
  /** Look and download, without ever changing anything there. */
  readOnly: boolean;
  color: string;
  webAddress: string;
  bookmarks: string[];
  lastUsed: number;
}

export interface ServerInfo {
  protocol: string;
  software: string;
  system: string;
  encryption: string;
  features: string[];
  canResume: boolean;
  canChmod: boolean;
  canSetTime: boolean;
  canCopy: boolean;
  canHash: boolean;
}

export interface Session {
  id: string;
  profile: Profile;
  home: string;
  info: ServerInfo;
  readOnly: boolean;
}

export interface EngineError {
  code: string;
  message: string;
  detail?: Record<string, unknown>;
}

export type JobState =
  'waiting' | 'conflict' | 'running' | 'paused' | 'done' | 'skipped' | 'failed' | 'cancelled';

export interface Job {
  id: number;
  session: string;
  /** The server the file comes from, when it goes from one server to another. */
  from: string | null;
  way: 'download' | 'upload' | 'relay';
  name: string;
  local: string;
  remote: string;
  size: number;
  done: number;
  speed: number;
  state: JobState;
  error: EngineError | null;
  tries: number;
  mtime: number | null;
  /** Both sides gave the same SHA-256. */
  verified: boolean;
  /** The size that the server had promised, when the file turned out to have another one. */
  announced: number | null;
  existing: Entry | null;
}

export interface Space {
  free: number;
  total: number | null;
}

/** How to take back an action. */
export type Undo =
  | { do: 'move'; moves: { from: string; to: string }[] }
  | { do: 'restore'; items: unknown[] }
  | { do: 'bin'; paths: string[] }
  | { do: 'rights'; items: { path: string; kind: Kind; mode: number }[] };

/** One line of the history. */
export interface Deed {
  id: string;
  at: number;
  /** The server, or `here` for this computer. */
  place: string;
  server: string;
  what:
    | 'renamed'
    | 'renamedMany'
    | 'moved'
    | 'binned'
    | 'erased'
    | 'created'
    | 'copied'
    | 'rights'
    | 'sent'
    | 'got'
    | 'packed'
    | 'unpacked';
  values: { name?: string; count?: number; to?: string };
  undo: Undo | null;
  undone?: boolean;
}

/** A transfer that is started again with one click. */
export interface SavedTask {
  id: string;
  name: string;
  profile: string;
  way: 'upload' | 'download';
  local: string;
  remote: string;
  /** Only what is newer, or a new dated folder each time. */
  mode: 'newer' | 'dated';
  lastRun: number;
  /** The hours between two runs on its own, while the app is open. 0 when only a click starts it. */
  every?: number;
}

/** A transfer that the last visit left in the middle. */
export interface Unfinished {
  profile: string;
  way: 'upload' | 'download';
  local: string;
  remote: string;
  size: number;
  mtime: number | null;
  choice: string;
}

/** The list of a folder at one moment. */
export interface Photo {
  id: string;
  path: string;
  at: number;
  files: number;
  folders: number;
  size: number;
}

export interface Device {
  host: string;
  port: number;
  protocol: Protocol;
  banner: string;
  template: Template;
}

export interface Version {
  path: string;
  at: number;
  size: number;
}

/** A folder of a console worth knowing. */
export interface Spot {
  id: string;
  path: string;
  user: string | null;
}

export interface Weight {
  size: number;
  files: number;
  folders: number;
  hidden: number;
  closed: number;
}

export interface Place {
  id: string;
  path: string;
}

export interface LogLine {
  session: string;
  way: 'in' | 'out' | 'info';
  text: string;
  at: number;
}

export interface FileContent {
  path: string;
  entry: Entry;
  size: number;
  text?: string;
  encoding?: string;
  crlf?: boolean;
  base64?: string;
  /** What a `param.sfo` holds. */
  fields?: [string, string | number][];
}

export interface Difference {
  path: string;
  status: 'local' | 'remote' | 'different' | 'date';
  newer: Side | null;
  local: Entry | null;
  remote: Entry | null;
}
