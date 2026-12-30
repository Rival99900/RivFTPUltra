import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ClipboardEvent,
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
} from 'react';
import { exactAnswer, explain, useText } from '../i18n';
import type { Key } from '../i18n/en';
import {
  allEntries,
  careful,
  connect,
  copyPath,
  create,
  duplicate,
  editOutside,
  favoritesOf,
  go,
  goUp,
  invertSelection,
  isConsole,
  label,
  linkOf,
  load,
  openEntry,
  openOutside,
  openTrash,
  pack,
  paste,
  pasteContent,
  pasteFromSystem,
  remove,
  rename,
  selectByName,
  setReadOnly,
  take,
  targets,
  titleOf,
  toggleFavorite,
  transferSelection,
  travel,
  unpack,
  weighFolders,
} from '../lib/actions';
import { undoLast } from '../lib/history';
import { askNote, noteOf, notesKey } from '../lib/notes';
import { beginDrag } from '../lib/drag';
import { textsOf } from '../lib/texts';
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
  titleId,
  type SortKey,
} from '../lib/format';
import {
  get,
  openDialog,
  patchPane,
  patchTab,
  set,
  useStore,
  type MenuItem,
  type Tab,
  useBank,
  keyText,
} from '../lib/store';
import type { Entry, Side } from '../lib/types';
import { allowFiles, mustAllowFiles } from '../lib/phone';
import { FileIcon, Icon } from './Icon';
import { Thumb } from './Thumb';

const touch = window.matchMedia('(pointer: coarse)');
/** The height of a row, and the size of a tile of the gallery. */
const ROW = touch.matches ? 46 : 34;
const TILE = { width: 132, height: 142 };
const plainClick = { shiftKey: false, ctrlKey: false, metaKey: false };

type Items = (MenuItem | null)[];

