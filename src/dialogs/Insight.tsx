import { useEffect, useRef, useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { attempt, remove, runTask, say, toast } from '../lib/actions';
import { call } from '../lib/engine';
import { baseName, formatDate, formatSize, isFolder, joinPath, parentPath } from '../lib/format';
import { closeDialog, useStore, type Tab, type Target } from '../lib/store';
import type { Entry, Kind, Photo } from '../lib/types';
import { FileIcon, Icon } from '../parts/Icon';
import { Modal } from './Modal';
import { show, useTask } from './shared';

const DAY = 86_400;

/** Enough of an item to draw it, or to delete it. */
const entryOf = (path: string, kind: Kind, size: number, mtime: number | null): Entry => ({
  name: baseName(path),
  kind,
  size,
  mtime,
  precise: false,
  mode: null,
  owner: null,
  group: null,
  target: null,
  hidden: null,
});

/** One item found somewhere on the server. A click goes there. */
function Found({ tab, dir, entry, note }: { tab: string; dir: string; entry: Entry; note: string }) {
  return (
    <button type="button" className="result" onClick={() => void show(tab, dir, entry.name)}>
      <FileIcon entry={entry} />
      <span className={entry.hidden ? 'cut lit' : 'cut'}>{entry.name}</span>
      <span className="cut where">{dir}</span>
      <span>{note}</span>
    </button>
  );
}

interface Change {
  path: string;
  kind: Kind;
  size: number;
  mtime: number | null;
  before?: { size: number };
}

interface Changes {
  added: Change[];
  changed: Change[];
  gone: Change[];
  counts: Record<'added' | 'changed' | 'gone' | 'same', number>;
}

/** A folder is remembered, and compared later with itself. */
export function ChangesDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { progress, busy, run, close } = useTask();
  const [photos, setPhotos] = useState<Photo[] | null>(null);
  const [found, setFound] = useState<{ photo: Photo; changes: Changes } | null>(null);
  const { path } = tab.remote;
  const list = () => void attempt(async () => setPhotos(await call('photo.list', { session: tab.id })));
  useEffect(list, [tab.id]);

  const take = async () => {
    if (!(await run('task.photo', { session: tab.id, path }))) return;
    toast('good', t('photoTaken'), undefined, path);
    setFound(null);
    list();
  };
  const compare = async (photo: Photo) => {
    const changes = await run<Changes>('task.changes', { session: tab.id, path: photo.path, id: photo.id });
    if (changes) setFound({ photo, changes });
  };
  const forget = (photo: Photo) =>
    void attempt(async () => {
      await call('photo.delete', { session: tab.id, id: photo.id });
      if (found?.photo.id === photo.id) setFound(null);
      list();
    });
  const nothing = found && ['added', 'changed', 'gone'].every((key) => !found.changes.counts[key as 'added']);
  return (
    <Modal title={t('changes')} size="sheet" onClose={close} onSubmit={() => void take()}>
      <div className="line wrap">
        <div className="where">
          <p>{t('changesIntro')}</p>
          <p className="cut">{path}</p>
        </div>
        <button className="main" disabled={busy}>
          {t('photoTake')}
        </button>
      </div>
      {busy && <Working text={t('searching', { count: progress?.folders ?? 0 })} />}
      {photos?.length === 0 && !busy && <p className="hint">{t('photoNone')}</p>}
      <ul className="cards">
        {photos?.map((photo) => (
          <li key={photo.id} aria-current={found?.photo.id === photo.id}>
            <Icon name="camera" size={20} />
            <span className="server-text">
              <strong>{photo.path}</strong>
              <small>
                {formatDate(photo.at, lang)}, {t('fileCount', { count: photo.files })}
              </small>
            </span>
            <button type="button" className="soft" disabled={busy} onClick={() => void compare(photo)}>
              {t('photoCompare')}
            </button>
            <button
              type="button"
              className="round"
              aria-label={`${t('photoForget')} ${photo.path}`}
              title={t('photoForget')}
              onClick={() => forget(photo)}
            >
              <Icon name="close" size={16} />
            </button>
          </li>
        ))}
      </ul>
      {found && nothing && (
        <p className="verdict good">
          <Icon name="check" />
          {t('photoSame', { date: formatDate(found.photo.at, lang) })}
        </p>
      )}
      {found && !nothing && (
        <div className="results">
          {(['added', 'changed', 'gone'] as const).map((key) => {
            const items = found.changes[key];
            return (
              items.length > 0 && (
                <section key={key}>
                  <h3 className={`change ${key}`}>
                    {t(`changes_${key}`)} ({found.changes.counts[key]})
                  </h3>
                  {items.map((item) => {
                    const entry = entryOf(item.path, item.kind, item.size, item.mtime);
                    const size = (value: number) => (isFolder(entry) ? '' : formatSize(value, lang));
                    const note =
                      item.before && item.before.size !== item.size
                        ? t('sizeChange', { before: size(item.before.size), after: size(item.size) })
                        : size(item.size);
                    const dir = parentPath('remote', item.path) ?? '/';
                    return key === 'gone' ? (
                      <div className="result still" key={item.path}>
                        <FileIcon entry={entry} />
                        <s className="cut">{entry.name}</s>
                        <span className="cut where">{dir}</span>
                        <span>{note}</span>
                      </div>
                    ) : (
                      <Found key={item.path} tab={tab.id} dir={dir} entry={entry} note={note} />
                    );
                  })}
                </section>
              )
            );
          })}
        </div>
      )}
    </Modal>
  );
}

