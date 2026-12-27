import { allEntries, complain, load, runTask, say, toast } from './actions';
import { call } from './engine';
import { findTab, get, serverKey, set } from './store';
import type { Deed, Kind, Side, Undo } from './types';

/** Older actions are only undone from the list: the shortcut must not touch what people forgot. */
const started = Math.floor(Date.now() / 1000);

let saving: ReturnType<typeof setTimeout> | undefined;

function save(): void {
  clearTimeout(saving);
  saving = setTimeout(
    () => void call('memo.save', { name: 'journal', value: get().journal }).catch(complain),
    400,
  );
}

const placeOf = (tab: string, side: Side) => {
  const page = findTab(tab);
  return page && (side === 'local' ? 'here' : serverKey(page.session.profile));
};

/** Writes an action in the history, with the way back when there is one. */
export function record(
  tab: string,
  side: Side,
  what: Deed['what'],
  values: Deed['values'],
  undo: Undo | null = null,
): string {
  const page = findTab(tab);
  const place = placeOf(tab, side);
  const id = crypto.randomUUID();
  if (!page || !place) return id;
  const { profile } = page.session;
  const server = side === 'local' ? '' : profile.name || profile.host;
  const deed: Deed = { id, at: Math.floor(Date.now() / 1000), place, server, what, values, undo };
  set((state) => ({ journal: [deed, ...state.journal].slice(0, 300) }));
  save();
  return id;
}

export function clearHistory(): void {
  set({ journal: [] });
  save();
}

/** Takes back one action. The server must be open: a file is never guessed from another place. */
export async function undo(id: string): Promise<void> {
  const deed = get().journal.find((item) => item.id === id);
  if (!deed?.undo || deed.undone) return;
  const local = deed.place === 'here';
  const pages = get().tabs.filter((tab) => local || serverKey(tab.session.profile) === deed.place);
  const session = pages[0]?.id;
  if (!local && !session)
    return toast('bad', say('undoClosed', { name: deed.server }), say('undoClosedHelp'));
  const back = deed.undo;
  try {
    if (back.do === 'move') {
      // The last one first: names may have changed places.
      for (const { from, to } of [...back.moves].reverse())
        await call(local ? 'local.rename' : 'remote.rename', { session, from: to, to: from });
    } else if (back.do === 'restore') {
      await call('trash.restore', { session, items: back.items });
    } else if (back.do === 'bin') {
      if (local) await call('local.delete', { paths: back.paths });
      else await call('trash.put', { session, paths: back.paths });
    } else {
      for (const { path, kind, mode } of back.items)
        await runTask('task.rights', {
          session,
          path,
          targets: [{ path, kind }],
          mode,
          reach: 'chosen',
        });
    }
    set((state) => ({
      journal: state.journal.map((item) => (item.id === id ? { ...item, undone: true } : item)),
      // The message that offered the same thing has nothing left to offer.
      toasts: state.toasts.filter((item) => item.action?.deed !== id),
    }));
    save();
    toast('good', say('undone'), tellDeed(deed));
  } catch (error) {
    complain(error);
  }
  for (const page of pages) void load(page.id, local ? 'local' : 'remote');
}

/** Ctrl Z: the last action on this side, since the app was opened. */
export function undoLast(tab: string, side: Side): void {
  const place = placeOf(tab, side);
  const last = get().journal.find(
    (item) => item.place === place && !item.undone && item.at >= started && !quiet.includes(item.what),
  );
  if (!last) toast('good', say('undoNothing'));
  else if (last.undo) void undo(last.id);
  // Undoing the one before instead would be a surprise.
  else toast('bad', say('undoCannot'), tellDeed(last));
}

/** Transfers are told, but the shortcut does not stop on them. */
const quiet: Deed['what'][] = ['sent', 'got', 'packed'];

export const tellDeed = ({ what, values }: Deed) =>
  say(`did_${what}`, { ...values, count: values.count ?? 1 });

/** The rights before a change, to be able to put them back. */
export function rightsBefore(tab: string, paths: { path: string; name: string; kind: Kind }[]): Undo | null {
  const pane = findTab(tab)?.remote;
  if (!pane) return null;
  const modes = new Map(allEntries(pane).map((entry) => [entry.name, entry.mode]));
  const items = paths.map(({ path, name, kind }) => ({ path, kind, mode: modes.get(name) ?? null }));
  if (items.some((item) => item.mode === null)) return null;
  return { do: 'rights', items: items as { path: string; kind: Kind; mode: number }[] };
}
