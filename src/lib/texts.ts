import { allEntries, label, say } from './actions';
import { isFolder, joinPath } from './format';
import { bankOf, type Tab, type Target, type TextSide } from './store';
import type { Side } from './types';

const sideOf = ({ side, tab: _, path }: Target, page: Tab): TextSide => ({
  session: side === 'remote' ? page.id : null,
  path,
  place: side === 'remote' ? label(page.session.profile) : say('thisComputer'),
});

/** The two texts that a selection means: both files, or the one with the same name on the other bank. */
export function textsOf(
  page: Tab,
  side: Side,
  chosen: Target[],
): { before: TextSide; after: TextSide } | null {
  if (chosen.some((item) => isFolder(item.entry))) return null;
  const { tab } = bankOf(page, side);
  if (chosen.length === 2) return { before: sideOf(chosen[0], tab), after: sideOf(chosen[1], tab) };
  if (chosen.length !== 1) return null;
  const [one] = chosen;
  const other = bankOf(page, side === 'local' ? 'remote' : 'local');
  const pane = other.tab[other.side];
  const files = allEntries(pane).filter((entry) => !isFolder(entry));
  // The one selected over there, or else its twin by the name.
  const picked = files.filter((entry) => pane.selected.has(entry.name));
  const twin = picked.length === 1 ? picked[0] : files.find((entry) => entry.name === one.entry.name);
  if (!twin) return null;
  const target = {
    side: other.side,
    tab: other.tab.id,
    entry: twin,
    path: joinPath(other.side, pane.path, twin.name),
  };
  const [mine, theirs] = [sideOf(one, tab), sideOf(target, other.tab)];
  // What is on the server is the older one, as when a file is about to be sent.
  return side === 'local' ? { before: theirs, after: mine } : { before: mine, after: theirs };
}
