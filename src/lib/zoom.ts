import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { saveSettings } from './actions';
import { get } from './store';

export const ZOOMS = [80, 90, 100, 110, 125, 150, 175] as const;

/** The size of everything on screen. The window does it itself, so that nothing is drawn blurry. */
export function applyZoom(percent: number): void {
  if (isTauri())
    getCurrentWebview()
      .setZoom(percent / 100)
      .catch(() => {});
  else document.documentElement.style.setProperty('zoom', String(percent / 100));
}

/** One step larger or smaller, or back to the usual size. */
export function stepZoom(step: -1 | 0 | 1): void {
  const { zoom } = get().settings;
  const near = ZOOMS.reduce(
    (best, size, index) => (Math.abs(size - zoom) < Math.abs(ZOOMS[best] - zoom) ? index : best),
    0,
  );
  const next = step === 0 ? 100 : ZOOMS[Math.min(ZOOMS.length - 1, Math.max(0, near + step))];
  saveSettings({ zoom: next });
}
