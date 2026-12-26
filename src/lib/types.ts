export type Kind = 'file' | 'dir' | 'link';
export type Hidden = 'dot' | 'server' | 'system' | 'unlisted';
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

export type Protocol = 'auto' | 'ftp' | 'ftps' | 'ftps-implicit' | 'sftp';
export type Template = 'website' | 'ssh' | 'console' | 'nas' | 'other';

export interface Profile {
  id: string;
  name: string;
  template: Template;
  protocol: Protocol;
  host: string;
  port: number;
  user: string;
  keyFile: string;
  remoteDir: string;
  localDir: string;
  parallel: number;
  active: boolean;
  savePassword: boolean;
  color: string;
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
}

export interface Session {
  id: string;
  profile: Profile;
  home: string;
  info: ServerInfo;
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
  way: 'download' | 'upload';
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
  existing: Entry | null;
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
}

export interface Difference {
  path: string;
  status: 'local' | 'remote' | 'different' | 'date';
  newer: Side | null;
  local: Entry | null;
  remote: Entry | null;
}
