import { getCurrentWebview } from '@tauri-apps/api/webview';
import { isTauri } from '@tauri-apps/api/core';
import { lazy, Suspense, useEffect, useRef } from 'react';
import { Conflicts } from './dialogs/Conflicts';
import { FollowDialog } from './dialogs/Follow';
import { ChangesDialog, HealthDialog, RecentDialog, TwinsDialog } from './dialogs/Insight';
import { Finished } from './dialogs/Finished';
import { Keep } from './dialogs/Keep';
import { OneClickDialog } from './dialogs/OneClick';
import { Palette } from './dialogs/Palette';
import { PhoneDialog } from './dialogs/Phone';
import { Batch } from './dialogs/Batch';
import { SettingsDialog, Shortcuts } from './dialogs/Settings';
import { Ask, Confirm, Identity, Rights } from './dialogs/Simple';
import { Info } from './dialogs/Info';
import { Spots } from './dialogs/Spots';
import { SpeedDialog } from './dialogs/Speed';
import { Texts } from './dialogs/Texts';
import { Toolbox } from './dialogs/Toolbox';
import { NewsDialog, UpdateDialog } from './dialogs/Update';
import { Work } from './dialogs/Work';
import { Compare, DeepLook, Search, ServerDialog, UsageDialog } from './dialogs/Tools';
import { exactAnswer, useText } from './i18n';
import type { Key } from './i18n/en';
import { toggleAlarm } from './lib/alarm';
import {
  attempt,
  closeTab,
  dismiss,
  duplicateTab,
  isConsole,
  label,
  load,
  stepTab,
  toggleLive,
  transfer,
} from './lib/actions';
import { bankOf, findTab, get, keyText, openDialog, set, useStore, type Dialog, type Tab } from './lib/store';
import { runDue } from './lib/saved';
import type { Side } from './lib/types';
import { goBack, keepAwake } from './lib/phone';
import { useTaskbar } from './lib/taskbar';
import { checkUpdate, greet } from './lib/update';
import { applyZoom, stepZoom } from './lib/zoom';
import { Dock } from './parts/Dock';
import { Home } from './parts/Home';
import { Icon, type IconName } from './parts/Icon';
import { Pane } from './parts/Pane';
import { River } from './parts/River';
import { TopBar } from './parts/TopBar';

// The editor is the heaviest part, and most visits do not need it.
const Editor = lazy(() => import('./dialogs/Editor'));

export function App() {
  const settings = useStore((state) => state.settings);
  const active = useStore((state) => state.active);
  const tab = useStore((state) => state.tabs.find((item) => item.id === state.active));
  const dialogs = useStore((state) => state.dialogs);
  const jobs = useStore((state) => state.jobs);
  const conflicts = Object.values(jobs).filter((job) => job.state === 'conflict');

  useEffect(() => {
    document.documentElement.lang = settings.lang;
    document.documentElement.dataset.theme = settings.theme;
  }, [settings]);
  useEffect(() => applyZoom(settings.zoom), [settings.zoom]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // F5 would reload the page of the window.
      if (event.key === 'F5') event.preventDefault();
      if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
      const { active: page, tabs, dialogs: open } = get();
      const key = event.key.toLowerCase();
      const actions: Record<string, () => void> = {
        k: () => openDialog({ kind: 'palette' }),
        t: () => set({ active: 'home' }),
        w: () => page !== 'home' && closeTab(page),
        d: () => page !== 'home' && void duplicateTab(page),
        tab: () => stepTab(event.shiftKey ? -1 : 1),
        '+': () => stepZoom(1),
        '=': () => stepZoom(1),
        '-': () => stepZoom(-1),
        '0': () => stepZoom(0),
      };
      // Ctrl 1 is the list of servers, Ctrl 2 the first page, and so on.
      if (/^[1-9]$/.test(key)) {
        const id = ['home', ...tabs.map((item) => item.id)][Number(key) - 1];
        if (id) actions[key] = () => set({ active: id });
      }
      if (!actions[key]) return;
      event.preventDefault();
      // The size of the text can change in front of any window.
      if (open.length === 0 || '+=-0'.includes(key)) actions[key]();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type !== 'drop' || payload.paths.length === 0) return;
      // Only Windows counts the zoom of the page in this ratio.
      const { platform, settings: now } = get();
      const zoom = platform === 'windows' ? 1 : now.zoom / 100;
      const { x, y } = payload.position.toLogical(window.devicePixelRatio * zoom);
      const spot = document.elementFromPoint(x, y)?.closest('[data-bank]');
      const page = findTab(get().active);
      if (!spot || !page) return;
      const { tab: open, side } = bankOf(page, spot.getAttribute('data-bank') as Side);
      if (side === 'local') return;
      const into = spot.getAttribute('data-folder') ?? open.remote.path;
      const items = payload.paths.map((path) => ({ path, kind: 'file' as const }));
      void transfer(open.id, 'upload', items, into);
    });
    return () => void stop.then((off) => off());
  }, []);

  useTaskbar(jobs);

  const busy = Object.values(jobs).some((job) => job.state === 'running');
  useEffect(() => void keepAwake(busy), [busy]);

  const ready = useStore((state) => state.ready);
  // The tasks that start on their own, for as long as the app is open.
  useEffect(() => {
    if (!ready) return;
    const first = setTimeout(() => void runDue(), 4000);
    const timer = setInterval(() => void runDue(), 60_000);
    return () => {
      clearTimeout(first);
      clearInterval(timer);
    };
  }, [ready]);
  useEffect(() => {
    if (ready) greet();
    if (ready && get().settings.updates) void checkUpdate();
    window.rivBack = goBack;
    window.rivResume = () => get().tabs.forEach((page) => void load(page.id, 'local'));
  }, [ready]);

  return (
    <>
      <TopBar />
      {active === 'home' || !tab ? <Home /> : <Workspace page={tab} key={tab.id} />}
      {dialogs.map((dialog, index) => (
        <DialogView dialog={dialog} key={index} />
      ))}
      {conflicts.length > 0 && dialogs.length === 0 && <Conflicts jobs={conflicts} key="conflicts" />}
      <Menu />
      <Toasts />
    </>
  );
}

