import { useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { saveSettings } from '../lib/actions';
import { keyText, openDialog, useStore, type Settings } from '../lib/store';
import { checkUpdate } from '../lib/update';
import { ZOOMS } from '../lib/zoom';
import { SupportCard } from '../parts/Support';
import { Modal } from './Modal';

type Switch = { [K in keyof Settings]: Settings[K] extends boolean ? K : never }[keyof Settings];

export function SettingsDialog() {
  const t = useText();
  const settings = useStore((state) => state.settings);
  const mobile = useStore((state) => state.mobile);
  const [checking, setChecking] = useState(false);
  const choice = <K extends keyof Settings>(key: K, value: Settings[K], text: string) => (
    <button
      type="button"
      aria-pressed={settings[key] === value}
      onClick={() => saveSettings({ [key]: value } as Partial<Settings>)}
    >
      {text}
    </button>
  );
  const check = (key: Switch, text: Key, help?: Key) => (
    <label className="check">
      <input
        type="checkbox"
        checked={settings[key]}
        onChange={(event) => saveSettings({ [key]: event.target.checked })}
      />
      <span>
        {t(text)}
        {help && <small>{t(help)}</small>}
      </span>
    </label>
  );
  return (
    <Modal title={t('settings')} size="medium">
      <section className="group">
        <div className="setting">
          <span>{t('language')}</span>
          <div className="choices">
            {choice('lang', 'en', 'English')}
            {choice('lang', 'fr', 'Français')}
          </div>
        </div>
        <div className="setting">
          <span>{t('theme')}</span>
          <div className="choices">
            {choice('theme', 'auto', t('themeAuto'))}
            {choice('theme', 'light', t('themeLight'))}
            {choice('theme', 'dark', t('themeDark'))}
          </div>
        </div>
        {!mobile && (
          <label className="setting">
            <span>
              {t('zoom')}
              <small>{keyText('Ctrl +, Ctrl −, Ctrl 0')}</small>
            </span>
            <select
              value={settings.zoom}
              onChange={(event) => saveSettings({ zoom: Number(event.target.value) })}
            >
              {ZOOMS.map((size) => (
                <option key={size} value={size}>
                  {size} %
                </option>
              ))}
            </select>
          </label>
        )}
        {check('reopen', 'reopenPages', 'reopenPagesHelp')}
      </section>
      <section className="group">
        <h3>{t('files')}</h3>
        {check('hiddenRemote', 'showHiddenRemote')}
        {check('hiddenLocal', 'showHiddenLocal')}
        {check('trash', 'useTrash', 'useTrashHelp')}
        {check('skipJunk', 'skipJunk', 'skipJunkHelp')}
        <label className="setting tall">
          <span>
            {t('skipNames')}
            <small>{t('skipNamesHelp')}</small>
          </span>
          <input
            value={settings.skipNames}
            spellCheck={false}
            placeholder="node_modules, *.psd"
            onChange={(event) => saveSettings({ skipNames: event.target.value })}
          />
        </label>
      </section>
      <section className="group">
        <h3>{t('transfers')}</h3>
        <label className="setting">
          <span>
            {t('speedLimit')}
            <small>{t('speedLimitHelp')}</small>
          </span>
          <span className="unit">
            <input
              type="number"
              min={0}
              step={0.5}
              placeholder={t('noLimit')}
              value={settings.speedLimit || ''}
              onChange={(event) => saveSettings({ speedLimit: Math.max(0, Number(event.target.value)) })}
            />
            {t('megabytes')}
          </span>
        </label>
        {check('verify', 'verifyFiles', 'verifyFilesHelp')}
      </section>
      <section className="group">
        <h3>{t('updates')}</h3>
        {check('updates', 'autoUpdates', 'autoUpdatesHelp')}
        <div className="line wrap">
          <button
            type="button"
            className="soft"
            disabled={checking}
            onClick={() => {
              setChecking(true);
              void checkUpdate(true).finally(() => setChecking(false));
            }}
          >
            {t('checkUpdates')}
          </button>
          <button type="button" className="soft" onClick={() => openDialog({ kind: 'news' })}>
            {t('whatsNew')}
          </button>
          <button type="button" className="soft" onClick={() => openDialog({ kind: 'shortcuts' })}>
            {t('shortcuts')}
          </button>
        </div>
      </section>
      <SupportCard />
    </Modal>
  );
}

const shortcuts: [string, Key][] = [
  ['Ctrl K', 'palette'],
  ['Ctrl T', 'newPage'],
  ['Ctrl D', 'duplicateThis'],
  ['Ctrl W', 'closePage'],
  ['Ctrl Tab', 'nextPage'],
  ['Ctrl 1 … 9', 'pageNumber'],
  ['Ctrl ⏎', 'sendOrGet'],
  ['⏎', 'open'],
  ['␣', 'glance'],
  ['⌫', 'up'],
  ['Alt ←, Alt →', 'backForward'],
  ['Alt ⏎', 'info'],
  ['F2', 'rename'],
  ['Ctrl C, Ctrl X, Ctrl V', 'copyPaste'],
  ['Ctrl Z', 'undoLast'],
  ['Ctrl A', 'selectAll'],
  ['Ctrl I', 'invertSelection'],
  ['Ctrl Shift A', 'selectLike'],
  ['Ctrl +, Ctrl −, Ctrl 0', 'zoom'],
  ['Ctrl H', 'showHidden'],
  ['Ctrl L', 'goTo'],
  ['F5', 'refresh'],
];

export function Shortcuts() {
  const t = useText();
  return (
    <Modal title={t('shortcuts')} size="medium">
      <dl className="keys">
        {shortcuts.map(([keys, text]) => (
          <div key={keys}>
            <dt>{t(text)}</dt>
            <dd>
              <kbd>{keyText(keys)}</kbd>
            </dd>
          </div>
        ))}
        <div>
          <dt>{t('delete')}</dt>
          <dd>
            <kbd>{t('keyDelete')}</kbd>
          </dd>
        </div>
        <div>
          <dt>{t('deleteForGood')}</dt>
          <dd>
            <kbd>{t('keyShiftDelete')}</kbd>
          </dd>
        </div>
      </dl>
    </Modal>
  );
}
