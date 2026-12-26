import { move, say, targets, transferSelection } from './actions';
import { findTab, set } from './store';
import type { Side } from './types';

/**
 * Dragging is done by hand: inside the app, the system's own drag and drop only reports files
 * that come from other programs.
 */
export function beginDrag(start: PointerEvent, tab: string, side: Side): void {
  let ghost: HTMLElement | null = null;
  let over: Element | null = null;

  const mark = (next: Element | null) => {
    if (next === over) return;
    over?.classList.remove('drop');
    next?.classList.add('drop');
    over = next;
  };

  const onMove = (event: PointerEvent) => {
    if (!ghost) {
      if (Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY) < 6) return;
      const items = targets(tab, side);
      ghost = document.createElement('div');
      ghost.className = 'ghost';
      ghost.textContent = items.length === 1 ? items[0].entry.name : say('items', { count: items.length });
      document.body.append(ghost);
      document.body.classList.add('dragging');
    }
    ghost.style.translate = `${event.clientX + 14}px ${event.clientY + 10}px`;
    mark(findDrop(event.clientX, event.clientY, tab, side));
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
    const drop = ghost && findDrop(event.clientX, event.clientY, tab, side);
    if (ghost) window.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', swallow, { capture: true }));
    stop();
    if (!drop) return;
    const to = drop.getAttribute('data-drop') as Side;
    const folder = drop.getAttribute('data-folder') ?? undefined;
    if (to !== side) transferSelection(tab, side, folder);
    else if (folder) void move(targets(tab, side), side, folder);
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

/** The folder or the side under the pointer, when dropping there makes sense. */
function findDrop(x: number, y: number, tab: string, from: Side): Element | null {
  const spot = document.elementFromPoint(x, y)?.closest('[data-drop]') ?? null;
  if (!spot) return null;
  const folder = spot.getAttribute('data-folder');
  if (spot.getAttribute('data-drop') !== from) return spot;
  // Inside the same side: only onto a folder that is not itself being moved.
  if (!folder) return null;
  const moving = targets(tab, from).some((item) => item.path === folder);
  return moving || !findTab(tab) ? null : spot;
}
