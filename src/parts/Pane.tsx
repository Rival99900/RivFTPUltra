import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react';
import { explain, useText } from '../i18n';
import type { Key } from '../i18n/en';
import {
  allEntries,
  create,
  copyPath,
  go,
  goUp,
  label,
  load,
  openEntry,
  remove,
  rename,
  targets,
  transferSelection,
} from '../lib/actions';
import { beginDrag } from '../lib/drag';
import { call } from '../lib/engine';
import {
  baseName,
  crumbs,
  formatDate,
  formatMode,
  formatSize,
  isFolder,
  joinPath,
  parentPath,
  sortEntries,
  type SortKey,
} from '../lib/format';
import { openDialog, patchPane, set, useStore, type MenuItem, type Tab } from '../lib/store';
import type { Entry, Side } from '../lib/types';
import { FileIcon, Icon } from './Icon';

const ROW = 34;

export function Pane({ tab, side }: { tab: Tab; side: Side }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const places = useStore((state) => state.places);
  const focused = useStore((state) => state.side === side);
  const pane = tab[side];
  const { session } = tab;
  const remote = side === 'remote';
  const list = useRef<HTMLDivElement>(null);
  const [scroll, setScroll] = useState(0);
  const [height, setHeight] = useState(600);
  const anchor = useRef<string | null>(null);
  /** The pressed item was already selected: the click decides, unless a drag starts. */
  const undecided = useRef(false);

  const all = useMemo(() => allEntries(pane), [pane.entries, pane.extra]);
  const hiddenCount = useMemo(() => all.filter((entry) => entry.hidden).length, [all]);
  const rows = useMemo(() => {
    const text = pane.filter.toLowerCase();
    const seen = all.filter(
      (entry) => (pane.hidden || !entry.hidden) && entry.name.toLowerCase().includes(text),
    );
    return sortEntries(seen, pane.sort, pane.ascending);
  }, [all, pane.filter, pane.hidden, pane.sort, pane.ascending]);

  useEffect(() => {
    const box = list.current;
    if (!box) return;
    const watch = new ResizeObserver(() => setHeight(box.clientHeight));
    watch.observe(box);
    return () => watch.disconnect();
  }, []);

  useEffect(() => {
    list.current?.scrollTo({ top: 0 });
  }, [pane.path]);

  useEffect(() => {
    const box = list.current;
    const index = rows.findIndex((entry) => entry.name === pane.focus);
    if (!box || index < 0) return;
    if (index * ROW < box.scrollTop) box.scrollTop = index * ROW;
    else if ((index + 1) * ROW > box.scrollTop + box.clientHeight)
      box.scrollTop = (index + 1) * ROW - box.clientHeight;
  }, [pane.focus, rows]);

  const patch = (change: Parameters<typeof patchPane>[2]) => patchPane(tab.id, side, change);
  const target = (entry: Entry) => ({
    side,
    tab: tab.id,
    entry,
    path: joinPath(side, pane.path, entry.name),
  });

  const select = (entry: Entry, event: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }) => {
    if (event.shiftKey && anchor.current) {
      const from = rows.findIndex((row) => row.name === anchor.current);
      const to = rows.findIndex((row) => row.name === entry.name);
      const range = rows.slice(Math.min(from, to), Math.max(from, to) + 1);
      patch({ selected: new Set(range.map((row) => row.name)), focus: entry.name });
      return;
    }
    anchor.current = entry.name;
    if (event.ctrlKey || event.metaKey) {
      const next = new Set(pane.selected);
      if (!next.delete(entry.name)) next.add(entry.name);
      patch({ selected: next, focus: entry.name });
      return;
    }
    patch({ selected: new Set([entry.name]), focus: entry.name });
  };

  const showMenu = (event: MouseEvent, entry?: Entry) => {
    event.preventDefault();
    if (entry && !pane.selected.has(entry.name))
      select(entry, { shiftKey: false, ctrlKey: false, metaKey: false });
    // Read again: the selection just changed.
    const chosen = entry ? targets(tab.id, side) : [];
    set({ side, menu: { x: event.clientX, y: event.clientY, items: menu(chosen) } });
  };

  const menu = (chosen: ReturnType<typeof targets>): (MenuItem | null)[] => {
    const one = chosen.length === 1 ? chosen[0] : null;
    if (chosen.length === 0)
      return [
        { label: t('newFolder'), run: () => create(tab.id, side, 'folder') },
        ...(remote ? [{ label: t('newFile'), run: () => create(tab.id, side, 'file') }] : []),
        null,
        { label: t('refresh'), shortcut: 'F5', run: () => void load(tab.id, side) },
        { label: t('goTo'), shortcut: 'Ctrl L', run: askPath },
        { label: t('copyPath'), run: () => void copyPath(pane.path) },
        ...(remote
          ? [null, { label: t('deepLook'), run: () => openDialog({ kind: 'deepLook', tab: tab.id }) }]
          : []),
      ];
    return [
      {
        label: t(remote ? 'get' : 'send'),
        shortcut: 'Ctrl ⏎',
        run: () => transferSelection(tab.id, side),
      },
      ...(one
        ? [
            {
              label: t(isFolder(one.entry) ? 'open' : 'view'),
              shortcut: '⏎',
              run: () => void openEntry(one),
            },
          ]
        : []),
      ...(one && !remote
        ? [{ label: t('openWithSystem'), run: () => void call('local.open', { path: one.path }) }]
        : []),
      null,
      ...(one ? [{ label: t('rename'), shortcut: 'F2', run: () => rename(one) }] : []),
      ...(remote && session.info.canChmod
        ? [
            {
              label: t('changeRights'),
              run: () => openDialog({ kind: 'rights', tab: tab.id, targets: chosen }),
            },
          ]
        : []),
      ...(one ? [{ label: t('copyPath'), run: () => void copyPath(one.path) }] : []),
      null,
      { label: t('delete'), shortcut: t('keyDelete'), danger: true, run: () => remove(chosen) },
    ];
  };

  const askPath = () =>
    openDialog({
      kind: 'ask',
      title: t('goTo'),
      help: remote ? t('goToHelp') : undefined,
      label: t('goTo'),
      value: pane.path,
      confirm: t('open'),
      done: (path) => void go(tab.id, side, path),
    });

  const onKeyDown = (event: KeyboardEvent) => {
    const index = rows.findIndex((entry) => entry.name === pane.focus);
    const page = Math.max(1, Math.floor(height / ROW) - 1);
    const steps: Record<string, number> = {
      ArrowDown: index + 1,
      ArrowUp: index - 1,
      PageDown: index + page,
      PageUp: index - page,
      Home: 0,
      End: rows.length - 1,
    };
    const control = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    if (event.key in steps && rows.length > 0) {
      const next = rows[Math.min(rows.length - 1, Math.max(0, steps[event.key]))];
      select(next, { shiftKey: event.shiftKey, ctrlKey: false, metaKey: false });
    } else if (event.key === 'Enter' && control) transferSelection(tab.id, side);
    else if (event.key === 'Enter' && index >= 0) void openEntry(target(rows[index]));
    else if (event.key === 'Backspace') goUp(tab.id, side);
    else if (event.key === 'F2' && index >= 0) rename(target(rows[index]));
    else if (event.key === 'Delete') remove(targets(tab.id, side));
    else if (event.key === 'F5') void load(tab.id, side);
    else if (control && key === 'a') patch({ selected: new Set(rows.map((entry) => entry.name)) });
    else if (control && key === 'h') patch({ hidden: !pane.hidden });
    else if (control && key === 'l') askPath();
    else if (event.key === 'Escape') patch({ selected: new Set(), filter: '' });
    else if (event.key.length === 1 && !control && !event.altKey && /\S/.test(event.key)) {
      // Typing jumps to the next name that starts with this letter.
      const after = [...rows.slice(index + 1), ...rows.slice(0, index + 1)];
      const hit = after.find((entry) => entry.name.toLowerCase().startsWith(key));
      if (hit) select(hit, { shiftKey: false, ctrlKey: false, metaKey: false });
      return;
    } else return;
    event.preventDefault();
  };

  const header = (key: SortKey, text: string) => (
    <button
      className={`col-${key}`}
      aria-pressed={pane.sort === key}
      onClick={() => patch({ sort: key, ascending: pane.sort === key ? !pane.ascending : key === 'name' })}
    >
      {text}
      {pane.sort === key && <i className={pane.ascending ? 'arrow' : 'arrow turned'} />}
    </button>
  );

  const first = Math.max(0, Math.floor(scroll / ROW) - 8);
  const last = Math.min(rows.length, Math.ceil((scroll + height) / ROW) + 8);
  const chosen = all.filter((entry) => pane.selected.has(entry.name));
  const chosenSize = formatSize(
    chosen.reduce((sum, entry) => sum + (isFolder(entry) ? 0 : entry.size), 0),
    lang,
  );
  const steps = crumbs(side, pane.path);
  const problem = pane.error && explain(lang, pane.error.code);
  const spots = places.filter((place) => place.path !== '/' || place.id === 'drive');

  return (
    <section
      className={focused ? `pane ${side} focused` : `pane ${side}`}
      onPointerDown={() => set({ side })}
      data-drop={side}
    >
      <header className="pane-head">
        <h2>{remote ? <span className="cut">{label(session.profile)}</span> : t('thisComputer')}</h2>
        {remote ? (
          <button
            className={session.info.encryption ? 'chip safe' : 'chip open'}
            onClick={() => openDialog({ kind: 'server', tab: tab.id })}
          >
            <Icon name={session.info.encryption ? 'lock' : 'unlock'} size={15} />
            {t(session.info.encryption ? 'encrypted' : 'notEncrypted')}
          </button>
        ) : (
          <select
            aria-label={t('goTo')}
            value={spots.find((place) => place.path === pane.path)?.path ?? ''}
            onChange={(event) => void go(tab.id, side, event.target.value)}
          >
            <option value="" disabled hidden>
              {baseName(pane.path)}
            </option>
            {spots.map((place) => (
              <option key={place.id + place.path} value={place.path}>
                {place.id === 'drive' ? place.path : t(`places_${place.id}` as Key)}
              </option>
            ))}
          </select>
        )}
      </header>

      <div className="path">
        <button
          className="round"
          aria-label={t('up')}
          title={t('up')}
          disabled={parentPath(side, pane.path) === null}
          onClick={() => goUp(tab.id, side)}
        >
          <Icon name="up" />
        </button>
        <div className="crumbs">
          {steps.map((step, index) => (
            <button
              key={step.path}
              disabled={index === steps.length - 1}
              onClick={() => void go(tab.id, side, step.path)}
            >
              {step.name}
            </button>
          ))}
        </div>
        <button className="round" aria-label={t('goTo')} title={`${t('goTo')} (Ctrl L)`} onClick={askPath}>
          <Icon name="chevron" />
        </button>
        <button
          className="round"
          aria-label={t('refresh')}
          title={`${t('refresh')} (F5)`}
          onClick={() => void load(tab.id, side)}
        >
          <Icon name="refresh" />
        </button>
        <button
          className="round"
          aria-label={t('newFolder')}
          title={t('newFolder')}
          onClick={() => create(tab.id, side, 'folder')}
        >
          <Icon name="plus" />
        </button>
      </div>

      <div className="find">
        <input
          type="search"
          placeholder={t('filter')}
          aria-label={t('filter')}
          value={pane.filter}
          spellCheck={false}
          onChange={(event) => patch({ filter: event.target.value })}
        />
        <button
          className="lantern"
          aria-pressed={pane.hidden}
          aria-label={t(pane.hidden ? 'hiddenShown' : 'hiddenOff')}
          title={`${t(pane.hidden ? 'hideHidden' : 'showHidden')} (Ctrl H)`}
          onClick={() => patch({ hidden: !pane.hidden })}
        >
          <Icon name="lantern" />
          <span>{t(pane.hidden ? 'hiddenShown' : 'hiddenOff')}</span>
        </button>
        {remote && (
          <button className="soft" onClick={() => openDialog({ kind: 'deepLook', tab: tab.id })}>
            {t('deepLook')}
          </button>
        )}
      </div>

      <div className={rows.length * ROW > height ? 'columns scrolls' : 'columns'}>
        {header('name', t('name'))}
        {header('size', t('size'))}
        {header('mtime', t('modified'))}
        {remote && header('mode', t('rights'))}
      </div>

      <div
        className={pane.loading ? 'list loading' : 'list'}
        ref={list}
        tabIndex={0}
        role="listbox"
        aria-multiselectable="true"
        aria-label={remote ? label(session.profile) : t('thisComputer')}
        aria-busy={pane.loading}
        onScroll={(event) => setScroll(event.currentTarget.scrollTop)}
        onKeyDown={onKeyDown}
        onContextMenu={(event) => {
          if (event.target === event.currentTarget) patch({ selected: new Set() });
          showMenu(event);
        }}
        onClick={(event) => {
          if (event.target === event.currentTarget) patch({ selected: new Set() });
        }}
      >
        {problem ? (
          <div className="empty">
            <strong>{problem.title}</strong>
            <p>{problem.help}</p>
            {pane.error?.message && <code>{pane.error.message}</code>}
            <button className="soft" onClick={() => void load(tab.id, side)}>
              {t('tryAgain')}
            </button>
          </div>
        ) : rows.length === 0 && !pane.loading ? (
          <div className="empty">
            {pane.filter ? (
              <strong>{t('nothingMatches', { text: pane.filter })}</strong>
            ) : hiddenCount > 0 ? (
              <>
                <strong>{t('onlyHidden')}</strong>
                <button className="soft" onClick={() => patch({ hidden: true })}>
                  {t('showThem')}
                </button>
              </>
            ) : (
              <>
                <strong>{t('emptyFolder')}</strong>
                {remote && <p>{t('emptyRemoteHelp')}</p>}
              </>
            )}
          </div>
        ) : (
          <div className="rows" style={{ height: rows.length * ROW }}>
            {rows.slice(first, last).map((entry, index) => {
              const picked = pane.selected.has(entry.name);
              return (
                <div
                  key={entry.name}
                  role="option"
                  aria-selected={picked}
                  className={`row${entry.hidden ? ' hidden-item' : ''}${pane.focus === entry.name ? ' at' : ''}`}
                  style={{ top: (first + index) * ROW }}
                  data-drop={isFolder(entry) ? side : undefined}
                  data-folder={isFolder(entry) ? joinPath(side, pane.path, entry.name) : undefined}
                  title={entry.hidden ? t(`explain_${entry.hidden}` as Key) : undefined}
                  onPointerDown={(event) => {
                    if (event.button !== 0) return;
                    undecided.current = picked;
                    if (!picked) select(entry, event);
                    beginDrag(event.nativeEvent, tab.id, side);
                  }}
                  onClick={(event) => {
                    if (undecided.current) select(entry, event);
                  }}
                  onDoubleClick={() => void openEntry(target(entry))}
                  onContextMenu={(event) => {
                    event.stopPropagation();
                    showMenu(event, entry);
                  }}
                >
                  <span className="col-name">
                    <FileIcon entry={entry} />
                    <span className="cut">{entry.name}</span>
                    {entry.target && <span className="to cut">{entry.target}</span>}
                    {entry.hidden && entry.hidden !== 'dot' && (
                      <span className="tag">{t(`tag_${entry.hidden}` as Key)}</span>
                    )}
                  </span>
                  <span className="col-size">{isFolder(entry) ? '' : formatSize(entry.size, lang)}</span>
                  <span className="col-mtime">{formatDate(entry.mtime, lang)}</span>
                  {remote && <span className="col-mode">{formatMode(entry.mode)}</span>}
                </div>
              );
            })}
          </div>
        )}
      </div>

      <footer className="pane-foot">
        <span>
          {chosen.length === 1 && isFolder(chosen[0])
            ? t('selectedFolder')
            : chosen.length > 0
              ? t('selected', {
                  count: chosen.length,
                  size: chosenSize,
                })
              : t('items', { count: rows.length })}
        </span>
        {hiddenCount > 0 && <span className="lit">{t('hiddenCount', { count: hiddenCount })}</span>}
      </footer>
    </section>
  );
}
