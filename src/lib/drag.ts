import { move, say, targets, transferSelection } from './actions';
import { bankOf, findTab, set } from './store';
import type { Side } from './types';

/**
 * Dragging is done by hand: inside the app, the system's own drag and drop only reports files
 * that come from other programs.
 */
export function beginDrag(start: PointerEvent, id: string, from: Side): void {
  let ghost: HTMLElement | null = null;
  let over: Element | null = null;

  const items = () => {
    const page = findTab(id);
    if (!page) return [];
    const { tab, side } = bankOf(page, from);
    return targets(tab.id, side);
  };

  const mark = (next: Element | null) => {
    if (next === over) return;
    over?.classList.remove('drop');
    next?.classList.add('drop');
    over = next;
  };

  /** The folder or the bank under the pointer, when dropping there makes sense. */
  const findDrop = ({ clientX, clientY }: PointerEvent): Element | null => {
    const spot = document.elementFromPoint(clientX, clientY)?.closest('[data-bank]') ?? null;
    if (!spot || spot.getAttribute('data-bank') !== from) return spot;
    // Inside the same bank: only onto a folder that is not itself being moved.
    const folder = spot.getAttribute('data-folder');
    return folder && !items().some((item) => item.path === folder) ? spot : null;
  };

  const onMove = (event: PointerEvent) => {
    if (!ghost) {
      if (Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY) < 6) return;
      const list = items();
      if (list.length === 0) return;
      ghost = document.createElement('div');
      ghost.className = 'ghost';
      ghost.textContent = list.length === 1 ? list[0].entry.name : say('items', { count: list.length });
      document.body.append(ghost);
      document.body.classList.add('dragging');
    }
    ghost.style.translate = `${event.clientX + 14}px ${event.clientY + 10}px`;
    mark(findDrop(event));
  };

  const stop = () => {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', stop);
    window.removeEventListener('keydown', onKey);
    ghost?.remove();
    document.body.classList.remove('dragging');
    mark(null);
  };

  const onUp = (event: PointerEvent) => {
    const drop = ghost && findDrop(event);
    if (ghost) window.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', swallow, { capture: true }));
    stop();
    if (!drop) return;
    const to = drop.getAttribute('data-bank') as Side;
    const folder = drop.getAttribute('data-folder') ?? undefined;
    const list = items();
    if (to !== from) transferSelection(id, from, folder);
    else if (folder && list.length > 0) void move(list, list[0].side, folder);
    set({ side: to });
  };

  const onKey = (event: KeyboardEvent) => event.key === 'Escape' && stop();

  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
  window.addEventListener('pointercancel', stop);
  window.addEventListener('keydown', onKey);
}

/** The click that ends a drag must not change the selection. */
const swallow = (event: Event) => event.stopPropagation();
