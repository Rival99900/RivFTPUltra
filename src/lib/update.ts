import { isTauri } from '@tauri-apps/api/core';
import { complain, say, saveSettings, toast } from './actions';
import { call } from './engine';
import { get, openDialog, set, type Update } from './store';
import { newerThan, newsFromChangelog, newsSince, type News, type Release, updateFrom } from './versions';

const RELEASES = 'https://api.github.com/repos/Rival99900/RivFTPUltra/releases?per_page=20';

async function releases(): Promise<Release[]> {
  const answer = await fetch(RELEASES, { headers: { Accept: 'application/vnd.github+json' } });
  if (!answer.ok) throw new Error(answer.statusText);
  return (await answer.json()) as Release[];
}

/** Releases are written in English. The French notes travel in the project itself. */
async function inFrench(news: News[]): Promise<News[]> {
  const url = `https://raw.githubusercontent.com/Rival99900/RivFTPUltra/v${news[0]?.version}/CHANGELOG.fr.md`;
  const answer = await fetch(url).catch(() => null);
  const all = answer?.ok ? newsFromChangelog(await answer.text()) : [];
  return news.map((item) => ({
    ...item,
    notes: all.find(({ version }) => version === item.version)?.notes ?? item.notes,
  }));
}

/** Computers replace themselves, Android installs the APK, and iPhones go through their store. */
export async function checkUpdate(loud = false): Promise<void> {
  try {
    const { version, platform, settings } = get();
    const itself = isTauri() && (await call<boolean>('update.possible').catch(() => false));
    let found: Omit<Update, 'news' | 'state' | 'percent'> | null = null;
    let news: News[] = [];
    if (itself) {
      const update = await call<{ version: string; notes: string } | null>('update.check');
      found = update && { version: update.version, how: 'itself', file: null, sum: null, page: null };
      news = update ? [{ version: update.version, notes: update.notes ?? '', at: null }] : [];
      // Someone who skipped versions sees the news of each one. Without an answer, the last is enough.
      const all = await releases().then(
        (list) => newsSince(list, version),
        () => [],
      );
      if (all.some((item) => item.version === found?.version)) news = all;
    } else {
      const list = await releases();
      const all = newsSince(list, version);
      const last = list.find((release) => release.tag_name === `v${all[0]?.version}`);
      const update = last && updateFrom(last, platform);
      if (update) {
        const how = platform === 'android' && window.RivPhone?.update && update.sum ? 'android' : 'page';
        found = { ...update, how: platform === 'ios' ? 'ios' : how };
        news = all;
      }
    }
    if (found && !newerThan(found.version, version)) found = null;
    if (found && settings.lang === 'fr') news = await inFrench(news);
    set({ update: found && { ...found, news, state: 'ready', percent: 0 } });
    if (!loud) return;
    if (found) openDialog({ kind: 'update' });
    else toast('good', say('upToDate'), say('upToDateHelp', { version }));
  } catch {
    // Being offline is not worth a message at the start.
    if (loud) toast('bad', say('updateFailed'), say('updateFailedHelp'));
  }
}

const change = (patch: Partial<Update>) =>
  set((state) => ({ update: state.update && { ...state.update, ...patch } }));

window.rivUpdate = (step) => {
  if (step === 'ready') change({ state: 'ready', percent: 0 });
  else if (step.startsWith('failed')) {
    change({ state: 'ready', percent: 0 });
    complain({ code: 'update', message: step });
  } else change({ percent: Number(step) });
};

/** Downloads the new version, checks its signature, puts it in place and starts it. */
export async function installUpdate(): Promise<void> {
  const { update } = get();
  if (!update || update.state === 'busy') return;
  if (update.how === 'page') return void call('link.open', { url: update.page }).catch(complain);
  change({ state: 'busy', percent: 0 });
  if (update.how === 'android') return window.RivPhone?.update?.(update.file ?? '', update.sum ?? '');
  try {
    await call('update.install');
  } catch (error) {
    complain(error);
  }
  change({ state: 'ready', percent: 0 });
}

/** The stores that keep the app signed on an iPhone. They open on the new file. */
export const stores = { SideStore: 'sidestore', AltStore: 'altstore', LiveContainer: 'livecontainer' };

export const openStore = (scheme: string) =>
  call('link.open', { url: `${scheme}://install?url=${encodeURIComponent(get().update?.file ?? '')}` }).catch(
    () => toast('bad', say('storeMissing'), say('storeMissingHelp')),
  );

/** After an update, the news of the version that just arrived are shown once. */
export function greet(): void {
  const { version, settings } = get();
  const { seen } = settings;
  if (seen && newerThan(version, seen)) openDialog({ kind: 'news', since: seen });
  if (newerThan(version, seen)) saveSettings({ seen: version });
}
