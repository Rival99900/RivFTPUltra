import { useEffect, useRef, useState } from 'react';
import { exactAnswer, useText } from '../i18n';
import type { Key } from '../i18n/en';
import { complain, isConsole, load, remove, toast, transfer, type Item } from '../lib/actions';
import { call } from '../lib/engine';
import { baseName, formatSize, isFolder, joinPath, overSsh, parentPath } from '../lib/format';
import { closeDialog, findTab, patchPane, useStore, type Tab } from '../lib/store';
import type { Difference, Entry, Kind, Side } from '../lib/types';
import { FileIcon, Icon } from '../parts/Icon';
import { Modal } from './Modal';
import { show, useTask } from './shared';

export function DeepLook({ tab }: { tab: Tab }) {
  const t = useText();
  const { progress, busy, run, close } = useTask();
  const [names, setNames] = useState('');
  const start = async () => {
    const { path } = tab.remote;
    const found = await run<Entry[]>('task.deepLook', {
      session: tab.id,
      path,
      names: names.split(/\s+/).filter(Boolean),
    });
    const pane = findTab(tab.id)?.remote;
    if (!found || pane?.path !== path) return;
    closeDialog();
    if (found.length === 0) return toast('good', t('deepLookNone'));
    patchPane(tab.id, 'remote', {
      extra: found,
      hidden: true,
      filter: '',
      selected: new Set(found.map((entry) => entry.name)),
      focus: found[0].name,
    });
    toast('good', t('deepLookFound', { count: found.length }), found.map((entry) => entry.name).join(', '));
  };
  return (
    <Modal title={t('deepLook')} size="medium" onClose={close} onSubmit={() => void start()}>
      <p>{t(isConsole(tab.id) ? 'deepLookConsole' : 'deepLookHelp')}</p>
      <label>
        {t('deepLookNames')}
        <input
          value={names}
          spellCheck={false}
          disabled={busy}
          onChange={(event) => setNames(event.target.value)}
        />
      </label>
      <p className="hint">{t('deepLookLimit')}</p>
      {busy && <progress max={progress?.of ?? 1} value={Number(progress?.at ?? 0)} />}
      <footer>
        <button type="button" className="soft" onClick={close}>
          {t('cancel')}
        </button>
        <button className="main" disabled={busy}>
          {t('deepLookStart')}
        </button>
      </footer>
    </Modal>
  );
}

/** Looks in a folder and everything under it. With `hidden`, it starts at once on what other programs miss. */
export function Search({ tab, hidden }: { tab: Tab; hidden: boolean }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { progress, busy, run, close, stop } = useTask();
  const [pattern, setPattern] = useState('');
  const [inside, setInside] = useState('');
  const [onlyHidden, setOnlyHidden] = useState(hidden);
  const [hits, setHits] = useState<{ dir: string; entry: Entry }[]>([]);
  const [end, setEnd] = useState<{ found: number; folders: number; closed: number } | null>(null);
  const [root, setRoot] = useState(tab.remote.path);
  const start = async (from = root) => {
    if (busy) return stop();
    if (!pattern.trim() && !inside.trim() && !onlyHidden) return;
    setHits([]);
    setEnd(null);
    const args = {
      session: tab.id,
      path: from,
      pattern: pattern.trim(),
      inside: inside.trim(),
      hidden: onlyHidden,
    };
    setEnd(
      await run('task.search', args, (next) => {
        if (next.hits?.length) setHits((before) => [...before, ...(next.hits ?? [])]);
      }),
    );
  };
  const first = useRef(start);
  useEffect(() => {
    if (hidden) void first.current();
  }, [hidden]);
  return (
    <Modal
      title={t(hidden ? 'findHidden' : 'search')}
      size="sheet"
      onClose={close}
      onSubmit={() => void start()}
    >
      <div className="line">
        <input
          aria-label={t('search')}
          placeholder={t('searchPlaceholder')}
          value={pattern}
          spellCheck={false}
          onChange={(event) => setPattern(event.target.value)}
        />
        <button className="main">{t(busy ? 'stop' : 'searchRun')}</button>
      </div>
      <div className="line options">
        <label className="check">
          <input
            type="checkbox"
            checked={onlyHidden}
            onChange={(event) => setOnlyHidden(event.target.checked)}
          />
          {t('onlyHiddenItems')}
        </label>
        <input
          aria-label={t('inside')}
          placeholder={t('insidePlaceholder')}
          value={inside}
          spellCheck={false}
          onChange={(event) => setInside(event.target.value)}
        />
      </div>
      <div className="line">
        <p className="hint">
          {busy
            ? t('searching', { count: progress?.folders ?? 0 })
            : end
              ? t('searchDone', { found: end.found, count: end.folders })
              : t('searchIn', { path: root })}
        </p>
        {!busy && root !== '/' && (
          <button
            type="button"
            className="soft"
            onClick={() => {
              setRoot('/');
              void start('/');
            }}
          >
            {t('wholeServer')}
          </button>
        )}
      </div>
      {end?.found === 0 && onlyHidden && <p className="hint">{t('hiddenNone')}</p>}
      <div className="results">
        {hits.slice(0, 1000).map(({ dir, entry }) => (
          <button
            type="button"
            className="result"
            key={`${dir}/${entry.name}`}
            onClick={() => void show(tab.id, dir, entry.name)}
          >
            <FileIcon entry={entry} />
            <span className={entry.hidden ? 'cut lit' : 'cut'}>
              {entry.name}
              {entry.hidden && <span className="tag">{t(`tag_${entry.hidden}` as Key)}</span>}
            </span>
            <span className="cut where">{dir}</span>
            <span>{isFolder(entry) || entry.hidden === 'closed' ? '' : formatSize(entry.size, lang)}</span>
          </button>
        ))}
      </div>
      {end && end.closed > 0 && <p className="hint">{t('closedFolders', { count: end.closed })}</p>}
    </Modal>
  );
}

