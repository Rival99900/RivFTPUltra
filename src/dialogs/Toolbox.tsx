import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { toggleAlarm } from '../lib/alarm';
import { attempt, isConsole, pack, setReadOnly, targets, unpack, weighFolders } from '../lib/actions';
import { isFolder } from '../lib/format';
import { askNote } from '../lib/notes';
import { textsOf } from '../lib/texts';
import { bankOf, closeDialog, openDialog, set, useStore, type Dialog, type Tab } from '../lib/store';
import { Icon, type IconName } from '../parts/Icon';
import { Modal } from './Modal';

interface Card {
  icon: IconName;
  name: Key;
  help: Key;
  run: () => void;
  off?: boolean;
  on?: boolean;
}

/** The tools that no other place shows, each one with what it is for. */
export function Toolbox({ tab }: { tab: Tab }) {
  const t = useText();
  const side = useStore((state) => state.side);
  const { id } = tab;
  const bank = bankOf(tab, side);
  const chosen = targets(bank.tab.id, bank.side);
  const one = chosen.length === 1 ? chosen[0] : null;
  const file = one && !isFolder(one.entry) ? one : null;
  const zip = file && /\.zip$/i.test(file.entry.name) ? file : null;
  const remote = bank.side === 'remote';
  const texts = textsOf(tab, side, chosen);
  // One window at a time: the toolbox gives its place.
  const then = (work: () => void) => () => {
    closeDialog();
    work();
  };
  const open = (dialog: Dialog) => then(() => openDialog(dialog));

  const server: Card[] = [
    { icon: 'camera', name: 'changes', help: 'changesHelp', run: open({ kind: 'changes', tab: id }) },
    { icon: 'clock', name: 'recent', help: 'recentHelp', run: open({ kind: 'recent', tab: id }) },
    { icon: 'pulse', name: 'health', help: 'healthHelp', run: open({ kind: 'health', tab: id }) },
    { icon: 'copy', name: 'twins', help: 'twinsHelp', run: open({ kind: 'twins', tab: id }) },
    {
      icon: 'phone',
      name: 'phoneReceive',
      help: 'phoneReceiveHelp',
      run: open({
        kind: 'phone',
        items: [],
        into: { tab: bank.tab.id, side: bank.side, path: bank.tab[bank.side].path },
      }),
    },
    {
      icon: 'bell',
      name: tab.alarm ? 'alarmStop' : 'alarm',
      help: 'alarmHelp',
      on: tab.alarm !== null,
      run: then(() => void attempt(() => toggleAlarm(id))),
    },
    { icon: 'gauge', name: 'speed', help: 'speedHelp', run: open({ kind: 'speed', tab: id }) },
    {
      icon: 'weigh',
      name: 'weigh',
      help: 'weighHelp',
      run: then(() => void weighFolders(bank.tab.id, bank.side)),
    },
    {
      icon: tab.session.readOnly ? 'unlock' : 'lock',
      name: tab.session.readOnly ? 'unlock' : 'lock',
      help: 'lockHelp',
      on: tab.session.readOnly,
      run: then(() => void setReadOnly(id, !tab.session.readOnly)),
    },
    { icon: 'save', name: 'keep', help: 'keepHelp', run: open({ kind: 'keep', tab: id }) },
    { icon: 'bolt', name: 'oneClick', help: 'oneClickHelp', run: open({ kind: 'oneClick', tab: id }) },
    { icon: 'history', name: 'history', help: 'historyHelp', run: then(() => set({ dock: 'history' })) },
  ];
  const selection: Card[] = [
    {
      icon: 'phone',
      name: 'phone',
      help: 'phoneHelp',
      off: chosen.length === 0 || chosen.some((item) => isFolder(item.entry)),
      run: open({ kind: 'phone', items: chosen, into: null }),
    },
    zip
      ? { icon: 'zip', name: 'unpack', help: 'unpackHelp', run: then(() => unpack(zip)) }
      : {
          icon: 'zip',
          name: 'pack',
          help: 'packHelp',
          off: chosen.length === 0 || !remote,
          run: then(() => pack(chosen)),
        },
    {
      icon: 'follow',
      name: 'follow',
      help: 'followHelp',
      off: !file || !remote,
      run: then(() => file && openDialog({ kind: 'follow', target: file })),
    },
    {
      icon: 'texts',
      name: 'texts',
      help: 'textsHelp',
      off: !texts,
      run: then(() => texts && openDialog({ kind: 'texts', ...texts })),
    },
    { icon: 'note', name: 'note', help: 'noteCard', off: !one, run: then(() => one && askNote(one)) },
    {
      icon: 'question',
      name: 'whatIsIt',
      help: 'whatIsItHelp',
      off: !one,
      run: then(() => one && openDialog({ kind: 'info', tab: one.tab, targets: [one] })),
    },
  ];
  const cards = (list: Card[]) => (
    <div className="spots tools">
      {list.map(({ icon, name, help, run, off, on }) => (
        <div className="spot" key={name}>
          <button type="button" disabled={off} aria-pressed={on} onClick={run}>
            <Icon name={icon} size={24} />
            <span>
              <strong>{t(name)}</strong>
              <small>{t(help)}</small>
            </span>
          </button>
        </div>
      ))}
    </div>
  );
  // Nothing in the first list works without its server, and a console has no website to protect.
  const useless: Key = isConsole(id) ? 'health' : 'keep';
  const shown = server.filter((card) => card.name !== useless);
  return (
    <Modal title={t('toolbox')} size="sheet">
      <section>
        <h3>{t('toolboxServer')}</h3>
        {cards(shown)}
      </section>
      <section>
        <h3>
          {t('toolboxSelection')}
          {one && <small className="cut">{one.entry.name}</small>}
          {chosen.length > 1 && <small>{t('items', { count: chosen.length })}</small>}
        </h3>
        {chosen.length === 0 && <p className="hint">{t('toolboxNothing')}</p>}
        {cards(selection)}
      </section>
    </Modal>
  );
}
