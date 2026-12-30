import { useEffect, useMemo, useRef, useState } from 'react';
import { exactAnswer, explain, useText } from '../i18n';
import type { Key } from '../i18n/en';
import { clearJobs, controlJobs, goFirst, showJob } from '../lib/actions';
import { formatDate, formatDuration, formatSize } from '../lib/format';
import { clearHistory, tellDeed, undo } from '../lib/history';
import { set, useStore, type Then } from '../lib/store';
import { overall } from '../lib/taskbar';
import type { Job, JobState } from '../lib/types';
import { Icon } from './Icon';

const order: Record<JobState, number> = {
  running: 0,
  conflict: 1,
  failed: 2,
  waiting: 3,
  paused: 4,
  cancelled: 5,
  skipped: 6,
  done: 7,
};
const SHOWN = 300;

export function Dock() {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const dock = useStore((state) => state.dock);
  const jobs = useStore((state) => state.jobs);
  const preparing = useStore((state) => state.preparing);
  const journal = useStore((state) => state.journal);
  const list = useMemo(
    () => Object.values(jobs).sort((a, b) => order[a.state] - order[b.state] || b.id - a.id),
    [jobs],
  );
  const ids = (...states: JobState[]) =>
    list.filter((job) => states.includes(job.state)).map((job) => job.id);
  const active = ids('running', 'waiting');
  const stopped = ids('paused', 'failed');
  const over = ids('done', 'skipped', 'cancelled');
  // Nothing to show yet: the room goes to the files.
  const still = (dock === 'transfers' && list.length === 0) || (dock === 'history' && journal.length === 0);
  const now = overall(jobs);
  const mobile = useStore((state) => state.mobile);
  const whenDone = useStore((state) => state.whenDone);
  const tab = (name: 'transfers' | 'activity' | 'history', count?: number) => (
    <button aria-expanded={dock === name} onClick={() => set({ dock: dock === name ? null : name })}>
      {t(name)}
      {count ? <b>{count}</b> : null}
    </button>
  );

  return (
    <section className={`dock${dock ? ' open' : ''}${still ? ' still' : ''}`}>
      <header>
        {tab('transfers', active.length)}
        {tab('history')}
        {tab('activity')}
        {now ? (
          <span className="overall">
            <progress max={1} value={now.share} aria-label={t('transfers')} />
            <span className="cut">
              {t('overall', { count: now.left })}
              {now.speed > 0 && `, ${formatSize(now.speed, lang)}/s`}
              {Number.isFinite(now.seconds) &&
                `, ${t('timeLeft', { time: formatDuration(now.seconds, lang) })}`}
            </span>
          </span>
        ) : (
          <span className="space" />
        )}
        {dock === 'history' && journal.length > 0 && (
          <button className="soft" onClick={clearHistory}>
            {t('historyClear')}
          </button>
        )}
        {dock === 'transfers' && (
          <>
            {active.length > 0 && !mobile && (
              <select
                className={whenDone === 'nothing' ? 'then' : 'then on'}
                aria-label={t('whenDone')}
                title={t('whenDone')}
                value={whenDone}
                onChange={(event) => set({ whenDone: event.target.value as Then })}
              >
                {(['nothing', 'close', 'sleep', 'off'] as const).map((then) => (
                  <option key={then} value={then}>
                    {t(`then_${then}`)}
                  </option>
                ))}
              </select>
            )}
            {active.length > 0 && (
              <button className="soft" onClick={() => void controlJobs('pause', active)}>
                {t('pauseAll')}
              </button>
            )}
            {stopped.length > 0 && (
              <button className="soft" onClick={() => void controlJobs('resume', stopped)}>
                {t(ids('paused').length > 0 ? 'resumeAll' : 'retryAll')}
              </button>
            )}
            {over.length > 0 && (
              <button className="soft" onClick={() => void clearJobs()}>
                {t('clearDone')}
              </button>
            )}
          </>
        )}
      </header>
      {dock === 'transfers' && (
        <div className="jobs">
          {preparing > 0 && <p className="hint">{t('preparing')}</p>}
          {list.length === 0 && preparing === 0 && <p className="hint">{t('noTransfers')}</p>}
          {list.slice(0, SHOWN).map((job) => (
            <JobRow key={job.id} job={job} />
          ))}
        </div>
      )}
      {dock === 'history' && <History />}
      {dock === 'activity' && <Activity />}
    </section>
  );
}

