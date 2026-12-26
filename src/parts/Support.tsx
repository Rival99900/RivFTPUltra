import { useText } from '../i18n';
import { openLink } from '../lib/actions';
import { useStore } from '../lib/store';
import { Icon } from './Icon';
import { Logo } from './Logo';

/** The way to say thank you, always one click away on the first page. */
export function KofiButton() {
  const t = useText();
  return (
    <button type="button" className="kofi" onClick={() => void openLink('kofi')}>
      <Icon name="cup" />
      {t('support')}
    </button>
  );
}

/** At the end of the settings: who made the app, and how to help. */
export function SupportCard() {
  const t = useText();
  const version = useStore((state) => state.version);
  return (
    <section className="support">
      <Logo size={52} />
      <div>
        <h3>{t('supportTitle')}</h3>
        <p>{t('supportHelp')}</p>
        <small>{t('versionBy', { version })}</small>
      </div>
      <div className="support-actions">
        <KofiButton />
        <button type="button" className="outline" onClick={() => void openLink('github')}>
          <Icon name="code" />
          {t('sourceCode')}
        </button>
      </div>
    </section>
  );
}