/** One of the two banks of a page. The left one can hold another server. */
export function Pane({ page, bank }: { page: Tab; bank: Side }) {
  const t = useText();
  const { tab, side } = useBank(page, bank);
  const lang = useStore((state) => state.settings.lang);
  const localFavorites = useStore((state) => state.settings.favorites);
  const places = useStore((state) => state.places);
  const focused = useStore((state) => state.side === bank);
  const mobile = useStore((state) => state.mobile);
  const clipboard = useStore((state) => state.clipboard);
  const titles = useStore((state) => state.titles);
  const notes = useStore((state) => state.notes[notesKey(tab.id, side)]);
  const pane = tab[side];
  const { session } = tab;
  const remote = side === 'remote';
  const onConsole = remote && isConsole(tab.id);
  const list = useRef<HTMLDivElement>(null);
  const [scroll, setScroll] = useState(0);
  const [box, setBox] = useState({ width: 500, height: 600 });
  const anchor = useRef<string | null>(null);
  /** The pressed item was already selected: the click decides, unless a drag starts. */
  const undecided = useRef(false);
  const hold = useRef<ReturnType<typeof setTimeout>>(undefined);
  /** Ctrl V was pressed, and the system has not given its clipboard yet. */
  const pasting = useRef<ReturnType<typeof setTimeout>>(undefined);

  const all = useMemo(() => allEntries(pane), [pane.entries, pane.extra]);
  const hiddenCount = useMemo(() => all.filter((entry) => entry.hidden).length, [all]);
  const rows = useMemo(() => {
    const text = pane.filter.toLowerCase();
    const seen = all.filter(
      (entry) =>
        (pane.hidden || !entry.hidden) &&
        // A game is found by its name as well as by its number.
        (entry.name.toLowerCase().includes(text) ||
          titleOf(titles, pane.path, entry.name)?.toLowerCase().includes(text)),
    );
    return sortEntries(seen, pane.sort, pane.ascending, pane.weights);
  }, [all, titles, pane.path, pane.filter, pane.hidden, pane.sort, pane.ascending, pane.weights]);

  const gallery = pane.view === 'gallery';
  const across = gallery ? Math.max(1, Math.floor((box.width - 16) / TILE.width)) : 1;
  const step = gallery ? TILE.height : ROW;
  const total = Math.ceil(rows.length / across) * step;

  useEffect(() => {
    const element = list.current;
    if (!element) return;
    const watch = new ResizeObserver(() =>
      setBox({ width: element.clientWidth, height: element.clientHeight }),
    );
    watch.observe(element);
    return () => watch.disconnect();
  }, []);

  useEffect(() => {
    list.current?.scrollTo({ top: 0 });
  }, [tab.id, side, pane.path]);

  useEffect(() => {
    const element = list.current;
    const index = rows.findIndex((entry) => entry.name === pane.focus);
    if (!element || index < 0) return;
    const top = Math.floor(index / across) * step;
    if (top < element.scrollTop) element.scrollTop = top;
    else if (top + step > element.scrollTop + element.clientHeight)
      element.scrollTop = top + step - element.clientHeight;
  }, [pane.focus, rows, across, step]);

  const patch = (change: Parameters<typeof patchPane>[2]) => patchPane(tab.id, side, change);
  const target = (entry: Entry) => ({
    side,
    tab: tab.id,
    entry,
    path: joinPath(side, pane.path, entry.name),
  });

  const select = (entry: Entry, event: typeof plainClick) => {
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

  const openMenu = (event: MouseEvent, items: Items) => {
    event.preventDefault();
    const spot = event.currentTarget.getBoundingClientRect();
    // From a button, the menu hangs under it.
    const hangs = event.type === 'click';
    const [x, y] = hangs ? [spot.left, spot.bottom + 4] : [event.clientX, event.clientY];
    set({ side: bank, menu: { x, y, items } });
  };

  const showMenu = (event: MouseEvent, entry?: Entry) => {
    if (entry && !pane.selected.has(entry.name)) select(entry, plainClick);
    // Read again: the selection just changed.
    openMenu(event, entry ? itemMenu(targets(tab.id, side)) : folderMenu());
  };

  const newItems = (): Items => [
    { label: t('newFolder'), run: () => create(tab.id, side, 'folder') },
    { label: t('newFile'), run: () => create(tab.id, side, 'file') },
    ...(clipboard ? [{ label: t('paste'), shortcut: 'Ctrl V', run: () => paste(tab.id, side) }] : []),
    { label: t('pasteContent'), run: () => void pasteFromSystem(tab.id, side) },
  ];

  const folderMenu = (): Items => [
    ...newItems(),
    null,
    { label: t('refresh'), shortcut: 'F5', run: () => void load(tab.id, side) },
    { label: t('goTo'), shortcut: 'Ctrl L', run: askPath },
    { label: t('copyPath'), run: () => void copyPath(pane.path) },
    { label: t('weigh'), run: () => void weighFolders(tab.id, side) },
    null,
    { label: t('selectLike'), shortcut: 'Ctrl Shift A', run: () => selectByName(tab.id, side) },
    { label: t('invertSelection'), shortcut: 'Ctrl I', run: () => invertSelection(tab.id, side) },
    ...(pane.future.length > 0
      ? [{ label: t('forward'), shortcut: 'Alt →', run: () => travel(tab.id, side, 'forward') }]
      : []),
    ...(remote
      ? [
          null,
          {
            label: t('findHidden'),
            run: () => openDialog({ kind: 'search', tab: tab.id, hidden: true }),
          },
          { label: t('deepLook'), run: () => openDialog({ kind: 'deepLook', tab: tab.id }) },
          { label: t('openTrash'), run: () => void openTrash(tab.id) },
        ]
      : []),
  ];

  const itemMenu = (chosen: ReturnType<typeof targets>): Items => {
    const one = chosen.length === 1 ? chosen[0] : null;
    const file = one && !isFolder(one.entry) ? one : null;
    const link = one && linkOf(one);
    const allFiles = chosen.every((item) => !isFolder(item.entry));
    const outside = file && !mobile;
    const zip = file && /\.zip$/i.test(file.entry.name) ? file : null;
    const texts = textsOf(page, bank, chosen);
    const grows = file && remote && /log|\.(txt|out|err|csv)$/i.test(file.entry.name) ? file : null;
    return [
      { label: t(sendLabel), shortcut: 'Ctrl ⏎', run: () => transferSelection(page.id, bank) },
      ...(one ? [{ label: t(file ? 'view' : 'open'), shortcut: '⏎', run: () => void openEntry(one) }] : []),
      ...(outside && remote ? [{ label: t('editOutside'), run: () => void editOutside(file) }] : []),
      ...(outside && !remote
        ? [{ label: t('openWithSystem'), run: () => void openOutside({ path: file.path }) }]
        : []),
      ...(link
        ? [
            { label: t('openLink'), run: () => void openOutside({ url: link }) },
            { label: t('copyLink'), run: () => void copyPath(link) },
          ]
        : []),
      null,
      ...(allFiles
        ? [{ label: t('phone'), run: () => openDialog({ kind: 'phone', items: chosen, into: null }) }]
        : []),
      ...(zip
        ? [{ label: t('unpack'), run: () => unpack(zip) }]
        : remote
          ? [{ label: t('pack'), run: () => pack(chosen) }]
          : []),
      ...(texts ? [{ label: t('texts'), run: () => openDialog({ kind: 'texts', ...texts }) }] : []),
      ...(grows ? [{ label: t('follow'), run: () => openDialog({ kind: 'follow', target: grows }) }] : []),
      ...(one ? [{ label: t(noteOf(one) ? 'noteChange' : 'noteEdit'), run: () => askNote(one) }] : []),
      null,
      { label: t('copy'), shortcut: 'Ctrl C', run: () => take(chosen, false) },
      { label: t('cut'), shortcut: 'Ctrl X', run: () => take(chosen, true) },
      ...(!remote || allFiles ? [{ label: t('duplicate'), run: () => void duplicate(chosen) }] : []),
      ...(one ? [{ label: t('copyPath'), run: () => void copyPath(one.path) }] : []),
      null,
      one
        ? { label: t('rename'), shortcut: 'F2', run: () => rename(one) }
        : { label: t('batchTitle'), shortcut: 'F2', run: () => renameMany(chosen) },
      ...(remote && session.info.canChmod
        ? [
            {
              label: t('changeRights'),
              run: () => careful(chosen, () => openDialog({ kind: 'rights', tab: tab.id, targets: chosen })),
            },
          ]
        : []),
      { label: t('delete'), shortcut: t('keyDelete'), danger: true, run: () => remove(chosen) },
      null,
      { label: t('info'), shortcut: 'Alt ⏎', run: () => showInfo(chosen) },
    ];
  };

  const renameMany = (chosen: ReturnType<typeof targets>) =>
    careful(chosen, () => openDialog({ kind: 'batch', tab: tab.id, targets: chosen }));

  const showInfo = (chosen: ReturnType<typeof targets>) =>
    openDialog({ kind: 'info', tab: tab.id, targets: chosen });

  /** What the left bank shows: this computer, or a server that is open or saved. */
  const sourceMenu = (): Items => {
    const { tabs, profiles } = get();
    const open = tabs.filter((item) => item.id !== page.id);
    const ids = new Set(tabs.map((item) => item.session.profile.id));
    const closed = profiles.filter((profile) => !ids.has(profile.id));
    return [
      {
        label: t('thisComputer'),
        checked: !page.across,
        run: () => patchTab(page.id, { across: null }),
      },
      null,
      ...open.map((item) => ({
        label: label(item.session.profile),
        checked: page.across === item.id,
        run: () => patchTab(page.id, { across: item.id }),
      })),
      null,
      ...closed.map((profile) => ({
        label: t('openHere', { name: label(profile) }),
        run: () => void connect(profile, { across: page.id }),
      })),
      ...(open.length + closed.length === 0
        ? [{ label: t('addAnother'), run: () => set({ active: 'home' }) }]
        : []),
    ];
  };

  const favorites = remote ? favoritesOf(tab.id, side) : localFavorites;
  const favorite = favorites.includes(pane.path);
  const favoriteMenu = (): Items => [
    {
      label: t(favorite ? 'removeFavorite' : 'addFavorite'),
      run: () => toggleFavorite(tab.id, side, pane.path),
    },
    null,
    ...favorites.map((path) => ({
      label: path,
      checked: path === pane.path,
      run: () => void go(tab.id, side, path),
    })),
  ];

  const askPath = () =>
    openDialog({
      kind: 'ask',
      title: t('goTo'),
      help: remote ? t('goToHelp') : undefined,
      label: t('path'),
      value: pane.path,
      confirm: t('open'),
      done: (path) => void go(tab.id, side, path),
    });

  const onKeyDown = (event: KeyboardEvent) => {
    const index = rows.findIndex((entry) => entry.name === pane.focus);
    const jump = Math.max(1, Math.floor(box.height / step) - 1) * across;
    const steps: Record<string, number> = {
      ArrowDown: index + across,
      ArrowUp: index - across,
      ...(gallery && { ArrowRight: index + 1, ArrowLeft: index - 1 }),
      PageDown: index + jump,
      PageUp: index - jump,
      Home: 0,
      End: rows.length - 1,
    };
    const control = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    const chosen = () => targets(tab.id, side);
    if (event.altKey && event.key === 'ArrowLeft') travel(tab.id, side, 'back');
    else if (event.altKey && event.key === 'ArrowRight') travel(tab.id, side, 'forward');
    else if (event.altKey && event.key === 'ArrowUp') goUp(tab.id, side);
    else if (event.altKey && event.key === 'Enter' && chosen().length > 0) showInfo(chosen());
    else if (event.key in steps && rows.length > 0) {
      const next = rows[Math.min(rows.length - 1, Math.max(0, steps[event.key]))];
      select(next, { ...plainClick, shiftKey: event.shiftKey });
    } else if (event.key === 'Enter' && control) transferSelection(page.id, bank);
    else if (event.key === 'Enter' && index >= 0) void openEntry(target(rows[index]));
    else if (event.key === ' ' && index >= 0) {
      // A glance: the content of a file, or the weight of a folder.
      if (isFolder(rows[index])) showInfo([target(rows[index])]);
      else void openEntry(target(rows[index]));
    } else if (event.key === 'Backspace') goUp(tab.id, side);
    else if (event.key === 'F2' && chosen().length > 1) renameMany(chosen());
    else if (event.key === 'F2' && index >= 0) rename(target(rows[index]));
    else if (event.key === 'Delete') remove(chosen(), event.shiftKey);
    else if (event.key === 'F5') void load(tab.id, side);
    else if (control && event.shiftKey && key === 'a') selectByName(tab.id, side);
    else if (control && key === 'i') invertSelection(tab.id, side);
    else if (control && key === 'a') patch({ selected: new Set(rows.map((entry) => entry.name)) });
    else if (control && (key === 'c' || key === 'x')) take(chosen(), key === 'x');
    else if (control && key === 'v') {
      // The system answers with a paste event, which knows what was copied last. Not all of them do.
      pasting.current = setTimeout(() => {
        if (clipboard) paste(tab.id, side);
        else void pasteFromSystem(tab.id, side);
      }, 250);
      return;
    } else if (control && key === 'z') undoLast(tab.id, side);
    else if (control && key === 'h') patch({ hidden: !pane.hidden });
    else if (control && key === 'l') askPath();
    else if (event.key === 'Escape') patch({ selected: new Set(), filter: '' });
    else if (event.key.length === 1 && !control && !event.altKey && /\S/.test(event.key)) {
      // Typing jumps to the next name that starts with this letter.
      const after = [...rows.slice(index + 1), ...rows.slice(0, index + 1)];
      const hit = after.find((entry) => entry.name.toLowerCase().startsWith(key));
      if (hit) select(hit, plainClick);
      return;
    } else return;
    event.preventDefault();
  };

  const onPaste = (event: ClipboardEvent) => {
    event.preventDefault();
    clearTimeout(pasting.current);
    const { files, items } = event.clipboardData;
    const text = event.clipboardData.getData('text/plain');
    // Something else was copied since, in another program: it is the one people expect.
    const same = clipboard?.words == null || clipboard.words === text.replaceAll('\r\n', '\n');
    if (clipboard && (same || items.length === 0)) paste(tab.id, side);
    else pasteContent(tab.id, side, [...files], text);
  };

  // A finger scrolls, opens and picks; a mouse selects and drags.
  const press = (event: PointerEvent, entry: Entry) => {
    if (event.pointerType === 'touch') {
      hold.current = setTimeout(() => {
        hold.current = undefined;
        select(entry, { ...plainClick, ctrlKey: true });
      }, 450);
      return;
    }
    if (event.button !== 0) return;
    undecided.current = pane.selected.has(entry.name);
    if (!undecided.current) select(entry, event);
    beginDrag(event.nativeEvent, page.id, bank);
  };

  const click = (event: MouseEvent, entry: Entry) => {
    if ((event.nativeEvent as globalThis.PointerEvent).pointerType !== 'touch') {
      if (undecided.current) select(entry, event);
      return;
    }
    // The long press already did its work.
    if (hold.current === undefined) return;
    clearTimeout(hold.current);
    if (isFolder(entry) && pane.selected.size === 0) void openEntry(target(entry));
    else select(entry, { ...plainClick, ctrlKey: true });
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

  const first = Math.max(0, Math.floor(scroll / step) - 6) * across;
  const last = Math.min(rows.length, (Math.ceil((scroll + box.height) / step) + 6) * across);
  const chosen = all.filter((entry) => pane.selected.has(entry.name));
  const chosenSize = formatSize(
    chosen.reduce((sum, entry) => sum + (isFolder(entry) ? 0 : entry.size), 0),
    lang,
  );
  const path = crumbs(side, pane.path);
  const problem = pane.error && explain(lang, pane.error.code);
  const spots = places.filter((place) => place.path !== '/' || place.id === 'drive');
  const name = remote ? label(session.profile) : t('thisComputer');
  const sendLabel: Key = page.across ? 'copyAcross' : bank === 'local' ? 'send' : 'get';

  return (
    <section
      className={`pane ${side} bank-${bank}${focused ? ' focused' : ''}`}
      onPointerDown={() => set({ side: bank })}
      onMouseUp={(event) => {
        // The two buttons on the side of a mouse.
        if (event.button === 3) travel(tab.id, side, 'back');
        if (event.button === 4) travel(tab.id, side, 'forward');
      }}
      data-bank={bank}
      style={remote && session.profile.color ? { '--mark': session.profile.color } : undefined}
    >
      <header className="pane-head">
        <h2>
          {bank === 'local' ? (
            <button
              className="source"
              aria-haspopup="menu"
              title={t('chooseSource')}
              onClick={(event) => openMenu(event, sourceMenu())}
            >
              <span className="cut">{name}</span>
              <Icon name="down" size={16} />
            </button>
          ) : (
            <span className="cut">{name}</span>
          )}
        </h2>
        {remote && session.readOnly && (
          <button
            className="chip locked"
            title={t('lockChip')}
            aria-label={t('lockChip')}
            onClick={() =>
              openDialog({
                kind: 'confirm',
                title: t('unlockTitle'),
                help: t('unlockHelp'),
                confirm: t('unlock'),
                done: () => void setReadOnly(tab.id, false),
              })
            }
          >
            <Icon name="lock" size={15} />
            {t('locked')}
          </button>
        )}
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
          aria-label={t('goBack')}
          title={`${t('goBack')} (Alt ←)`}
          disabled={pane.past.length === 0}
          onClick={() => travel(tab.id, side, 'back')}
        >
          <Icon name="left" />
        </button>
        <button
          className="round"
          aria-label={t('up')}
          title={t('up')}
          disabled={parentPath(side, pane.path) === null}
          onClick={() => goUp(tab.id, side)}
        >
          <Icon name="up" />
        </button>
        <Crumbs parts={path} choose={(folder) => void go(tab.id, side, folder)} />
        <button
          className={favorite ? 'round starred' : 'round'}
          aria-label={t('favorites')}
          aria-haspopup="menu"
          title={t('favorites')}
          onClick={(event) => openMenu(event, favoriteMenu())}
        >
          <Icon name="star" />
        </button>
        <button
          className="round"
          aria-label={t('refresh')}
          title={`${t('refresh')} (${keyText('F5')})`}
          onClick={() => void load(tab.id, side)}
        >
          <Icon name="refresh" />
        </button>
        <button
          className="round"
          aria-label={t('moreActions')}
          aria-haspopup="menu"
          title={t('moreActions')}
          onClick={(event) =>
            openMenu(
              event,
              chosen.length > 0 ? [...itemMenu(targets(tab.id, side)), null, ...newItems()] : folderMenu(),
            )
          }
        >
          <Icon name="dots" />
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
          title={`${t(pane.hidden ? 'hideHidden' : 'showHidden')} (${keyText('Ctrl H')})`}
          onClick={() => patch({ hidden: !pane.hidden })}
        >
          <Icon name="lantern" />
          <span>{t(pane.hidden ? 'hiddenShown' : 'hiddenOff')}</span>
        </button>
        {remote && (
          <button className="soft deeper" onClick={() => openDialog({ kind: 'deepLook', tab: tab.id })}>
            {t('deepLook')}
          </button>
        )}
        <button
          className="soft view"
          aria-label={t(gallery ? 'asList' : 'asGallery')}
          title={t(gallery ? 'asList' : 'asGallery')}
          onClick={() => patch({ view: gallery ? 'list' : 'gallery' })}
        >
          <Icon name={gallery ? 'list' : 'gallery'} />
        </button>
      </div>

      <div className={total > box.height ? 'columns scrolls' : 'columns'}>
        {header('name', t('name'))}
        {header('size', t('size'))}
        {header('mtime', t('modified'))}
        {remote && header('mode', t('rights'))}
      </div>

      <div
        className={`list${pane.loading ? ' loading' : ''}${gallery ? ' tiles' : ''}`}
        ref={list}
        tabIndex={0}
        role="listbox"
        aria-multiselectable="true"
        aria-label={name}
        aria-busy={pane.loading}
        onScroll={(event) => setScroll(event.currentTarget.scrollTop)}
        onKeyDown={onKeyDown}
        onPaste={onPaste}
        onContextMenu={(event) => {
          patch({ selected: new Set() });
          showMenu(event);
        }}
        onClick={(event) => {
          if (!(event.target as Element).closest('.row')) patch({ selected: new Set() });
        }}
      >
        {!remote && mustAllowFiles() ? (
          <div className="empty">
            <strong>{t('allowFiles')}</strong>
            <p>{t('allowFilesHelp')}</p>
            <button className="main" onClick={allowFiles}>
              {t('allowFiles')}
            </button>
          </div>
        ) : problem ? (
          <div className="empty">
            <strong>{problem.title}</strong>
            <p>{problem.help}</p>
            {pane.error?.message && <code>{exactAnswer(lang, pane.error.message)}</code>}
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
                {remote && !mobile && <p>{t('emptyRemoteHelp')}</p>}
              </>
            )}
          </div>
        ) : (
          <div className="rows" style={{ height: total }}>
            {rows.slice(first, last).map((entry, place) => {
              const index = first + place;
              const top = Math.floor(index / across) * step;
              const width = 100 / across;
              const folder = isFolder(entry);
              const title = titleOf(titles, pane.path, entry.name);
              const note = notes?.[joinPath(side, pane.path, entry.name)];
              const kind = `${entry.hidden ? ' hidden-item' : ''}${pane.focus === entry.name ? ' at' : ''}`;
              return (
                <div
                  key={entry.name}
                  role="option"
                  aria-selected={pane.selected.has(entry.name)}
                  className={`${gallery ? 'row tile' : 'row'}${kind}`}
                  style={
                    gallery
                      ? { top, height: step, left: `${(index % across) * width}%`, width: `${width}%` }
                      : { top, height: step }
                  }
                  data-bank={folder ? bank : undefined}
                  data-folder={folder ? joinPath(side, pane.path, entry.name) : undefined}
                  title={entry.hidden ? t(`explain_${entry.hidden}` as Key) : undefined}
                  onPointerDown={(event) => press(event, entry)}
                  onPointerCancel={() => clearTimeout(hold.current)}
                  onClick={(event) => click(event, entry)}
                  onDoubleClick={() => !touch.matches && void openEntry(target(entry))}
                  onContextMenu={(event) => {
                    event.stopPropagation();
                    // On a phone, the long press selects instead.
                    if (touch.matches) event.preventDefault();
                    else showMenu(event, entry);
                  }}
                >
                  {gallery && (
                    <Thumb
                      entry={entry}
                      path={target(entry).path}
                      session={remote ? tab.id : null}
                      game={onConsole ? titleId(entry.name) : null}
                    />
                  )}
                  <span className="col-name">
                    {!gallery && <FileIcon entry={entry} />}
                    <span className="cut" title={gallery && title ? entry.name : undefined}>
                      {(gallery && title) || entry.name}
                    </span>
                    {!gallery && title && <span className="title cut">{title}</span>}
                    {!gallery && note && (
                      <span className="note cut" title={note}>
                        <Icon name="note" size={15} />
                        <span className="cut">{note}</span>
                      </span>
                    )}
                    {!gallery && entry.target && <span className="to cut">{entry.target}</span>}
                    {!gallery && entry.hidden && entry.hidden !== 'dot' && (
                      <span className="tag">{t(`tag_${entry.hidden}` as Key)}</span>
                    )}
                  </span>
                  <span className="col-size">
                    {folder
                      ? entry.name in pane.weights
                        ? formatSize(pane.weights[entry.name], lang)
                        : pane.weighing && '…'
                      : entry.hidden === 'closed'
                        ? ''
                        : formatSize(entry.size, lang)}
                  </span>
                  {!gallery && <span className="col-mtime">{formatDate(entry.mtime, lang)}</span>}
                  {!gallery && remote && <span className="col-mode">{formatMode(entry.mode)}</span>}
                </div>
              );
            })}
          </div>
        )}
      </div>

      <footer className="pane-foot">
        <span className="cut">
          {chosen.length > 0 && chosen.every(isFolder)
            ? t('selectedFolder', { count: chosen.length })
            : chosen.length > 0
              ? t('selected', { count: chosen.length, size: chosenSize })
              : t('items', { count: rows.length })}
          {hiddenCount > 0 && <span className="lit">{t('hiddenCount', { count: hiddenCount })}</span>}
        </span>
        {pane.space && (
          <span className="room" title={pane.space.total ? formatSize(pane.space.total, lang) : undefined}>
            {pane.space.total !== null && pane.space.total > 0 && (
              <meter
                aria-hidden="true"
                max={1}
                high={0.9}
                optimum={0}
                value={1 - pane.space.free / pane.space.total}
              />
            )}
            {t('free', { size: formatSize(pane.space.free, lang) })}
          </span>
        )}
      </footer>
    </section>
  );
}

/** The folders above this one. When there are too many, the end shows and the start is a scroll away. */
function Crumbs({
  parts,
  choose,
}: {
  parts: { name: string; path: string }[];
  choose: (path: string) => void;
}) {
  const row = useRef<HTMLDivElement>(null);
  const [cut, setCut] = useState(false);
  const here = parts.at(-1)?.path;
  useLayoutEffect(() => {
    const box = row.current!;
    const showEnd = () => {
      box.scrollLeft = box.scrollWidth;
      setCut(box.scrollLeft > 0);
    };
    showEnd();
    const watch = new ResizeObserver(showEnd);
    watch.observe(box);
    return () => watch.disconnect();
  }, [here]);
  return (
    <div
      ref={row}
      className={cut ? 'crumbs cut-start' : 'crumbs'}
      onScroll={(event) => setCut(event.currentTarget.scrollLeft > 0)}
      onWheel={(event) => (event.currentTarget.scrollLeft += event.deltaX || event.deltaY)}
    >
      {parts.map((part, index) => (
        <button
          key={part.path}
          title={part.path}
          disabled={index === parts.length - 1}
          onClick={() => choose(part.path)}
        >
          {part.name}
        </button>
      ))}
    </div>
  );
}