interface Usage {
  size: number;
  files: number;
  closed: number;
  items: { name: string; kind: Kind; size: number; files: number; hidden: boolean }[];
  largest: { size: number; path: string }[];
}

export function UsageDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { progress, busy, run, close } = useTask();
  const [usage, setUsage] = useState<Usage | null>(null);
  const { path } = tab.remote;
  const start = async () => setUsage(await run<Usage>('task.usage', { session: tab.id, path }));
  const bar = (key: string, name: string, size: number, hidden: boolean, open: () => void) => (
    <button type="button" className="usage" key={key} onClick={open}>
      <i style={{ width: `${usage?.size ? (size / usage.size) * 100 : 0}%` }} />
      <span className={hidden ? 'cut lit' : 'cut'}>{name}</span>
      <span>{formatSize(size, lang)}</span>
    </button>
  );
  return (
    <Modal title={t('usage')} size="sheet" onClose={close} onSubmit={() => void start()}>
      <div className="line">
        <span className="where cut">{path}</span>
        <button className="main" disabled={busy}>
          {t('usageRun')}
        </button>
      </div>
      <p className="hint">
        {busy
          ? t('usageTotal', { size: formatSize(progress?.size ?? 0, lang), count: progress?.files ?? 0 })
          : usage && t('usageTotal', { size: formatSize(usage.size, lang), count: usage.files })}
      </p>
      {usage && (
        <div className="two">
          <section>
            <h3>{t('byFolder')}</h3>
            {usage.items.map((item) =>
              bar(item.name, item.name, item.size, item.hidden, () => void show(tab.id, path, item.name)),
            )}
          </section>
          <section>
            <h3>{t('largest')}</h3>
            {usage.largest.map((file) =>
              bar(
                file.path,
                file.path.slice(path.length).replace(/^\//, ''),
                file.size,
                false,
                () => void show(tab.id, parentPath('remote', file.path) ?? '/', baseName(file.path)),
              ),
            )}
          </section>
        </div>
      )}
      {usage && usage.closed > 0 && <p className="hint">{t('closedFolders', { count: usage.closed })}</p>}
    </Modal>
  );
}

