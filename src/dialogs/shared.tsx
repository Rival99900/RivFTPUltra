import { useRef, useState } from 'react';
import { complain, go, runTask, type Progress } from '../lib/actions';
import { closeDialog, patchPane } from '../lib/store';

/** Runs one long job at a time, and stops it when the window closes. */
export function useTask() {
  const [progress, setProgress] = useState<Progress | null>(null);
  const [busy, setBusy] = useState(false);
  const cancel = useRef(() => {});
  const run = async <T,>(
    name: string,
    args: Record<string, unknown>,
    onProgress?: (progress: Progress) => void,
  ): Promise<T | null> => {
    setBusy(true);
    try {
      return await runTask<T>(
        name,
        args,
        (next) => {
          setProgress(next);
          onProgress?.(next);
        },
        (stop) => (cancel.current = stop),
      );
    } catch (error) {
      complain(error);
      return null;
    } finally {
      setBusy(false);
      setProgress(null);
      cancel.current = () => {};
    }
  };
  const close = () => {
    cancel.current();
    closeDialog();
  };
  return { progress, busy, run, close, stop: () => cancel.current() };
}

/** Closes the window and puts the light on an item of the server. */
export async function show(tab: string, dir: string, name: string): Promise<void> {
  closeDialog();
  await go(tab, 'remote', dir);
  patchPane(tab, 'remote', { selected: new Set([name]), focus: name, hidden: true });
}
