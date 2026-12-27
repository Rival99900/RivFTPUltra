import { useEffect, useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { complain, copyPath, load, shareListeners, type ShareNews } from '../lib/actions';
import { call } from '../lib/engine';
import { formatSize } from '../lib/format';
import { useStore, type Dialog } from '../lib/store';
import { Icon } from '../parts/Icon';
import { Modal } from './Modal';

/** The dark squares of a QR code, as one drawing. */
function Qr({ rows, label }: { rows: string[]; label: string }) {
  const path = rows
    .flatMap((row, y) =>
      [...row.matchAll(/1+/g)].map((hit) => `M${hit.index} ${y}h${hit[0].length}v1h-${hit[0].length}z`),
    )
    .join('');
  // Cameras need an empty border, and black on white whatever the theme is.
  return (
    <svg
      className="qr"
      viewBox={`-3 -3 ${rows.length + 6} ${rows.length + 6}`}
      role="img"
      aria-label={label}
      shapeRendering="crispEdges"
    >
      <rect x={-3} y={-3} width="100%" height="100%" fill="#fff" />
      <path d={path} fill="#000" />
    </svg>
  );
}

/** Files leave for a phone, or arrive from it, through a page of the home network. */
export function PhoneDialog({ dialog }: { dialog: Extract<Dialog, { kind: 'phone' }> }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const [page, setPage] = useState<{ url: string; code: string[] } | null>(null);
  const [failed, setFailed] = useState(false);
  const [news, setNews] = useState<ShareNews[]>([]);
  const { items, into } = dialog;

  useEffect(() => {
    const id = crypto.randomUUID();
    const words = {
      lang,
      title: t('pageTitle'),
      help: t('pageHelp'),
      get: t('pageGet'),
      send: t('pageSend'),
      choose: t('pageChoose'),
      done: t('pageDone'),
      failed: t('pageFailed'),
    };
    const place = ({ tab, side, path }: { tab: string; side: string; path: string }) => ({
      session: side === 'remote' ? tab : null,
      path,
    });
    shareListeners.set(id, (step) => {
      if (step.step === 'failed') complain(step.error);
      if (step.step === 'received' && into) void load(into.tab, into.side);
      // A file has one line, which follows it.
      setNews((before) => [
        ...before.filter((item) => item.name !== step.name || (step.step === 'seen' && item.step !== 'seen')),
        step,
      ]);
    });
    call<{ url: string; code: string[] }>('share.start', {
      id,
      items: items.map((item) => ({ ...place(item), size: item.entry.size })),
      into: into && place(into),
      words,
    }).then(setPage, (error) => {
      complain(error);
      setFailed(true);
    });
    return () => {
      shareListeners.delete(id);
      call('share.stop', { id }).catch(complain);
    };
  }, [items, into, lang]);

  return (
    <Modal title={t(into ? 'phoneReceive' : 'phone')} size="medium">
      <div className="phone">
        {page ? (
          <Qr rows={page.code} label={t('phoneQr')} />
        ) : (
          <div className="qr">{!failed && <progress />}</div>
        )}
        <div>
          <p>{t('phoneScan')}</p>
          {page && (
            <div className="with-button">
              <code>{page.url}</code>
              <button
                type="button"
                className="round"
                aria-label={t('copyLink')}
                title={t('copyLink')}
                onClick={() => void copyPath(page.url)}
              >
                <Icon name="copy" size={16} />
              </button>
            </div>
          )}
          {into && <p className="hint">{t('phoneInto', { path: into.path })}</p>}
          {items.length > 0 && (
            <ul className="info-list">
              {items.map(({ path, entry }) => (
                <li key={path}>
                  <span className="cut">{entry.name}</span>
                  <small className="hint">{formatSize(entry.size, lang)}</small>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
      <ul className="phone-news" role="status">
        {news.map((item) => (
          <li key={item.name ?? ''} className={item.step}>
            <Icon
              name={item.step === 'failed' ? 'info' : /ing$/.test(item.step) ? 'live' : 'check'}
              size={16}
            />
            <span>{t(`phone_${item.step}` as Key, { name: item.name ?? '' })}</span>
          </li>
        ))}
      </ul>
      <p className="hint">{t('phoneOpen')}</p>
      <p className="hint">{t('phoneSame')}</p>
    </Modal>
  );
}