export function Compare({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { progress, busy, run, close } = useTask();
  const [result, setResult] = useState<{ items: Difference[]; same: number } | null>(null);
  // The direction chosen for each file, none when it is left alone.
  const [ways, setWays] = useState<Record<string, Side | undefined>>({});
  /** What only one side holds, and that must leave it. All on the same side. */
  const [gone, setGone] = useState<ReadonlySet<string>>(new Set());
  const local = tab.local.path;
  const remote = tab.remote.path;

  const start = async () => {
    const found = await run<{ items: Difference[]; same: number }>('task.compare', {
      session: tab.id,
      path: remote,
      local,
    });
    setResult(found);
    // Nothing is chosen in advance when both sides hold something: the user decides.
    setWays({});
    setGone(new Set());
  };

  const send = (from: Side) => {
    const items: Item[] = (result?.items ?? [])
      .filter((item) => ways[item.path] === from)
      .map((item) => {
        const parts = item.path.split('/');
        const name = parts.pop() ?? '';
        const to: Side = from === 'local' ? 'remote' : 'local';
        const into = parts.reduce((dir, part) => joinPath(to, dir, part), to === 'local' ? local : remote);
        const source = parts.reduce(
          (dir, part) => joinPath(from, dir, part),
          from === 'local' ? local : remote,
        );
        const entry = item[from];
        return {
          path: joinPath(from, source, name),
          kind: 'file',
          size: entry?.size,
          mtime: entry?.mtime,
          into,
        };
      });
    void transfer(tab.id, from === 'local' ? 'upload' : 'download', items, '', 'replace');
  };
  /** Makes one side the exact copy of the other. What the other one lacks goes to the bin. */
  const mirror = (from: Side) => {
    const items = result?.items ?? [];
    const extra = items.filter((item) => !item[from]).map((item) => item.path);
    const copied = items.filter((item) => item[from]).map((item) => [item.path, from] as const);
    setWays(Object.fromEntries(copied));
    setGone(new Set(extra));
  };
  const discard = () => {
    const items = (result?.items ?? []).filter((item) => gone.has(item.path));
    if (items.length === 0) return;
    const side: Side = items[0].local ? 'local' : 'remote';
    const root = side === 'local' ? local : remote;
    const chosen = items.map((item) => {
      const entry = item[side] as Entry;
      const path = item.path.split('/').reduce((dir, part) => joinPath(side, dir, part), root);
      return { side, tab: tab.id, entry, path };
    });
    remove(chosen);
  };
  const count = (side: Side) => Object.values(ways).filter((way) => way === side).length;
  const chooseAll = (status: Difference['status'], side: Side) =>
    setWays((before) => ({
      ...before,
      ...Object.fromEntries(
        (result?.items ?? []).filter((item) => item.status === status).map((item) => [item.path, side]),
      ),
    }));
  const spare = (path: string) => setGone((before) => new Set([...before].filter((other) => other !== path)));
  const toggle = (path: string, side: Side) => {
    spare(path);
    setWays((before) => ({ ...before, [path]: before[path] === side ? undefined : side }));
  };
  const groups: Difference['status'][] = ['local', 'remote', 'different', 'date'];

  return (
    <Modal title={t('compare')} size="sheet" onClose={close} onSubmit={() => void start()}>
      <div className="line">
        <p>{t('compareHelp', { local, remote })}</p>
        <button className="main" disabled={busy}>
          {t('compareRun')}
        </button>
      </div>
      <p className="hint cut">
        {busy ? t('measuring', { path: String(progress?.at ?? remote) }) : ''}
        {!busy && result && result.items.length === 0 && t('compareSame')}
        {!busy && result && result.items.length > 0 && t('compareCount', { count: result.same })}
      </p>
      {!busy && result && result.items.length > 0 && (
        <div className="line wrap mirror">
          <span>{t('mirror')}</span>
          <button type="button" className="soft" onClick={() => mirror('local')}>
            <Icon name="right" size={15} />
            {t('mirrorServer')}
          </button>
          <button type="button" className="soft" onClick={() => mirror('remote')}>
            <Icon name="left" size={15} />
            {t('mirrorHere')}
          </button>
        </div>
      )}
      <div className="results">
        {result &&
          groups.map((status) => {
            const items = result.items.filter((item) => item.status === status);
            if (items.length === 0) return null;
            return (
              <section key={status}>
                <h3>
                  {t(`status_${status}` as Key)} ({items.length})
                  {status !== 'remote' && (
                    <button type="button" className="soft" onClick={() => chooseAll(status, 'local')}>
                      <Icon name="right" size={15} />
                      {t('send')}
                    </button>
                  )}
                  {status !== 'local' && (
                    <button type="button" className="soft" onClick={() => chooseAll(status, 'remote')}>
                      <Icon name="left" size={15} />
                      {t('get')}
                    </button>
                  )}
                </h3>
                {items.slice(0, 500).map((item) => (
                  <div className="difference" key={item.path}>
                    <button
                      type="button"
                      aria-label={`${t('send')} ${item.path}`}
                      aria-pressed={ways[item.path] === 'local'}
                      disabled={!item.local}
                      onClick={() => toggle(item.path, 'local')}
                    >
                      <Icon name="right" size={16} />
                    </button>
                    <button
                      type="button"
                      aria-label={`${t('get')} ${item.path}`}
                      aria-pressed={ways[item.path] === 'remote'}
                      disabled={!item.remote}
                      onClick={() => toggle(item.path, 'remote')}
                    >
                      <Icon name="left" size={16} />
                    </button>
                    <span className="cut">{item.path}</span>
                    {gone.has(item.path) && (
                      <button
                        type="button"
                        className="leaves"
                        title={t('mirrorKeep')}
                        aria-label={`${t('mirrorKeep')} ${item.path}`}
                        onClick={() => spare(item.path)}
                      >
                        <Icon name="bin" size={15} />
                        {t('toBin')}
                      </button>
                    )}
                    {item.newer && <small>{t(`newer_${item.newer}` as Key)}</small>}
                    <span>
                      {[item.local, item.remote]
                        .filter((entry): entry is Entry => entry !== null)
                        .map((entry) => formatSize(entry.size, lang))
                        .filter((size, index, list) => list.indexOf(size) === index)
                        .join(' / ')}
                    </span>
                  </div>
                ))}
              </section>
            );
          })}
      </div>
      {result && result.items.length > 0 && (
        <footer>
          <button
            type="button"
            className="main"
            disabled={count('local') + count('remote') + gone.size === 0}
            onClick={() => {
              if (count('local') > 0) send('local');
              if (count('remote') > 0) send('remote');
              closeDialog();
              discard();
            }}
          >
            {[
              count('local') > 0 && t('toSend', { count: count('local') }),
              count('remote') > 0 && t('toGet', { count: count('remote') }),
              gone.size > 0 && t('toBinCount', { count: gone.size }),
            ]
              .filter(Boolean)
              .join(', ') || t('apply')}
          </button>
        </footer>
      )}
    </Modal>
  );
}

interface Step {
  step: string;
  ok: boolean;
  error: { message: string } | null;
}

export function ServerDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { info } = tab.session;
  const { path } = tab.remote;
  const [steps, setSteps] = useState<Step[] | null>(null);
  const [methods, setMethods] = useState<{ name: string; count: number | null; missing: number | null }[]>(
    [],
  );
  const [line, setLine] = useState('');
  const [answer, setAnswer] = useState('');
  const [busy, setBusy] = useState(false);
  const work = (job: () => Promise<void>) => {
    setBusy(true);
    job()
      .catch(complain)
      .finally(() => setBusy(false));
  };
  const ssh = overSsh(info.protocol);
  return (
    <Modal
      title={t('serverDetails')}
      size="sheet"
      onSubmit={() =>
        line.trim() &&
        work(async () => {
          const reply = await call<{ code: number; text: string }>('remote.raw', {
            session: tab.id,
            path,
            line,
          });
          setAnswer(ssh ? reply.text || t('commandSilent') : `${reply.code} ${reply.text}`);
          // The command may have changed the folder.
          if (ssh) await load(tab.id, 'remote');
        })
      }
    >
      <dl className="facts">
        <dt>{t('protocol')}</dt>
        <dd>{info.protocol}</dd>
        <dt>{t('security')}</dt>
        <dd>{info.encryption || t('notEncrypted')}</dd>
        {info.software && (
          <>
            <dt>{t('software')}</dt>
            <dd>{[info.software, info.system].filter(Boolean).join(' / ')}</dd>
          </>
        )}
      </dl>
      <div className="two">
        <section>
          <h3>{t('whatICanDo')}</h3>
          <p>{t('whatICanDoHelp', { path })}</p>
          {steps && (
            <ul className="steps">
              {steps.map(({ step, ok, error }) => (
                <li
                  key={step}
                  className={ok ? 'ok' : 'no'}
                  title={error ? exactAnswer(lang, error.message) : undefined}
                >
                  <Icon name={ok ? 'check' : 'close'} size={16} />
                  {t(`step_${step}` as Key)}
                  <b>{t(ok ? 'allowed' : 'refused')}</b>
                </li>
              ))}
            </ul>
          )}
          <button
            type="button"
            className="soft"
            disabled={busy}
            onClick={() =>
              work(async () => {
                setSteps(await call<Step[]>('remote.rights', { session: tab.id, path }));
                await load(tab.id, 'remote');
              })
            }
          >
            {t('test')}
          </button>
        </section>
        <section>
          <h3>{t('howHidden')}</h3>
          <p>{t('howHiddenHelp', { path })}</p>
          {methods.length > 0 && (
            <ul className="steps">
              {methods.map(({ name, count, missing }) => (
                <li key={name} className={count === null ? 'off' : missing ? 'part' : 'ok'}>
                  <code>{name}</code>
                  {count ?? ''}
                  <b>
                    {count === null
                      ? t('notSupported')
                      : missing
                        ? t('missing', { count: missing })
                        : t('complete')}
                  </b>
                </li>
              ))}
            </ul>
          )}
          <button
            type="button"
            className="soft"
            disabled={busy}
            onClick={() =>
              work(async () => setMethods(await call('remote.methods', { session: tab.id, path })))
            }
          >
            {t('test')}
          </button>
        </section>
      </div>
      {
        <section>
          <h3>{t(ssh ? 'commandShell' : 'commandLine')}</h3>
          <div className="line">
            <input
              aria-label={t(ssh ? 'commandShell' : 'commandLine')}
              value={line}
              spellCheck={false}
              onChange={(event) => setLine(event.target.value)}
            />
            <button className="soft" disabled={busy || !line.trim()}>
              {t('run')}
            </button>
          </div>
          {answer ? (
            <pre>{answer}</pre>
          ) : (
            <p className="hint">{t(ssh ? 'commandShellHelp' : 'commandHelp', { path })}</p>
          )}
        </section>
      }
      {info.features.length > 0 && (
        <details>
          <summary>{t('features')}</summary>
          <pre>{info.features.join('\n')}</pre>
        </details>
      )}
    </Modal>
  );
}