function Workspace({ page }: { page: Tab }) {
  const t = useText();
  const mobile = useStore((state) => state.mobile);
  const side = useStore((state) => state.side);
  const tool = (kind: 'search' | 'compare' | 'usage' | 'server' | 'spots', icon: IconName, text: Key) => (
    <button aria-label={t(text)} title={t(text)} onClick={() => openDialog({ kind, tab: page.id })}>
      <Icon name={icon} />
      {t(`tool_${kind}`)}
    </button>
  );
  const left = page.across ? findTab(page.across) : undefined;
  const { live } = page;
  return (
    <main className="workspace" data-shown={side}>
      <div className="toolbar">
        {isConsole(page.id) && tool('spots', 'console', 'spots')}
        {tool('search', 'search', 'search')}
        <button
          className="amber"
          aria-label={t('findHidden')}
          title={t('findHidden')}
          onClick={() => openDialog({ kind: 'search', tab: page.id, hidden: true })}
        >
          <Icon name="lantern" />
          {t('tool_hidden')}
        </button>
        {!left && tool('compare', 'tools', 'compare')}
        {tool('usage', 'nas', 'usage')}
        {!left && !mobile && (
          <button
            aria-pressed={live !== null}
            title={live ? `${live.local} → ${live.remote}` : t('liveShort')}
            onClick={() => void toggleLive(page.id)}
          >
            <Icon name="live" />
            {t(live ? 'liveStop' : 'live')}
          </button>
        )}
        {tool('server', 'info', 'serverDetails')}
        {page.alarm && (
          <button aria-pressed title={page.alarm} onClick={() => void attempt(() => toggleAlarm(page.id))}>
            <Icon name="bell" />
            {t('alarmStop')}
          </button>
        )}
        <button className="tools-button" onClick={() => openDialog({ kind: 'toolbox', tab: page.id })}>
          <Icon name="toolbox" />
          {t('toolbox')}
        </button>
      </div>
      {/* A phone shows one bank at a time. */}
      <div className="bank-switch" role="tablist">
        {(['local', 'remote'] as const).map((bank) => (
          <button key={bank} role="tab" aria-selected={side === bank} onClick={() => set({ side: bank })}>
            <Icon name={bank === 'local' && !left ? 'computer' : 'servers'} />
            <span className="cut">
              {bank === 'remote'
                ? label(page.session.profile)
                : left
                  ? label(left.session.profile)
                  : t(mobile ? 'thisPhone' : 'thisComputer')}
            </span>
          </button>
        ))}
      </div>
      <div className="banks">
        <Pane page={page} bank="local" />
        <River page={page} />
        <Pane page={page} bank="remote" />
      </div>
      <Dock />
    </main>
  );
}