const Working = ({ text, share }: { text: string; share?: number }) => (
  <div className="working" role="status">
    <progress max={1} value={share} aria-label={text} />
    <span className="hint">{text}</span>
  </div>
);

interface Recent {
  items: { dir: string; entry: Entry }[];
  count: number;
  folders: number;
  closed: number;
}

export function RecentDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { progress, busy, run, close, stop } = useTask();
  const [days, setDays] = useState(3);
  const [root, setRoot] = useState(tab.remote.path);
  const [result, setResult] = useState<Recent | null>(null);
  const start = async (from: string, last: number) => {
    setRoot(from);
    setDays(last);
    setResult(null);
    const since = Math.floor(Date.now() / 1000) - last * DAY;
    setResult(await run<Recent>('task.recent', { session: tab.id, path: from, since }));
  };
  const first = useRef(start);
  useEffect(() => void first.current(tab.remote.path, 3), [tab.remote.path]);
  return (
    <Modal title={t('recent')} size="sheet" onClose={close}>
      <div className="line wrap">
        <div className="choices">
          {([1, 3, 7, 30] as const).map((number) => (
            <button
              type="button"
              key={number}
              aria-pressed={days === number}
              disabled={busy}
              onClick={() => void start(root, number)}
            >
              {t(`recent_${number}`)}
            </button>
          ))}
        </div>
        <span className="where cut">{root}</span>
        {busy ? (
          <button type="button" className="soft" onClick={stop}>
            {t('stop')}
          </button>
        ) : (
          root !== '/' && (
            <button type="button" className="soft" onClick={() => void start('/', days)}>
              {t('wholeServer')}
            </button>
          )
        )}
      </div>
      {busy && <Working text={t('searching', { count: progress?.folders ?? 0 })} />}
      {result && (
        <p className="hint">
          {result.count > 0 ? t('recentCount', { count: result.count }) : t('recentNone')}
        </p>
      )}
      <div className="results dates">
        {result?.items.map(({ dir, entry }) => (
          <Found
            key={`${dir}/${entry.name}`}
            tab={tab.id}
            dir={dir}
            entry={entry}
            note={formatDate(entry.mtime, lang)}
          />
        ))}
      </div>
      {result && result.closed > 0 && <p className="hint">{t('closedFolders', { count: result.closed })}</p>}
    </Modal>
  );
}

