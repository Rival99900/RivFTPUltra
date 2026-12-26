import { useText } from '../i18n';
import { transferSelection } from '../lib/actions';
import { formatSize } from '../lib/format';
import { useStore, type Tab } from '../lib/store';
import type { Job } from '../lib/types';
import { Icon } from './Icon';

/** What flows between the two banks: the two main actions, and the current when files move. */
export function River({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const jobs = useStore((state) => state.jobs);
  const running = Object.values(jobs).filter((job) => job.session === tab.id && job.state === 'running');

  const stream = (way: Job['way']) => {
    const list = running.filter((job) => job.way === way);
    const speed = list.reduce((sum, job) => sum + job.speed, 0);
    return (
      <div className={`stream ${way}${list.length > 0 ? ' flowing' : ''}`}>
        <svg viewBox="0 0 96 26" aria-hidden="true">
          <path d="M-32 7q8-5 16 0t16 0 16 0 16 0 16 0 16 0 16 0 16 0 16 0" />
          <path d="M-32 18q8-5 16 0t16 0 16 0 16 0 16 0 16 0 16 0 16 0 16 0" />
        </svg>
        <span>{list.length > 0 && speed > 0 ? `${formatSize(speed, lang)}/s` : ''}</span>
      </div>
    );
  };

  return (
    <div className="river">
      <div className="river-actions">
        <button
          onClick={() => transferSelection(tab.id, 'local')}
          disabled={tab.local.selected.size === 0}
          title={`${t('sendHelp')} (Ctrl ⏎)`}
        >
          <Icon name="right" size={22} />
          {t('send')}
        </button>
        {stream('upload')}
        <button
          onClick={() => transferSelection(tab.id, 'remote')}
          disabled={tab.remote.selected.size === 0}
          title={`${t('getHelp')} (Ctrl ⏎)`}
        >
          <Icon name="left" size={22} />
          {t('get')}
        </button>
        {stream('download')}
      </div>
    </div>
  );
}
