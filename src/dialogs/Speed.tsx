import { useState } from 'react';
import { useText } from '../i18n';
import { formatDuration, formatSize } from '../lib/format';
import { useStore, type Tab } from '../lib/store';
import { Icon } from '../parts/Icon';
import { Modal } from './Modal';
import { useTask } from './shared';

interface Speed {
  up: number;
  down: number;
  ping: number;
}

const GIGABYTE = 1024 ** 3;

/** What this server can really do, and what that means for a large file. */
export function SpeedDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const limit = useStore((state) => state.settings.speedLimit);
  const { progress, busy, run, close } = useTask();
  const [result, setResult] = useState<Speed | null>(null);
  const { path } = tab.remote;
  const step = (progress as { step?: 'up' | 'down' } | null)?.step ?? 'up';

  const side = (way: 'up' | 'down') => {
    const speed = result?.[way] ?? 0;
    const now = busy && step === way;
    return (
      <div className={now ? 'gauge busy' : 'gauge'}>
        <Icon name={way === 'up' ? 'right' : 'left'} size={22} />
        <small>{t(way === 'up' ? 'speedUp' : 'speedDown')}</small>
        <strong>{speed > 0 ? `${formatSize(speed, lang)}/s` : now ? '…' : '–'}</strong>
        <span>
          {speed > 0 && t('speedGigabyte', { time: formatDuration(Math.max(1, GIGABYTE / speed), lang) })}
        </span>
      </div>
    );
  };

  return (
    <Modal
      title={t('speed')}
      size="medium"
      onClose={close}
      onSubmit={() =>
        !busy &&
        void run<Speed>('task.speed', { session: tab.id, path }).then((found) => found && setResult(found))
      }
    >
      <p>{t('speedIntro', { path })}</p>
      <div className="gauges">
        {side('up')}
        {side('down')}
      </div>
      <p className="hint">
        {result && t(result.ping > 150 ? 'speedFar' : 'speedNear', { ms: Math.max(1, result.ping) })}
        {result && limit > 0 && ` ${t('speedLimited')}`}
      </p>
      <footer>
        <button className="main" disabled={busy}>
          {t(result ? 'speedAgain' : 'speedRun')}
        </button>
      </footer>
    </Modal>
  );
}
