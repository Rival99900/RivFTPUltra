import { useText } from '../i18n';
import { transferSelection } from '../lib/actions';
import { formatSize } from '../lib/format';
import { keyText, useBank, useStore, type Tab } from '../lib/store';
import type { Job, Side } from '../lib/types';
import { Icon } from './Icon';

/** What flows between the two banks: the two main actions, and the current when files move. */
export function River({ page }: { page: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const jobs = useStore((state) => state.jobs);
  const running = Object.values(jobs).filter((job) => job.state === 'running');

  const banks = { local: useBank(page, 'local'), remote: useBank(page, 'remote') };

  const goesFrom = (from: Side, job: Job) => {
    if (!page.across)
      return job.session === page.id && job.way === (from === 'local' ? 'upload' : 'download');
    const [source, target] = from === 'local' ? [page.across, page.id] : [page.id, page.across];
    return job.way === 'relay' && job.from === source && job.session === target;
  };

  const flow = (from: Side) => {
    const { tab, side } = banks[from];
    const list = running.filter((job) => goesFrom(from, job));
    const speed = list.reduce((sum, job) => sum + job.speed, 0);
    const text = page.across ? 'copyAcross' : from === 'local' ? 'send' : 'get';
    const help = page.across ? 'copyAcrossHelp' : from === 'local' ? 'sendHelp' : 'getHelp';
    return (
      <>
        <button
          onClick={() => transferSelection(page.id, from)}
          disabled={tab[side].selected.size === 0}
          title={`${t(help)} (${keyText('Ctrl ⏎')})`}
        >
          <Icon name={from === 'local' ? 'right' : 'left'} size={22} />
          {t(text)}
        </button>
        <div
          className={`stream ${from === 'local' ? 'upload' : 'download'}${list.length > 0 ? ' flowing' : ''}`}
        >
          <svg viewBox="0 0 96 26" aria-hidden="true">
            <path d="M-32 7q8-5 16 0t16 0 16 0 16 0 16 0 16 0 16 0 16 0 16 0" />
            <path d="M-32 18q8-5 16 0t16 0 16 0 16 0 16 0 16 0 16 0 16 0 16 0" />
          </svg>
          <span>{list.length > 0 && speed > 0 ? `${formatSize(speed, lang)}/s` : ''}</span>
        </div>
      </>
    );
  };

  return (
    <div className="river">
      <div className="river-actions">
        {flow('local')}
        {flow('remote')}
      </div>
    </div>
  );
}