function JobRow({ job }: { job: Job }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const share = job.state === 'done' ? 1 : job.size > 0 ? Math.min(1, job.done / job.size) : 0;
  const left = job.speed > 0 ? (job.size - job.done) / job.speed : Infinity;
  const problem = job.error && explain(lang, job.error.code);
  const button = (
    icon: 'pause' | 'play' | 'close' | 'refresh',
    text: Key,
    action: Parameters<typeof controlJobs>[0],
  ) => (
    <button
      className="round"
      aria-label={`${t(text)} ${job.name}`}
      title={t(text)}
      onClick={() => void controlJobs(action, [job.id])}
    >
      <Icon name={icon} size={16} />
    </button>
  );
  return (
    <div className={`job ${job.state}`}>
      <Icon name={job.way === 'download' ? 'left' : 'right'} />
      <span className="job-name">
        <span className="cut" title={job.way === 'download' ? job.local : job.remote}>
          {job.name}
        </span>
        {problem && (
          <small title={job.error ? exactAnswer(lang, job.error.message) : undefined}>
            {problem.title}. {problem.help}
          </small>
        )}
        {job.announced !== null && job.state === 'done' && (
          <small>{t('announced', { size: formatSize(job.announced, lang) })}</small>
        )}
      </span>
      <progress max={1} value={share} aria-label={job.name} />
      <span className="job-size">
        {job.state === 'running' || job.state === 'paused'
          ? `${formatSize(job.done, lang)} / ${formatSize(job.size, lang)}`
          : formatSize(job.size, lang)}
      </span>
      <span className="job-state">
        {job.state === 'running' && Number.isFinite(left)
          ? t('timeLeft', { time: formatDuration(left, lang) })
          : t(job.verified ? 'identical' : `state_${job.state}`)}
        {job.verified && <Icon name="shield" size={16} />}
      </span>
      <span className="job-buttons">
        {(job.state === 'done' || job.state === 'skipped') && (
          <button
            className="round"
            aria-label={`${t('showPlace')} ${job.name}`}
            title={t('showPlace')}
            onClick={() => void showJob(job)}
          >
            <Icon name="folder" size={16} />
          </button>
        )}
        {job.state === 'waiting' && (
          <button
            className="round"
            aria-label={`${t('goFirst')} ${job.name}`}
            title={t('goFirst')}
            onClick={() => void goFirst([job.id])}
          >
            <Icon name="first" size={16} />
          </button>
        )}
        {(job.state === 'running' || job.state === 'waiting') && button('pause', 'pause', 'pause')}
        {job.state === 'paused' && button('play', 'resume', 'resume')}
        {(job.state === 'failed' || job.state === 'cancelled') && button('refresh', 'retry', 'resume')}
        {['running', 'waiting', 'paused', 'conflict'].includes(job.state) &&
          button('close', 'stop', 'cancel')}
      </span>
    </div>
  );
}

/** What was done, the most recent first, with a way back when there is one. */
function History() {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const journal = useStore((state) => state.journal);
  return (
    <div className="jobs">
      {journal.length === 0 && <p className="hint">{t('historyNone')}</p>}
      {journal.map((deed) => (
        <div className={deed.undone ? 'deed undone' : 'deed'} key={deed.id}>
          <time>{formatDate(deed.at, lang)}</time>
          <span className="cut" title={tellDeed(deed)}>
            {tellDeed(deed)}
          </span>
          <small className="cut">{deed.server || t('thisComputer')}</small>
          {deed.undone ? (
            <small>{t('undone')}</small>
          ) : (
            deed.undo && (
              <button className="soft" onClick={() => void undo(deed.id)}>
                {t('undo')}
              </button>
            )
          )}
        </div>
      ))}
    </div>
  );
}

function Activity() {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const log = useStore((state) => state.log);
  const active = useStore((state) => state.active);
  const box = useRef<HTMLDivElement>(null);
  const [stick, setStick] = useState(true);
  const lines = useMemo(() => log.filter((line) => line.session === active).slice(-400), [log, active]);

  useEffect(() => {
    if (stick) box.current?.scrollTo({ top: box.current.scrollHeight });
  }, [lines, stick]);

  return (
    <div
      className="activity"
      ref={box}
      onScroll={({ currentTarget: at }) => setStick(at.scrollHeight - at.scrollTop - at.clientHeight < 30)}
    >
      {lines.length === 0 && <p className="hint">{t('noActivity')}</p>}
      {lines.map((line, index) => (
        <div key={index} className={line.way}>
          <time>{new Date(line.at * 1000).toLocaleTimeString(lang)}</time>
          <span>{line.text}</span>
        </div>
      ))}
    </div>
  );
}