interface Health {
  ping: number;
  encryption: string;
  free: number | null;
  total: number | null;
  files: number;
  folders: number;
  closed: number;
  found: Record<string, { count: number; items: { dir: string; entry: Entry }[] }>;
}

/** In the order of what matters most. */
const risks = ['secrets', 'history', 'databases', 'open', 'leftovers'] as const;

export function HealthDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { progress, busy, run, close } = useTask();
  const [health, setHealth] = useState<Health | null>(null);
  const { path } = tab.remote;
  const check = async () => {
    setHealth(null);
    setHealth(await run<Health>('task.health', { session: tab.id, path }));
  };

  /** Takes the right to write away from everyone but the owner and the group. */
  const closeAll = (items: { dir: string; entry: Entry }[]) =>
    void attempt(async () => {
      const modes = new Map<number, { path: string; kind: Kind }[]>();
      for (const { dir, entry } of items) {
        const mode = (entry.mode ?? 0) & ~0o002;
        modes.set(mode, [
          ...(modes.get(mode) ?? []),
          { path: joinPath('remote', dir, entry.name), kind: entry.kind },
        ]);
      }
      for (const [mode, targets] of modes)
        await runTask('task.rights', { session: tab.id, path, targets, mode, reach: 'chosen' });
      toast('good', t('healthFixed'));
      await check();
    });

  const full = health?.free != null && health.total ? health.free / health.total < 0.1 : false;
  const line = (good: boolean, title: string, help?: Key, inside?: React.ReactNode, key = title) => (
    <li key={key} className={good ? 'ok' : 'warn'}>
      <Icon name={good ? 'check' : 'info'} />
      <div>
        <strong>{title}</strong>
        {help && <p className="hint">{t(help)}</p>}
        {inside}
      </div>
    </li>
  );
  const found = risks.filter((risk) => health?.found[risk]);
  return (
    <Modal title={t('health')} size="sheet" onClose={close} onSubmit={() => void check()}>
      <div className="line wrap">
        <p className="where">{t('healthHelp')}</p>
        <button className="main" disabled={busy}>
          <span className="cut">{t('healthRun', { path: baseName(path) })}</span>
        </button>
      </div>
      {busy && <Working text={t('searching', { count: progress?.folders ?? 0 })} />}
      {health && (
        <>
          <ul className="checks">
            {found.map((risk) => {
              const { count, items } = health.found[risk];
              return line(
                false,
                t(`health_${risk}`, { count }),
                `health_${risk}Help`,
                <>
                  <details>
                    <summary>{t('show')}</summary>
                    {items.map(({ dir, entry }) => (
                      <Found
                        key={`${dir}/${entry.name}`}
                        tab={tab.id}
                        dir={dir}
                        entry={entry}
                        note={isFolder(entry) ? '' : formatSize(entry.size, lang)}
                      />
                    ))}
                  </details>
                  {risk === 'open' && tab.session.info.canChmod && (
                    <button type="button" className="soft" onClick={() => closeAll(items)}>
                      {t('healthFix')}
                    </button>
                  )}
                </>,
              );
            })}
            {line(
              health.encryption !== '',
              t(health.encryption ? 'health_secured' : 'health_plain'),
              health.encryption ? undefined : 'health_plainHelp',
            )}
            {line(
              health.ping < 400,
              t(health.ping < 400 ? 'health_fast' : 'health_slow', { ms: Math.max(1, health.ping) }),
              health.ping < 400 ? undefined : 'health_slowHelp',
            )}
            {health.free !== null &&
              line(
                !full,
                t(full ? 'health_full' : 'health_room', { size: formatSize(health.free, lang) }),
                full ? 'health_fullHelp' : undefined,
              )}
            {found.length === 0 && line(true, t('healthFine'))}
          </ul>
          <p className="hint">
            {t('healthDone', { files: health.files, folders: health.folders })}
            {health.closed > 0 && `. ${t('closedFolders', { count: health.closed })}`}
          </p>
        </>
      )}
    </Modal>
  );
}

