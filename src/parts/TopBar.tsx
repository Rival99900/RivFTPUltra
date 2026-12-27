import { useEffect, useRef, type MouseEvent } from 'react';
import { useText } from '../i18n';
import { closeTab, connect, duplicateTab, label } from '../lib/actions';
import { keyText, openDialog, set, useStore, type Tab } from '../lib/store';
import { Icon } from './Icon';
import { Logo } from './Logo';

export function TopBar() {
  const t = useText();
  const { tabs, active, profiles, update } = useStore();
  const row = useRef<HTMLElement>(null);

  useEffect(() => {
    row.current
      ?.querySelector('[aria-current="true"]')
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [active, tabs.length]);

  /** What a new page can hold: the page in front of us once more, or a saved server. */
  const newPage = (event: MouseEvent) => {
    const { left, bottom } = event.currentTarget.getBoundingClientRect();
    const current = tabs.find((tab) => tab.id === active);
    if (!current && profiles.length === 0) return set({ active: 'home' });
    const items = [
      ...(current
        ? [
            {
              label: t('duplicatePage', { name: label(current.session.profile) }),
              shortcut: 'Ctrl D',
              run: () => void duplicateTab(current.id),
            },
            null,
          ]
        : []),
      ...[...profiles]
        .sort((a, b) => b.lastUsed - a.lastUsed)
        .slice(0, 12)
        .map((profile) => ({ label: label(profile), run: () => void connect(profile) })),
      null,
      { label: t('newConnection'), shortcut: 'Ctrl T', run: () => set({ active: 'home' }) },
    ];
    set({ menu: { x: left, y: bottom + 4, items } });
  };

  const pageMenu = (event: MouseEvent, { id, session }: Tab) => {
    event.preventDefault();
    const items = [
      {
        label: t('duplicatePage', { name: label(session.profile) }),
        run: () => void duplicateTab(id),
      },
      { label: t('closePage'), shortcut: 'Ctrl W', run: () => closeTab(id) },
      ...(tabs.length > 1
        ? [
            {
              label: t('closeOthers'),
              run: () => tabs.filter((tab) => tab.id !== id).forEach((tab) => closeTab(tab.id)),
            },
          ]
        : []),
    ];
    set({ menu: { x: event.clientX, y: event.clientY, items } });
  };

  return (
    <header className="top">
      <button className="brand" onClick={() => set({ active: 'home' })} tabIndex={-1} aria-hidden="true">
        <Logo />
        <span>RivFTPUltra</span>
      </button>
      <nav className="tabs" ref={row}>
        <button className="tab" aria-current={active === 'home'} onClick={() => set({ active: 'home' })}>
          <Icon name="servers" />
          <span>{t('home')}</span>
        </button>
        {tabs.map((tab) => {
          const { id, session, live } = tab;
          const name = label(session.profile);
          return (
            <span
              className={session.profile.color ? 'tab-wrap marked' : 'tab-wrap'}
              style={{ '--mark': session.profile.color || undefined }}
              key={id}
            >
              <button
                className="tab"
                aria-current={active === id}
                onClick={() => set({ active: id })}
                onAuxClick={(event) => event.button === 1 && closeTab(id)}
                onContextMenu={(event) => pageMenu(event, tab)}
                title={`${session.profile.user}@${session.profile.host}`}
              >
                <Icon name={live ? 'live' : session.info.encryption ? 'lock' : 'unlock'} />
                <span className="cut">{name}</span>
              </button>
              <button className="tab-close" aria-label={t('closeTab', { name })} onClick={() => closeTab(id)}>
                <Icon name="close" size={14} />
              </button>
            </span>
          );
        })}
      </nav>
      <button
        className="round new-page"
        aria-label={t('newPage')}
        aria-haspopup="menu"
        title={t('newPage')}
        onClick={newPage}
      >
        <Icon name="plus" />
      </button>
      <span className="space" />
      {update && (
        <button
          className="update-button"
          title={t('updateTitle')}
          aria-label={t('updateTo', { version: update.version })}
          onClick={() => openDialog({ kind: 'update' })}
        >
          <Icon name="update" size={16} />
          <span>
            {update.state === 'busy' ? `${update.percent} %` : t('updateTo', { version: update.version })}
          </span>
        </button>
      )}
      <button
        className="palette-button"
        aria-label={t('palette')}
        onClick={() => openDialog({ kind: 'palette' })}
      >
        <Icon name="search" size={16} />
        <span>{t('palette')}</span>
        <kbd>{keyText('Ctrl K')}</kbd>
      </button>
      <button
        className="round"
        aria-label={t('settings')}
        title={t('settings')}
        onClick={() => openDialog({ kind: 'settings' })}
      >
        <Icon name="settings" />
      </button>
    </header>
  );
}
