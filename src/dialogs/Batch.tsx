import { useMemo, useState } from 'react';
import { useText } from '../i18n';
import { allEntries, renameAll } from '../lib/actions';
import { badNames, batchName, isFolder, type BatchRule } from '../lib/format';
import { closeDialog, findTab, type Dialog } from '../lib/store';
import { FileIcon } from '../parts/Icon';
import { Modal } from './Modal';

/** Many names at once, and what they become before anything changes. */
export function Batch({ dialog }: { dialog: Extract<Dialog, { kind: 'batch' }> }) {
  const t = useText();
  const { targets, tab } = dialog;
  const [rule, setRule] = useState<BatchRule>({
    find: '',
    replace: '',
    before: '',
    after: '',
    letters: 'same',
    from: null,
  });
  const change = (patch: Partial<BatchRule>) => setRule((before) => ({ ...before, ...patch }));

  const names = targets.map(({ entry }, index) =>
    batchName(entry.name, isFolder(entry), index, targets.length, rule),
  );
  const others = useMemo(() => {
    const pane = findTab(tab)?.[targets[0].side];
    const mine = new Set(targets.map(({ entry }) => entry.name));
    return pane
      ? allEntries(pane)
          .map((entry) => entry.name)
          .filter((name) => !mine.has(name))
      : [];
  }, [tab, targets]);
  const bad = badNames(names, others);
  const changes = targets
    .map((target, index) => ({ target, name: names[index] }))
    .filter(({ target, name }) => target.entry.name !== name);

  const field = (key: 'find' | 'replace' | 'before' | 'after') => (
    <label>
      {t(`batch_${key}`)}
      <input
        value={rule[key]}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => change({ [key]: event.target.value })}
      />
    </label>
  );
  return (
    <Modal
      title={t('batchTitle')}
      size="medium"
      onSubmit={() => {
        if (changes.length === 0 || bad.size > 0) return;
        closeDialog();
        void renameAll(changes);
      }}
    >
      <div className="fields">
        {field('find')}
        {field('replace')}
        {field('before')}
        {field('after')}
        <label>
          {t('batchLetters')}
          <select
            value={rule.letters}
            onChange={(event) => change({ letters: event.target.value as BatchRule['letters'] })}
          >
            <option value="same">{t('lettersSame')}</option>
            <option value="lower">{t('lettersLower')}</option>
            <option value="upper">{t('lettersUpper')}</option>
          </select>
        </label>
        <label>
          {t('batchNumber')}
          <input
            type="number"
            min={0}
            placeholder={t('batchNoNumber')}
            value={rule.from ?? ''}
            onChange={(event) =>
              change({ from: event.target.value === '' ? null : Math.max(0, Number(event.target.value)) })
            }
          />
        </label>
      </div>
      <ul className="names">
        {targets.slice(0, 200).map(({ entry }, index) => (
          <li key={entry.name}>
            <FileIcon entry={entry} />
            <span className="cut">{entry.name}</span>
            <span
              className={`cut${bad.has(names[index]) ? ' wrong' : names[index] === entry.name ? ' where' : ' new'}`}
            >
              {names[index]}
            </span>
          </li>
        ))}
      </ul>
      <footer>
        <span className={bad.size > 0 ? 'hint bad' : 'hint'}>
          {bad.size > 0 ? t('batchBad') : t('batchCount', { count: changes.length })}
        </span>
        <button type="button" className="soft" onClick={closeDialog}>
          {t('cancel')}
        </button>
        <button className="main" disabled={changes.length === 0 || bad.size > 0}>
          {t('rename')}
        </button>
      </footer>
    </Modal>
  );
}
