import { useState } from 'react';
import { useText } from '../i18n';
import { baseName } from '../lib/format';
import { say, toast } from '../lib/actions';
import { addTask, RHYTHMS, runSaved } from '../lib/saved';
import { closeDialog, useStore, type Tab } from '../lib/store';
import type { SavedTask } from '../lib/types';
import { Modal } from './Modal';

/** The two folders that are open become a button on the home page. */
export function OneClickDialog({ tab }: { tab: Tab }) {
  const t = useText();
  const { profile } = tab.session;
  const saved = useStore((state) => state.profiles.some((item) => item.id === profile.id));
  const { path: local } = tab.local;
  const { path: remote } = tab.remote;
  const [way, setWay] = useState<SavedTask['way']>('download');
  const [mode, setMode] = useState<SavedTask['mode']>('dated');
  const [every, setEvery] = useState(0);
  const [name, setName] = useState(baseName(remote) === '/' ? profile.name : baseName(remote));
  const [from, to] = way === 'upload' ? [local, remote] : [remote, local];
  const save = () => {
    if (!saved || !name.trim()) return;
    const id = crypto.randomUUID();
    const task: SavedTask = {
      id,
      name: name.trim(),
      profile: profile.id,
      way,
      mode,
      local,
      remote,
      // The first run is for the person to see.
      lastRun: every ? Math.floor(Date.now() / 1000) : 0,
      every,
    };
    addTask(task);
    closeDialog();
    toast('good', say('taskSaved', { name: task.name }), say('taskSavedHelp'), undefined, {
      label: say('taskRun'),
      run: () => void runSaved(task),
    });
  };
  return (
    <Modal title={t('oneClick')} size="medium" onSubmit={save}>
      <p>{t(saved ? 'oneClickIntro' : 'taskUnsaved')}</p>
      <label>
        {t('name')}
        <input value={name} spellCheck={false} onChange={(event) => setName(event.target.value)} />
      </label>
      <fieldset>
        <legend>{t('taskWay')}</legend>
        <div className="choices">
          {(['download', 'upload'] as const).map((item) => (
            <button type="button" key={item} aria-pressed={way === item} onClick={() => setWay(item)}>
              {t(`task_${item}`)}
            </button>
          ))}
        </div>
      </fieldset>
      <p className="route">
        <code>{from}</code>
        <span aria-hidden="true">→</span>
        <code>{to}</code>
      </p>
      <fieldset>
        <legend>{t('taskMode')}</legend>
        {(['dated', 'newer'] as const).map((item) => (
          <label className="check" key={item}>
            <input type="radio" name="mode" checked={mode === item} onChange={() => setMode(item)} />
            <span>
              {t(`task_${item}`)}
              <small className="hint">{t(`task_${item}Help`)}</small>
            </span>
          </label>
        ))}
      </fieldset>
      <label>
        {t('taskEvery')}
        <select value={every} onChange={(event) => setEvery(Number(event.target.value))}>
          {RHYTHMS.map((hours) => (
            <option key={hours} value={hours}>
              {t(`every_${hours}`)}
            </option>
          ))}
        </select>
        {every > 0 && <small className="hint">{t('taskEveryHelp')}</small>}
      </label>
      <footer>
        <button type="button" className="soft" onClick={closeDialog}>
          {t('cancel')}
        </button>
        <button className="main" disabled={!saved || !name.trim()}>
          {t('taskSave')}
        </button>
      </footer>
    </Modal>
  );
}