interface Twins {
  groups: { size: number; sure: boolean; items: { path: string; mtime: number | null }[] }[];
  wasted: number;
  files: number;
}

export function TwinsDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { progress, busy, run, close } = useTask();
  const [twins, setTwins] = useState<Twins | null>(null);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const { path } = tab.remote;
  const look = async () => {
    setTwins(null);
    setTicked(new Set());
    setTwins(await run<Twins>('task.twins', { session: tab.id, path }));
  };
  const toggle = (item: string) =>
    setTicked((before) => {
      const next = new Set(before);
      if (!next.delete(item)) next.add(item);
      return next;
    });
  const groups = twins?.groups ?? [];
  // A file whose content was not compared is never chosen for the person.
  const copies = groups.filter((group) => group.sure).flatMap((group) => group.items.slice(1));
  const chosen: Target[] = groups.flatMap(({ size, items }) =>
    items
      .filter((item) => ticked.has(item.path))
      .map((item) => ({
        side: 'remote' as const,
        tab: tab.id,
        path: item.path,
        entry: entryOf(item.path, 'file', size, item.mtime),
      })),
  );
  // One copy always stays.
  const last = (items: { path: string }[], item: string) =>
    !ticked.has(item) && items.filter((other) => !ticked.has(other.path)).length === 1;
  const text = progress?.compared
    ? t('twinsComparing', { at: progress.compared, of: progress.of ?? 0 })
    : t('twinsReading', { count: progress?.files ?? 0 });
  return (
    <Modal title={t('twins')} size="sheet" onClose={close} onSubmit={() => void look()}>
      <div className="line wrap">
        <p className="where">{t('twinsHelp')}</p>
        <button className="main" disabled={busy}>
          <span className="cut">{t('twinsRun', { path: baseName(path) })}</span>
        </button>
      </div>
      {busy && <Working text={text} share={progress?.compared && progress.compared / (progress.of || 1)} />}
      {twins && groups.length === 0 && (
        <p className="verdict good">
          <Icon name="check" />
          {t('twinsNone')}
        </p>
      )}
      {groups.length > 0 && (
        <div className="line wrap">
          <strong className="where">
            {t('twinsWasted', { size: formatSize(twins?.wasted ?? 0, lang) })}
          </strong>
          {copies.length > 0 && (
            <button
              type="button"
              className="soft"
              onClick={() => setTicked(new Set(copies.map((item) => item.path)))}
            >
              {t('twinsPick')}
            </button>
          )}
        </div>
      )}
      <div className="results">
        {groups.map(({ size, sure, items }) => (
          <section className="twins" key={items[0].path}>
            <h3>
              {formatSize(size, lang)}
              <small>{t(sure ? 'twinsSure' : 'twinsMaybe')}</small>
            </h3>
            {items.map((item, index) => (
              <label className="check" key={item.path}>
                <input
                  type="checkbox"
                  checked={ticked.has(item.path)}
                  disabled={last(items, item.path)}
                  onChange={() => toggle(item.path)}
                />
                <span className="cut" title={item.path}>
                  {item.path}
                </span>
                <small>
                  {formatDate(item.mtime, lang)}
                  {index === 0 && item.mtime !== null && ` (${t('twinsOldest')})`}
                </small>
              </label>
            ))}
          </section>
        ))}
      </div>
      {groups.length > 0 && (
        <footer>
          <button
            type="button"
            className="main danger"
            disabled={chosen.length === 0}
            onClick={() => {
              closeDialog();
              remove(chosen);
            }}
          >
            {say('twinsDelete', { count: chosen.length })}
          </button>
        </footer>
      )}
    </Modal>
  );
}
