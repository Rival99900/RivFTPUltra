import french from '../../CHANGELOG.fr.md?raw';
import english from '../../CHANGELOG.md?raw';
import { useText } from '../i18n';
import { formatDate } from '../lib/format';
import { closeDialog, useStore } from '../lib/store';
import { installUpdate, openStore, stores } from '../lib/update';
import { newerThan, newsFromChangelog, type News } from '../lib/versions';
import { Icon } from '../parts/Icon';
import { Markdown } from '../parts/Markdown';
import { Modal } from './Modal';

function NewsList({ news }: { news: News[] }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  return (
    <div className="news" tabIndex={0}>
      {news.map(({ version, notes, at }) => (
        <article key={version}>
          <header>
            <strong>{t('versionNumber', { version })}</strong>
            {at && <small>{formatDate(at, lang)}</small>}
          </header>
          <Markdown text={notes} />
        </article>
      ))}
    </div>
  );
}

/** What a new version brings, and the button that installs it here. */
export function UpdateDialog() {
  const t = useText();
  const update = useStore((state) => state.update);
  const mine = useStore((state) => state.version);
  const moving = useStore((state) =>
    Object.values(state.jobs).some((job) => ['running', 'waiting'].includes(job.state)),
  );
  if (!update) return null;
  const { version, news, state, percent, how } = update;
  const busy = state === 'busy';
  return (
    <Modal title={t('updateTitle')} size="medium" onSubmit={() => void installUpdate()}>
      <p className="versions">
        <span>{mine}</span>
        <Icon name="right" size={16} />
        <strong>{version}</strong>
      </p>
      <NewsList news={news} />
      {how === 'ios' && <p className="hint">{t('updateIphone')}</p>}
      {moving && how !== 'ios' && <p className="hint">{t('updateBusyHelp')}</p>}
      {busy && (
        <div className="line" role="status">
          <progress max={100} value={percent || undefined} aria-label={t('updateTitle')} />
          <span>{percent < 100 ? `${percent} %` : t('updateInstalling')}</span>
        </div>
      )}
      <footer>
        <button type="button" className="soft" onClick={closeDialog}>
          {t(busy ? 'close' : 'later')}
        </button>
        {how === 'ios' ? (
          Object.entries(stores).map(([name, scheme]) => (
            <button key={name} type="button" className="main" onClick={() => void openStore(scheme)}>
              {name}
            </button>
          ))
        ) : (
          <button className="main" disabled={busy}>
            {t(how === 'page' ? 'updatePage' : 'updateNow')}
          </button>
        )}
      </footer>
    </Modal>
  );
}

/** The changelog that travels with the app: it needs no connection. */
export function NewsDialog({ since }: { since?: string }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const all = newsFromChangelog(lang === 'fr' ? french : english);
  const news = since ? all.filter((item) => newerThan(item.version, since)) : all;
  return (
    <Modal title={t(since ? 'updateDone' : 'whatsNew')} size="medium">
      <NewsList news={news.length > 0 ? news : all.slice(0, 1)} />
      <footer>
        <button type="button" className="main" onClick={closeDialog}>
          {t('close')}
        </button>
      </footer>
    </Modal>
  );
}
