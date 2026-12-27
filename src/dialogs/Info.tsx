import { useEffect, useRef, useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { complain, copyPath, runTask, titleOf } from '../lib/actions';
import { call } from '../lib/engine';
import { formatDate, formatMode, formatSize, isFolder, parentPath } from '../lib/format';
import { closeDialog, useStore, type Target } from '../lib/store';
import type { Weight } from '../lib/types';
import { aboutName } from '../lib/about';
import { noteOf, writeNote } from '../lib/notes';
import { FileIcon, Icon } from '../parts/Icon';
import { Modal } from './Modal';

/** Everything known about one item, or about several of them together. */
export function Info({ targets }: { targets: Target[] }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const titles = useStore((state) => state.titles);
  const [weight, setWeight] = useState<Partial<Weight> | null>(null);
  const [weighing, setWeighing] = useState(false);
  const [hash, setHash] = useState<string | null>(null);
  const [share, setShare] = useState<number | null>(null);
  const [note, setNote] = useState(() => noteOf(targets[0]));
  const cancel = useRef(() => {});
  const [{ side, tab, path, entry }] = targets;
  const one = targets.length === 1;
  const remote = side === 'remote';
  const folders = targets.some((target) => isFolder(target.entry));

  useEffect(() => {
    const list = targets.map((target) => ({ path: target.path, kind: target.entry.kind }));
    const paths = targets.map((target) => target.path);
    let here = true;
    const weigh = remote
      ? runTask<Weight>(
          'task.measure',
          { session: tab, path, targets: list },
          (step) => here && setWeight(step as Partial<Weight>),
          (stop) => (cancel.current = stop),
        )
      : call<Weight>('local.measure', { paths });
    setWeighing(true);
    weigh
      .then((all) => here && setWeight(all), complain)
      .finally(() => {
        if (here) setWeighing(false);
      });
    return () => {
      here = false;
      cancel.current();
    };
  }, [remote, side, tab, path, targets]);

  const compute = async () => {
    setShare(0);
    try {
      setHash(
        remote
          ? await runTask<string>(
              'task.fingerprint',
              { session: tab, path },
              ({ at, of }) => of && setShare(Number(at) / of),
              (stop) => (cancel.current = stop),
            )
          : await call<string>('local.fingerprint', { path }),
      );
    } catch (error) {
      complain(error);
    }
    setShare(null);
  };

  const gameOf = (target: Target) => titleOf(titles, parentPath(side, target.path) ?? '/', target.entry.name);
  const title = one ? gameOf(targets[0]) : undefined;
  const listed = [...targets].sort((a, b) =>
    a.entry.name.localeCompare(b.entry.name, lang, { numeric: true }),
  );
  const owner = [entry.owner, entry.group].filter(Boolean).join(' / ');
  const size = weight?.size === undefined ? '' : formatSize(weight.size, lang);
  const row = (name: Key, value: React.ReactNode) =>
    value ? (
      <>
        <dt>{t(name)}</dt>
        <dd>{value}</dd>
      </>
    ) : null;

  const about = one ? aboutName(entry.name, isFolder(entry)) : null;
  return (
    <Modal title={one ? entry.name : t('items', { count: targets.length })} size="medium">
      {about && (
        <div className={`about ${about.advice}`}>
          <Icon name="question" size={22} />
          <p>
            {t(about.text)}
            <strong>{t(`advice_${about.advice}`)}</strong>
          </p>
        </div>
      )}
      <dl className="facts about-item">
        {row('game', title)}
        {one &&
          row(
            'path',
            <span className="with-button">
              <code>{path}</code>
              <button
                type="button"
                className="round"
                aria-label={t('copyPath')}
                title={t('copyPath')}
                onClick={() => void copyPath(path)}
              >
                <Icon name="copy" size={16} />
              </button>
            </span>,
          )}
        {row(
          'size',
          <span className={weighing ? 'busy' : undefined}>
            {size}
            {weight?.size !== undefined && weight.size >= 1024 && (
              <small>{t('bytes', { count: weight.size.toLocaleString(lang) })}</small>
            )}
          </span>,
        )}
        {(folders || !one) &&
          weight?.files !== undefined &&
          row(
            'contents',
            [
              t('fileCount', { count: weight.files }),
              ...(weight.folders ? [t('folderCount', { count: weight.folders })] : []),
              ...(weight.hidden ? [t('hiddenCount', { count: weight.hidden })] : []),
            ].join(', '),
          )}
        {one && row('modified', formatDate(entry.mtime, lang))}
        {one &&
          entry.mode !== null &&
          row(
            'rights',
            <>
              <span className="letters">{formatMode(entry.mode)}</span>{' '}
              <small>{entry.mode.toString(8).padStart(3, '0')}</small>
            </>,
          )}
        {one && row('owner', owner)}
        {one && row('leadsTo', entry.target)}
        {one && entry.hidden && row('whyHidden', t(`explain_${entry.hidden}` as Key))}
        {one &&
          entry.kind === 'file' &&
          row(
            'sha256',
            hash ? (
              <span className="with-button">
                <code>{hash}</code>
                <button
                  type="button"
                  className="round"
                  aria-label={t('copy')}
                  title={t('copy')}
                  onClick={() => void copyPath(hash)}
                >
                  <Icon name="copy" size={16} />
                </button>
              </span>
            ) : share === null ? (
              <button type="button" className="soft" onClick={() => void compute()}>
                {t('compute')}
              </button>
            ) : (
              <progress max={1} value={share || undefined} aria-label={t('compute')} />
            ),
          )}
      </dl>
      {one && (
        <label>
          {t('note')}
          <input
            value={note}
            maxLength={500}
            placeholder={t('noteCard')}
            onChange={(event) => {
              setNote(event.target.value);
              writeNote(targets[0], event.target.value.trim());
            }}
          />
        </label>
      )}
      {weight?.closed ? <p className="hint">{t('closedFolders', { count: weight.closed })}</p> : null}
      {!one && (
        <ul className="info-list">
          {listed.slice(0, 100).map((target) => (
            <li key={target.path}>
              <FileIcon entry={target.entry} />
              <span className="cut">{target.entry.name}</span>
              <span className="cut title">{gameOf(target)}</span>
            </li>
          ))}
        </ul>
      )}
      <footer>
        <button type="button" className="main" onClick={closeDialog}>
          {t('close')}
        </button>
      </footer>
    </Modal>
  );
}
