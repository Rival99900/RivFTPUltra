import { getCurrentWindow } from '@tauri-apps/api/window';
import { isTauri } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import { useText } from '../i18n';
import { attempt } from '../lib/actions';
import { call } from '../lib/engine';
import { closeDialog, get, set, useStore, type Then } from '../lib/store';
import { Modal } from './Modal';

const WAIT = 30;

const act = (then: Then) =>
  attempt(async () => {
    if (then === 'sleep' || then === 'off') await call('system.power', { what: then });
    else if (isTauri()) await getCurrentWindow().close();
  });

/** The transfers are over. Someone who came back in the meantime can still say no. */
export function Finished({ failed }: { failed: number }) {
  const t = useText();
  const then = useStore((state) => state.whenDone);
  const [left, setLeft] = useState(WAIT);

  const leave = () => {
    set({ whenDone: 'nothing' });
    closeDialog();
  };
  const now = () => {
    leave();
    void act(then);
  };

  useEffect(() => {
    // A new transfer started: it is too early.
    if (Object.values(get().jobs).some((job) => ['running', 'waiting'].includes(job.state))) {
      closeDialog();
      return;
    }
    if (left === 0) return now();
    const timer = setTimeout(() => setLeft(left - 1), 1000);
    return () => clearTimeout(timer);
  }, [left]);

  return (
    <Modal title={t('finished')} size="medium" onClose={leave} onSubmit={now}>
      <p aria-live="polite">{t(`finished_${then}`, { count: left })}</p>
      <progress max={WAIT} value={WAIT - left} aria-hidden="true" />
      {failed > 0 && <p className="hint bad">{t('finishedFailed', { count: failed })}</p>}
      <footer>
        {/* Someone who presses Enter without looking must not turn their computer off. */}
        <button type="button" className="soft" data-focus onClick={leave}>
          {t('finishedStay')}
        </button>
        <button className="main">{t('finishedNow')}</button>
      </footer>
    </Modal>
  );
}
