import { useEffect, useRef, useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { complain, go, runTask, toggleFavorite } from '../lib/actions';
import { closeDialog, openDialog, patchPane, set, useStore, type Tab } from '../lib/store';
import type { Spot } from '../lib/types';
import { Icon, type IconName } from '../parts/Icon';
import { Modal } from './Modal';

export const icons: Record<string, IconName> = {
  saves: 'save',
  saves5: 'save',
  trophies: 'trophy',
  games: 'console',
  patches: 'update',
  dlc: 'plus',
  captures: 'gallery',
  pictures: 'gallery',
  databases: 'list',
  settings: 'settings',
  usb: 'nas',
  ext: 'nas',
  goldhen: 'tools',
  apollo: 'tools',
};
/** Folders full of games look better with their pictures. */
const seen = ['games', 'pictures', 'saves', 'saves5', 'patches', 'dlc'];

/** The folders of a console by what they hold. Only those that exist for real are shown. */
export function Spots({ tab }: { tab: Tab }) {
  const t = useText();
  const [spots, setSpots] = useState<Spot[] | null>(null);
  const cancel = useRef(() => {});
  const marks = useStore((state) => state.tabs.find((item) => item.id === tab.id)?.session.profile.bookmarks);

  useEffect(() => {
    runTask<Spot[]>(
      'task.spots',
      { session: tab.id, path: '/' },
      undefined,
      (stop) => (cancel.current = stop),
    ).then(setSpots, (error) => {
      complain(error);
      setSpots([]);
    });
    return () => cancel.current();
  }, [tab.id]);

  const open = async ({ id, path }: Spot) => {
    closeDialog();
    set({ side: 'remote' });
    await go(tab.id, 'remote', path);
    if (seen.includes(id)) patchPane(tab.id, 'remote', { view: 'gallery' });
  };

  const users = [...new Set((spots ?? []).map((spot) => spot.user).filter(Boolean))];
  const group = (title: string, list: Spot[]) =>
    list.length > 0 && (
      <section key={title}>
        <h3>{title}</h3>
        <div className="spots">
          {list.map((spot) => (
            <div className="spot" key={spot.path}>
              <button type="button" onClick={() => void open(spot)}>
                <Icon name={icons[spot.id] ?? 'folder'} size={22} />
                <span>
                  <strong>{t(`spot_${spot.id}` as Key)}</strong>
                  <small className="cut">{spot.path}</small>
                </span>
              </button>
              <button
                type="button"
                className={marks?.includes(spot.path) ? 'round starred' : 'round'}
                aria-pressed={marks?.includes(spot.path) ?? false}
                aria-label={`${t('favorites')} ${spot.path}`}
                title={t('favorites')}
                onClick={() => toggleFavorite(tab.id, 'remote', spot.path)}
              >
                <Icon name="star" />
              </button>
            </div>
          ))}
        </div>
      </section>
    );

  return (
    <Modal title={t('spots')} size="sheet">
      <div className="line wrap">
        <p>{t('spotsHelp')}</p>
        <button
          type="button"
          className="soft"
          onClick={() => {
            closeDialog();
            openDialog({ kind: 'keep', tab: tab.id });
          }}
        >
          <Icon name="save" />
          {t('keep')}
        </button>
      </div>
      {spots === null && <progress aria-label={t('spots')} />}
      {spots?.length === 0 && <p className="hint">{t('spotsNone')}</p>}
      {spots && (
        <>
          {users.map((user) =>
            group(
              t('spotsOf', { name: user ?? '' }),
              spots.filter((spot) => spot.user === user),
            ),
          )}
          {group(
            t('spotsShared'),
            spots.filter((spot) => !spot.user),
          )}
        </>
      )}
    </Modal>
  );
}
