import { goUp } from './actions';
import { bankOf, findTab, get, set } from './store';
import { parentPath } from './format';

/** What the Android activity gives to the page. See `MainActivity.kt`. */
interface Phone {
  filesAllowed(): boolean;
  allowFiles(): void;
  keepAwake(on: boolean): void;
  /** Downloads an APK, checks its SHA-256, then opens the installer. */
  update?(address: string, sum: string): void;
}

declare global {
  interface Window {
    RivPhone?: Phone;
    rivBack?: () => boolean;
    /** Called when the person comes back from the settings of the phone. */
    rivResume?: () => void;
    /** News of the update: a percentage, `ready`, or `failed` and the reason. */
    rivUpdate?: (step: string) => void;
  }
}

export const mustAllowFiles = () => window.RivPhone?.filesAllowed() === false;
export const allowFiles = () => window.RivPhone?.allowFiles();

let lock: WakeLockSentinel | null = null;

/** A phone that falls asleep cuts its connections: the screen stays on while files move. */
export async function keepAwake(on: boolean): Promise<void> {
  if (window.RivPhone) return window.RivPhone.keepAwake(on);
  if (!on) {
    await lock?.release();
    lock = null;
    return;
  }
  lock ??= (await navigator.wakeLock?.request('screen').catch(() => null)) ?? null;
}

/** The back gesture of the phone. False when there is nothing left to go back from. */
export function goBack(): boolean {
  const { menu, dialogs, active, side } = get();
  if (menu) {
    set({ menu: null });
    return true;
  }
  if (dialogs.length > 0) {
    // Through the dialog itself, so an editor can ask about its changes.
    const top = [...document.querySelectorAll('dialog[open]')].at(-1);
    top?.dispatchEvent(new Event('cancel', { cancelable: true }));
    return true;
  }
  const page = findTab(active);
  if (!page) return false;
  const { tab, side: bank } = bankOf(page, side);
  if (tab[bank].selected.size > 0) {
    set((state) => ({
      tabs: state.tabs.map((item) =>
        item.id === tab.id ? { ...item, [bank]: { ...item[bank], selected: new Set() } } : item,
      ),
    }));
  } else if (parentPath(bank, tab[bank].path)) goUp(tab.id, bank);
  else set({ active: 'home' });
  return true;
}