function DialogView({ dialog }: { dialog: Dialog }) {
  const tab = useStore((state) =>
    'tab' in dialog ? state.tabs.find((item) => item.id === dialog.tab) : undefined,
  );
  switch (dialog.kind) {
    case 'ask':
      return <Ask dialog={dialog} />;
    case 'confirm':
      return <Confirm dialog={dialog} />;
    case 'identity':
      return <Identity dialog={dialog} />;
    case 'rights':
      return <Rights dialog={dialog} />;
    case 'settings':
      return <SettingsDialog />;
    case 'shortcuts':
      return <Shortcuts />;
    case 'batch':
      return <Batch dialog={dialog} />;
    case 'palette':
      return <Palette />;
    case 'update':
      return <UpdateDialog />;
    case 'news':
      return <NewsDialog since={dialog.since} />;
    case 'work':
      return <Work dialog={dialog} />;
    case 'phone':
      return <PhoneDialog dialog={dialog} />;
    case 'texts':
      return <Texts before={dialog.before} after={dialog.after} />;
    case 'finished':
      return <Finished failed={dialog.failed} />;
    case 'follow':
      return <FollowDialog target={dialog.target} />;
    case 'editor':
      return (
        <Suspense>
          <Editor target={dialog.target} />
        </Suspense>
      );
  }
  if (!tab) return null;
  switch (dialog.kind) {
    case 'deepLook':
      return <DeepLook tab={tab} />;
    case 'search':
      return <Search tab={tab} hidden={dialog.hidden ?? false} />;
    case 'spots':
      return <Spots tab={tab} />;
    case 'info':
      return <Info targets={dialog.targets} />;
    case 'usage':
      return <UsageDialog tab={tab} />;
    case 'compare':
      return <Compare tab={tab} />;
    case 'server':
      return <ServerDialog tab={tab} />;
    case 'toolbox':
      return <Toolbox tab={tab} />;
    case 'changes':
      return <ChangesDialog tab={tab} />;
    case 'recent':
      return <RecentDialog tab={tab} />;
    case 'health':
      return <HealthDialog tab={tab} />;
    case 'twins':
      return <TwinsDialog tab={tab} />;
    case 'oneClick':
      return <OneClickDialog tab={tab} />;
    case 'speed':
      return <SpeedDialog tab={tab} />;
    case 'keep':
      return <Keep tab={tab} />;
  }
}

function Menu() {
  const menu = useStore((state) => state.menu);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!menu || !box.current) return;
    const { width, height } = box.current.getBoundingClientRect();
    box.current.style.left = `${Math.max(8, Math.min(menu.x, window.innerWidth - width - 8))}px`;
    box.current.style.top = `${Math.max(8, Math.min(menu.y, window.innerHeight - height - 8))}px`;
    const before = document.activeElement as HTMLElement | null;
    box.current.querySelector('button')?.focus();
    const close = (event: Event) => {
      if (event instanceof KeyboardEvent && event.key !== 'Escape') return;
      if (event.type === 'pointerdown' && box.current?.contains(event.target as Node)) return;
      set({ menu: null });
    };
    const events = ['pointerdown', 'keydown', 'blur', 'resize'] as const;
    events.forEach((name) => window.addEventListener(name, close));
    return () => {
      events.forEach((name) => window.removeEventListener(name, close));
      before?.focus?.();
    };
  }, [menu]);
  if (!menu) return null;
  // No line at the start, at the end, or twice in a row.
  const items = menu.items.filter(
    (item, index, list) => item || (index > 0 && list[index - 1] && list[index + 1]),
  );
  return (
    <div
      className="menu"
      role="menu"
      ref={box}
      onContextMenu={(event) => event.preventDefault()}
      onKeyDown={(event) => {
        const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
        if (!step) return;
        event.preventDefault();
        const buttons = [...event.currentTarget.querySelectorAll('button')];
        const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
        buttons[(at + step + buttons.length) % buttons.length].focus();
      }}
    >
      {items.map((item, index) =>
        item ? (
          <button
            key={index}
            role="menuitem"
            className={item.danger ? 'danger' : undefined}
            onClick={() => {
              set({ menu: null });
              item.run();
            }}
          >
            <span className="cut">{item.label}</span>
            {item.checked && <Icon name="check" size={16} />}
            {item.shortcut && <kbd>{keyText(item.shortcut)}</kbd>}
          </button>
        ) : (
          <hr key={index} />
        ),
      )}
    </div>
  );
}

function Toasts() {
  const t = useText();
  const toasts = useStore((state) => state.toasts);
  const lang = useStore((state) => state.settings.lang);
  const box = useRef<HTMLDivElement>(null);
  // A popover sits above the open dialogs.
  useEffect(() => {
    box.current?.hidePopover();
    if (toasts.length > 0) box.current?.showPopover();
  }, [toasts]);
  return (
    <div className="toasts" role="status" popover="manual" ref={box}>
      {toasts.map(({ id, tone, title, help, raw, action }) => (
        <div key={id} className={`toast ${tone}`}>
          <Icon name={tone === 'good' ? 'check' : 'info'} />
          <div>
            <strong>{title}</strong>
            {help && <p>{help}</p>}
            {raw &&
              (tone === 'bad' ? (
                <Raw label={t('details')} text={exactAnswer(lang, raw)} />
              ) : (
                <code>{raw}</code>
              ))}
          </div>
          {action && (
            <button
              className="soft"
              onClick={() => {
                dismiss(id);
                action.run();
              }}
            >
              {action.label}
            </button>
          )}
          <button className="round" aria-label={t('close')} onClick={() => dismiss(id)}>
            <Icon name="close" size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}

const Raw = ({ label, text }: { label: string; text: string }) => (
  <details>
    <summary>{label}</summary>
    <code>{text}</code>
  </details>
);
