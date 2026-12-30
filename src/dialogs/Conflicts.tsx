import { useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { answerConflicts, controlJobs } from '../lib/actions';
import { family } from '../parts/Icon';
import { formatDate, formatSize } from '../lib/format';
import { openDialog, useStore } from '../lib/store';
import type { Job } from '../lib/types';
import { Modal } from './Modal';

/** Asked file by file, or once for all of them. */
export function Conflicts({ jobs }: { jobs: Job[] }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const [all, setAll] = useState(true);
  const job = jobs[0];
  const { existing } = job;
  const ids = all ? jobs.map((item) => item.id) : [job.id];
  const unfinished = existing !== null && existing.size > 0 && existing.size < job.size;
  // Between two servers, one of the paths is not known here.
  const small = job.size < 2e6 && (existing?.size ?? 0) < 2e6;
  const readable = job.way !== 'relay' && small && ['code', 'plain'].includes(family(job.name));
  const answer = (choice: string, text: Key, style = 'soft') => (
    <button type="button" className={style} onClick={() => void answerConflicts(ids, choice)}>
      {t(text)}
    </button>
  );
  const side = (title: Key, size: number, mtime: number | null) => (
    <div>
      <small>{t(title)}</small>
      <strong>{formatSize(size, lang)}</strong>
      <span>{formatDate(mtime, lang)}</span>
    </div>
  );
  return (
    <Modal
      size="medium"
      title={
        jobs.length > 1 && all
          ? t('conflictMany', { count: jobs.length })
          : t('conflictTitle', { name: job.name })
      }
      onClose={() =>
        void controlJobs(
          'cancel',
          jobs.map((item) => item.id),
        )
      }
    >
      <p className="where">{job.way === 'download' ? job.local : job.remote}</p>
      <div className="versus">
        {side('conflictHere', existing?.size ?? 0, existing?.mtime ?? null)}
        {side('conflictNew', job.size, job.mtime)}
      </div>
      {readable && (
        <button
          type="button"
          className="soft"
          onClick={() => {
            const there = { session: job.from ?? job.session, path: job.remote, place: t('conflictServer') };
            const here = { session: null, path: job.local, place: t('thisComputer') };
            const [before, after] = job.way === 'download' ? [here, there] : [there, here];
            openDialog({ kind: 'texts', before, after });
          }}
        >
          {t('texts')}
        </button>
      )}
      {jobs.length > 1 && (
        <label className="check">
          <input type="checkbox" checked={all} onChange={(event) => setAll(event.target.checked)} />
          {t('forAll', { count: jobs.length })}
        </label>
      )}
      <footer className="wrap">
        {answer('skip', 'skip')}
        {answer('rename', 'keepBoth')}
        {answer('newer', 'onlyNewer')}
        {unfinished && answer('resume', 'continueFile')}
        {answer('replace', 'replace', 'main')}
      </footer>
    </Modal>
  );
}
