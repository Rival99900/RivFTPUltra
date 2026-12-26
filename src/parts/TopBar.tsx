import { useText } from '../i18n';
import { closeTab, label } from '../lib/actions';
import { openDialog, set, useStore } from '../lib/store';
import { Icon } from './Icon';
import { Logo } from './Logo';

export function TopBar() {
  const t = useText();
  const tabs = useStore((state) => state.tabs);
  const active = useStore((state) => state.active);
  return (
    <header className="top">
      <div className="brand">
        <Logo />
        <span>RivFTPUltra</span>
      </div>
      <nav className="tabs">
        <button className="tab" aria-current={active === 'home'} onClick={() => set({ active: 'home' })}>
          <Icon name="servers" />
          {t('home')}
        </button>
        {tabs.map(({ id, session }) => (
          <span className="tab-wrap" key={id}>
            <button
              className="tab"
              aria-current={active === id}
              onClick={() => set({ active: id })}
              title={`${session.profile.user}@${session.profile.host}`}
            >
              <Icon name={session.info.encryption ? 'lock' : 'unlock'} />
              <span className="cut">{label(session.profile)}</span>
            </button>
            <button
              className="tab-close"
              aria-label={t('closeTab', { name: label(session.profile) })}
              onClick={() => closeTab(id)}
            >
              <Icon name="close" size={14} />
            </button>
          </span>
        ))}
      </nav>
      <button className="palette-button" onClick={() => openDialog({ kind: 'palette' })}>
        <Icon name="search" size={16} />
        <span>{t('palette')}</span>
        <kbd>Ctrl K</kbd>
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
