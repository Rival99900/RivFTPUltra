import { useMemo, useState } from 'react';
import { useText } from '../i18n';
import { toggleAlarm } from '../lib/alarm';
import { runSaved } from '../lib/saved';
import {
  attempt,
  closeTab,
  connect,
  create,
  duplicateTab,
  isConsole,
  label,
  load,
  openTrash,
  refresh,
  selectByName,
  setReadOnly,
  toggleLive,
  weighFolders,
} from '../lib/actions';
import { bankOf, closeDialog, openDialog, patchPane, set, useStore } from '../lib/store';
import { Modal } from './Modal';

const plain = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** Every action by its name, for those who prefer the keyboard. */
export function Palette() {
  const t = useText();
  const { profiles, active, tabs, side, mobile, tasks } = useStore();
  const [text, setText] = useState('');
  const [at, setAt] = useState(0);
  const tab = tabs.find((item) => item.id === active);

  const actions = useMemo(() => {
    const list: { name: string; run: () => void }[] = [];
    if (tab) {
      const { id } = tab;
      list.push(
        { name: t('search'), run: () => openDialog({ kind: 'search', tab: id }) },
        {
          name: t('findHidden'),
          run: () => openDialog({ kind: 'search', tab: id, hidden: true }),
        },
        ...(isConsole(id) ? [{ name: t('spots'), run: () => openDialog({ kind: 'spots', tab: id }) }] : []),
        { name: t('compare'), run: () => openDialog({ kind: 'compare', tab: id }) },
        { name: t('usage'), run: () => openDialog({ kind: 'usage', tab: id }) },
        { name: t('toolbox'), run: () => openDialog({ kind: 'toolbox', tab: id }) },
        { name: t('changes'), run: () => openDialog({ kind: 'changes', tab: id }) },
        { name: t('recent'), run: () => openDialog({ kind: 'recent', tab: id }) },
        { name: t('health'), run: () => openDialog({ kind: 'health', tab: id }) },
        { name: t('twins'), run: () => openDialog({ kind: 'twins', tab: id }) },
        { name: t('speed'), run: () => openDialog({ kind: 'speed', tab: id }) },
        ...(isConsole(id) ? [{ name: t('keep'), run: () => openDialog({ kind: 'keep', tab: id }) }] : []),
        {
          name: t(tab.session.readOnly ? 'unlock' : 'lock'),
          run: () => void setReadOnly(id, !tab.session.readOnly),
        },
        {
          name: t('weigh'),
          run: () => {
            const bank = bankOf(tab, side);
            void weighFolders(bank.tab.id, bank.side);
          },
        },
        {
          name: t('selectLike'),
          run: () => {
            const bank = bankOf(tab, side);
            selectByName(bank.tab.id, bank.side);
          },
        },
        { name: t('oneClick'), run: () => openDialog({ kind: 'oneClick', tab: id }) },
        { name: t('history'), run: () => set({ dock: 'history' }) },
        { name: t(tab.alarm ? 'alarmStop' : 'alarm'), run: () => void attempt(() => toggleAlarm(id)) },
        { name: t('deepLook'), run: () => openDialog({ kind: 'deepLook', tab: id }) },
        { name: t('serverDetails'), run: () => openDialog({ kind: 'server', tab: id }) },
        {
          name: t('newFolder'),
          run: () => {
            const bank = bankOf(tab, side);
            create(bank.tab.id, bank.side, 'folder');
          },
        },
        {
          name: t('newFile'),
          run: () => {
            const bank = bankOf(tab, side);
            create(bank.tab.id, bank.side, 'file');
          },
        },
        { name: t('refresh'), run: () => refresh(id) },
        { name: t('openTrash'), run: () => void openTrash(id) },
        { name: t('duplicateThis'), run: () => void duplicateTab(id) },
        { name: t('closePage'), run: () => closeTab(id) },
        ...(mobile || tab.across
          ? []
          : [{ name: t(tab.live ? 'liveStop' : 'live'), run: () => void toggleLive(id) }]),
        {
          name: t(tab.remote.hidden ? 'hideHidden' : 'showHidden'),
          run: () => {
            patchPane(id, 'remote', { hidden: !tab.remote.hidden });
            void load(id, 'remote');
          },
        },
      );
    }
    for (const item of tabs)
      if (item.id !== active)
        list.push({ name: label(item.session.profile), run: () => set({ active: item.id }) });
    if (active !== 'home') list.push({ name: t('home'), run: () => set({ active: 'home' }) });
    for (const task of tasks)
      list.push({ name: `${t('taskRun')}: ${task.name}`, run: () => void runSaved(task) });
    for (const profile of profiles)
      list.push({ name: `${t('connect')}: ${label(profile)}`, run: () => void connect(profile) });
    list.push({ name: t('whatsNew'), run: () => openDialog({ kind: 'news' }) });
    list.push({ name: t('shortcuts'), run: () => openDialog({ kind: 'shortcuts' }) });
    list.push({ name: t('settings'), run: () => openDialog({ kind: 'settings' }) });
    return list;
  }, [tab, tabs, active, profiles, tasks, side, mobile, t]);

  const shown = actions.filter((action) => plain(action.name).includes(plain(text)));
  const run = (index: number) => {
    closeDialog();
    shown[index]?.run();
  };
  return (
    <Modal title={t('palette')} size="medium" onSubmit={() => run(at)}>
      <input
        aria-label={t('palette')}
        value={text}
        spellCheck={false}
        onChange={(event) => {
          setText(event.target.value);
          setAt(0);
        }}
        onKeyDown={(event) => {
          const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
          if (!step || shown.length === 0) return;
          event.preventDefault();
          setAt((at + step + shown.length) % shown.length);
        }}
      />
      <div className="palette">
        {shown.map((action, index) => (
          <button type="button" key={index} aria-current={index === at} onClick={() => run(index)}>
            {action.name}
          </button>
        ))}
      </div>
    </Modal>
  );
}
