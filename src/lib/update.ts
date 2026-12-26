import { say, toast, attempt } from './actions';
import { call } from './engine';
import { get, set } from './store';

interface Found {
  version: string;
  notes: string;
  /** False when this copy cannot replace itself: the page of the release opens instead. */
  install: boolean;
}

/** Asks GitHub for a newer version. The development bridge has nothing to update. */
export async function checkUpdate(loud = false): Promise<void> {
  try {
    const update = await call<Found | null>('update.check');
    set({ update });
    if (loud && !update) toast('good', say('upToDate'));
  } catch {
    // Being offline is not worth a message at the start.
    if (loud) toast('bad', say('updateFailed'), say('updateFailedHelp'));
  }
}

export const installUpdate = () =>
  attempt(async () => {
    const { update } = get();
    if (!update) return;
    if (update.install) toast('good', say('updating', { version: update.version }), say('updatingHelp'));
    await call('update.install');
  });
