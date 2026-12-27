import { complain, say } from './actions';
import { call } from './engine';
import { findTab, get, openDialog, serverKey, set, type Target } from './store';
import type { Side } from './types';

/** The notes of a server, or of this computer, by the path of the file. */
export type Notes = Record<string, string>;

export const notesKey = (tab: string, side: Side): string => {
  const page = findTab(tab);
  return side === 'local' || !page ? 'here' : serverKey(page.session.profile);
};

let saving: ReturnType<typeof setTimeout> | undefined;

function keep(place: string, change: (notes: Notes) => Notes): void {
  set((state) => ({ notes: { ...state.notes, [place]: change(state.notes[place] ?? {}) } }));
  clearTimeout(saving);
  saving = setTimeout(
    () => void call('memo.save', { name: 'notes', value: get().notes }).catch(complain),
    400,
  );
}

export const noteOf = ({ tab, side, path }: Target) => get().notes[notesKey(tab, side)]?.[path] ?? '';

export const writeNote = ({ tab, side, path }: Target, text: string) =>
  keep(notesKey(tab, side), ({ [path]: _, ...others }) => (text ? { ...others, [path]: text } : others));

export const askNote = (target: Target) =>
  openDialog({
    kind: 'ask',
    title: say('noteTitle', { name: target.entry.name }),
    help: say('noteHelp'),
    label: say('note'),
    value: noteOf(target),
    optional: true,
    confirm: say('saveFile'),
    done: (text) => writeNote(target, text),
  });

/** A note stays on its file when the file moves, and on what a folder holds too. */
export function notesFollow(tab: string, side: Side, moves: { from: string; to: string }[]): void {
  const place = notesKey(tab, side);
  const notes = get().notes[place];
  if (!notes) return;
  const next = (path: string) => {
    for (const { from, to } of moves)
      if (path === from || path.startsWith(`${from}/`) || path.startsWith(`${from}\\`))
        return to + path.slice(from.length);
    return path;
  };
  if (!Object.keys(notes).some((path) => next(path) !== path)) return;
  keep(place, () => Object.fromEntries(Object.entries(notes).map(([path, text]) => [next(path), text])));
}
