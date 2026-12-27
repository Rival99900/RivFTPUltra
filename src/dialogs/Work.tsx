import { useEffect, useRef, useState } from 'react';
import { useText } from '../i18n';
import { complain, runTask, type Progress } from '../lib/actions';
import { closeDialog, useStore, type Dialog } from '../lib/store';
import { formatSize } from '../lib/format';
import { Modal } from './Modal';

/** One long job that has a beginning and an end. Closing the window stops it. */
export function Work({ dialog }: { dialog: Extract<Dialog, { kind: 'work' }> }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const [progress, setProgress] = useState<(Progress & { name?: string }) | null>(null);
  const stop = useRef(() => {});
  useEffect(() => {
    runTask(dialog.name, dialog.args, setProgress, (cancel) => (stop.current = cancel))
      .then((result) => {
        closeDialog();
        dialog.done(result);
      })
      .catch((error) => {
        closeDialog();
        complain(error);
      });
  }, [dialog]);
  // This computer opens its own ZIP files in a moment, and nothing stops it halfway.
  const task = dialog.name.startsWith('task.');
  const { at = 0, of } = progress ?? {};
  // A ZIP that is being made counts bytes, one that opens counts files.
  const amount = (value: number) =>
    dialog.name === 'task.pack' ? formatSize(value, lang) : value.toLocaleString(lang);
  return (
    <Modal title={dialog.title} onClose={() => stop.current()}>
      <progress max={of || 1} value={of ? Number(at) : undefined} aria-label={dialog.title} />
      <p className="hint" role="status">
        {of ? t('workAt', { at: amount(Number(at)), of: amount(of) }) : t('preparing')}
      </p>
      <p className="hint cut">{progress?.name}</p>
      {task && (
        <footer>
          <button type="button" className="soft" onClick={() => stop.current()}>
            {t('cancel')}
          </button>
        </footer>
      )}
    </Modal>
  );
}
