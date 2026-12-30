import { useEffect, useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { runTask, transfer } from '../lib/actions';
import { baseName, formatSize, joinPath, stamp } from '../lib/format';
import { closeDialog, useStore, type Tab } from '../lib/store';
import type { Spot, Weight } from '../lib/types';
import { Icon } from '../parts/Icon';
import { Modal } from './Modal';
import { icons } from './Spots';
import { useTask } from './shared';

/** What cannot be downloaded again from a store. */
const precious = [
  'saves',
  'saves5',
  'trophies',
  'captures',
  'settings',
  'databases',
  'data',
  'goldhen',
  'apollo',
];
const first = ['saves', 'saves5', 'trophies', 'captures'];

/** A dated copy of what matters on a console, in the folder of this computer that is open. */
export function Keep({ tab }: { tab: Tab }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { busy, run, close } = useTask();
  const [spots, setSpots] = useState<Spot[] | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [weights, setWeights] = useState<Record<string, number>>({});
  const into = joinPath('local', tab.local.path, `${tab.session.profile.name || 'Console'} ${stamp()}`);

  useEffect(() => {
    void run<Spot[]>('task.spots', { session: tab.id, path: '/' }).then((found) => {
      const list = (found ?? []).filter((spot) => precious.includes(spot.id));
      setSpots(list);
      setChosen(new Set(list.filter((spot) => first.includes(spot.id)).map((spot) => spot.path)));
    });
  }, [tab.id]);

  // One after the other, while the person reads: a console does not like many questions at once.
  useEffect(() => {
    if (!spots) return;
    let stop = () => {};
    let left = false;
    void (async () => {
      for (const { path } of spots) {
        if (left) return;
        const targets = [{ path, kind: 'dir' }];
        const args = { session: tab.id, path, targets };
        const weight = await runTask<Weight>('task.measure', args, undefined, (end) => (stop = end)).catch(
          () => null,
        );
        if (weight) setWeights((before) => ({ ...before, [path]: weight.size }));
      }
    })();
    return () => {
      left = true;
      stop();
    };
  }, [spots, tab.id]);

  const nameOf = (spot: Spot) => t(`spot_${spot.id}` as Key);
  const total = [...chosen].reduce((sum, path) => sum + (weights[path] ?? 0), 0);
  const toggle = (path: string) =>
    setChosen((before) => {
      const next = new Set(before);
      if (!next.delete(path)) next.add(path);
      return next;
    });

  const start = () => {
    const items = (spots ?? [])
      .filter((spot) => chosen.has(spot.path))
      .map((spot) => {
        const parts = [spot.user, nameOf(spot)].filter((part): part is string => Boolean(part));
        const folder = parts.reduce(
          (dir, part) => joinPath('local', dir, part.replaceAll(/[\\/:*?"<>|]/g, '_')),
          into,
        );
        return { path: spot.path, kind: 'dir' as const, into: folder };
      });
    if (items.length === 0) return;
    closeDialog();
    void transfer(tab.id, 'download', items, into, 'replace');
  };

  return (
    <Modal title={t('keep')} size="medium" onClose={close} onSubmit={start}>
      <p>{t('keepIntro')}</p>
      {spots === null && <progress aria-label={t('keep')} />}
      {spots?.length === 0 && <p className="hint">{t('spotsNone')}</p>}
      <div className="picks">
        {spots?.map((spot) => (
          <label className="check" key={spot.path}>
            <input type="checkbox" checked={chosen.has(spot.path)} onChange={() => toggle(spot.path)} />
            <Icon name={icons[spot.id] ?? 'folder'} />
            <span>
              {nameOf(spot)}
              {spot.user && ` (${spot.user})`}
              <small className="cut">{spot.path}</small>
            </span>
            <small>{spot.path in weights ? formatSize(weights[spot.path], lang) : '…'}</small>
          </label>
        ))}
      </div>
      <p className="hint">
        {t('keepInto', { path: into })} {baseName(into) && t('keepNote')}
      </p>
      <footer>
        <button type="button" className="soft" onClick={close}>
          {t('cancel')}
        </button>
        <button className="main" disabled={busy || chosen.size === 0}>
          {total > 0 ? t('keepRunSize', { size: formatSize(total, lang) }) : t('keepRun')}
        </button>
      </footer>
    </Modal>
  );
}
