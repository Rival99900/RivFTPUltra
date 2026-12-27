import { label, load, say, toast } from './actions';
import { call } from './engine';
import { findTab, get, patchTab } from './store';
import { callForAttention } from './taskbar';
import type { Entry } from './types';

const EVERY = 15_000;

type Seen = Map<string, string>;

/** What each followed folder held the last time someone looked at it. */
const known = new Map<string, Seen>();

const see = (entries: Entry[]): Seen =>
  new Map(entries.map((entry) => [entry.name, `${entry.kind} ${entry.size} ${entry.mtime}`]));

const look = async (tab: string, path: string) =>
  see((await call<{ entries: Entry[] }>('remote.list', { session: tab, path })).entries);

/** The folder was just shown: what the person sees, or did, is not news. */
export function alarmSaw(tab: string, path: string, entries: Entry[]): void {
  if (findTab(tab)?.alarm === path) known.set(tab, see(entries));
}

/** The names that appeared, changed, or are gone. */
export const differences = (before: Seen, now: Seen) => ({
  added: [...now.keys()].filter((name) => !before.has(name)),
  changed: [...now.keys()].filter((name) => before.has(name) && before.get(name) !== now.get(name)),
  gone: [...before.keys()].filter((name) => !now.has(name)),
});

const some = (names: string[]) =>
  names.slice(0, 4).join(', ') + (names.length > 4 ? ` (+${names.length - 4})` : '');

/** Looks at a folder of the server from time to time, and tells what changed in it. */
export async function toggleAlarm(id: string, every = EVERY): Promise<void> {
  const tab = findTab(id);
  if (!tab) return;
  if (tab.alarm) {
    patchTab(id, { alarm: null });
    return toast('good', say('alarmOff'));
  }
  const { path } = tab.remote;
  known.set(id, await look(id, path));
  patchTab(id, { alarm: path });
  toast('good', say('alarmOn'), say('alarmOnHelp', { path }));
  const watching = () => findTab(id)?.alarm === path;
  let ours = false;
  const again = async () => {
    if (!watching()) return known.delete(id);
    // Our own transfers are not news, and they need the connection more.
    if (Object.values(get().jobs).some((job) => job.session === id && job.state === 'running')) ours = true;
    else {
      const now = await look(id, path).catch(() => null);
      if (!watching()) return known.delete(id);
      if (now && !ours) tell(id, path, differences(known.get(id) ?? now, now));
      if (now) {
        known.set(id, now);
        ours = false;
      }
    }
    setTimeout(() => void again(), every);
  };
  setTimeout(() => void again(), every);
}

function tell(id: string, path: string, { added, changed, gone }: ReturnType<typeof differences>): void {
  const tab = findTab(id);
  if (!tab || added.length + changed.length + gone.length === 0) return;
  const lines = [
    added.length > 0 && say('alarmAdded', { names: some(added) }),
    changed.length > 0 && say('alarmChanged', { names: some(changed) }),
    gone.length > 0 && say('alarmGone', { names: some(gone) }),
  ];
  const title = say('alarmTitle', { name: label(tab.session.profile) });
  toast('good', title, lines.filter(Boolean).join(' '), path);
  callForAttention();
  if (tab.remote.path === path) void load(id, 'remote');
}
