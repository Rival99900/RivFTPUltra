import { isTauri } from '@tauri-apps/api/core';
import { attempt, say, toast } from './actions';
import { call } from './engine';
import { get, openDialog, set } from './store';
import { newerThan, type Release, updateFrom } from './versions';

const LATEST = 'https://api.github.com/repos/Rival99900/RivFTPUltra/releases/latest';

/** Installed copies replace themselves. The others only learn that a new version exists. */
export async function checkUpdate(loud = false): Promise<void> {
  try {
    const { version, platform } = get();
    let update = null;
    if (isTauri() && (await call<boolean>('update.possible').catch(() => false))) {
      const found = await call<{ version: string; notes: string } | null>('update.check');
      update = found && { ...found, page: null };
    } else {
      const answer = await fetch(LATEST, { headers: { Accept: 'application/vnd.github+json' } });
      if (!answer.ok) throw new Error(answer.statusText);
      update = updateFrom((await answer.json()) as Release, platform);
    }
    if (update && !newerThan(update.version, version)) update = null;
    set({ update: update && { ...update, percent: null } });
    if (loud && !update) toast('good', say('upToDate'));
  } catch {
    // Being offline is not worth a message at the start.
    if (loud) toast('bad', say('updateFailed'), say('updateFailedHelp'));
  }
}

export function installUpdate(): void {
  const { update, jobs } = get();
  if (!update || update.percent !== null) return;
  if (update.page) return void attempt(async () => void (await call('link.open', { url: update.page })));
  const install = () =>
    void attempt(async () => {
      toast('good', say('updating', { version: update.version }), say('updatingHelp'));
      set({ update: { ...update, percent: 0 } });
      try {
        await call('update.install');
      } finally {
        set({ update });
      }
    });
  const busy = Object.values(jobs).some((job) => ['running', 'waiting'].includes(job.state));
  if (!busy) return install();
  openDialog({
    kind: 'confirm',
    title: say('updateBusy'),
    help: say('updateBusyHelp'),
    confirm: say('updateTo', { version: update.version }),
    done: install,
  });
}
