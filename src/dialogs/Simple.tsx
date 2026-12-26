import { useEffect, useRef, useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { call } from '../lib/engine';
import { complain, load, saveSettings } from '../lib/actions';
import { formatDate, formatMode, isFolder } from '../lib/format';
import { closeDialog, useStore, type Dialog, type Settings } from '../lib/store';
import { Modal } from './Modal';

type Of<K extends Dialog['kind']> = Extract<Dialog, { kind: K }>;

export function Ask({ dialog }: { dialog: Of<'ask'> }) {
  const t = useText();
  const [value, setValue] = useState(dialog.value);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.setSelectionRange(0, dialog.select ?? dialog.value.length);
  }, [dialog]);
  return (
    <Modal
      title={dialog.title}
      onSubmit={() => {
        if (!value.trim()) return;
        closeDialog();
        dialog.done(dialog.secret ? value : value.trim());
      }}
    >
      {dialog.help && <p>{dialog.help}</p>}
      <label>
        {dialog.label}
        <input
          ref={input}
          type={dialog.secret ? 'password' : 'text'}
          value={value}
          spellCheck={false}
          autoComplete="off"
          onChange={(event) => setValue(event.target.value)}
        />
      </label>
      <footer>
        <button type="button" className="soft" onClick={closeDialog}>
          {t('cancel')}
        </button>
        <button className="main" disabled={!value.trim()}>
          {dialog.confirm}
        </button>
      </footer>
    </Modal>
  );
}

export function Confirm({ dialog }: { dialog: Of<'confirm'> }) {
  const t = useText();
  return (
    <Modal
      title={dialog.title}
      onSubmit={() => {
        closeDialog();
        dialog.done();
      }}
    >
      {dialog.help && <p>{dialog.help}</p>}
      <footer>
        <button type="button" className="soft" onClick={closeDialog}>
          {t('cancel')}
        </button>
        <button className={dialog.danger ? 'main danger' : 'main'}>{dialog.confirm}</button>
      </footer>
    </Modal>
  );
}

/** A certificate or an SSH key that is new, or that changed. */
export function Identity({ dialog }: { dialog: Of<'identity'> }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const { error, profile } = dialog;
  const detail = (error.detail ?? {}) as {
    fingerprint?: string;
    subject?: string;
    until?: number;
    keyType?: string;
  };
  const changed = error.code.endsWith('_changed');
  const title = changed ? 'changedTitle' : error.code === 'cert_unknown' ? 'certTitle' : 'hostTitle';
  const help = changed ? 'changedHelp' : error.code === 'cert_unknown' ? 'certHelp' : 'hostHelp';
  const usual = { sftp: 22, 'ftps-implicit': 990, auto: 21, ftp: 21, ftps: 21 }[profile.protocol];
  return (
    <Modal
      title={t(title)}
      size="medium"
      onSubmit={() => {
        closeDialog();
        const address = `${profile.host}:${profile.port || usual}`;
        call('trust.add', { address, fingerprint: detail.fingerprint }).then(dialog.done, complain);
      }}
    >
      <p>{t(help, { host: profile.host })}</p>
      <dl>
        <dt>{t('fingerprint')}</dt>
        <dd>
          <code>{detail.fingerprint}</code>
        </dd>
        {detail.subject && (
          <>
            <dt>{t('issuedTo')}</dt>
            <dd>{detail.subject}</dd>
          </>
        )}
        {detail.until && (
          <>
            <dt>{t('validUntil')}</dt>
            <dd>{formatDate(detail.until, lang)}</dd>
          </>
        )}
      </dl>
      <footer>
        <button type="button" className="soft" onClick={closeDialog} data-focus={changed || undefined}>
          {t('cancel')}
        </button>
        <button className={changed ? 'main danger' : 'main'}>{t(changed ? 'trustAnyway' : 'trust')}</button>
      </footer>
    </Modal>
  );
}

export function Rights({ dialog }: { dialog: Of<'rights'> }) {
  const t = useText();
  const { targets, tab } = dialog;
  const [mode, setMode] = useState(targets[0].entry.mode ?? (isFolder(targets[0].entry) ? 0o755 : 0o644));
  const rows: [Key, number][] = [
    ['owner', 6],
    ['group', 3],
    ['everyone', 0],
  ];
  const columns: [Key, number][] = [
    ['read', 4],
    ['write', 2],
    ['execute', 1],
  ];
  return (
    <Modal
      title={
        targets.length === 1
          ? t('rightsTitle', { name: targets[0].entry.name })
          : t('rightsMany', { count: targets.length })
      }
      size="medium"
      onSubmit={() => {
        closeDialog();
        call('remote.chmod', { session: tab, paths: targets.map((target) => target.path), mode })
          .catch(complain)
          .finally(() => void load(tab, 'remote'));
      }}
    >
      <table className="rights">
        <thead>
          <tr>
            <td />
            {columns.map(([name]) => (
              <th key={name}>{t(name)}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(([who, shift]) => (
            <tr key={who}>
              <th>{t(who)}</th>
              {columns.map(([what, bit]) => (
                <td key={what}>
                  <input
                    type="checkbox"
                    aria-label={`${t(who)}, ${t(what)}`}
                    checked={(mode & (bit << shift)) !== 0}
                    onChange={() => setMode(mode ^ (bit << shift))}
                  />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <div className="line">
        <input
          className="octal"
          aria-label={t('rights')}
          value={mode.toString(8).padStart(3, '0')}
          onChange={(event) => {
            const next = Number.parseInt(event.target.value.replace(/[^0-7]/g, '').slice(-4) || '0', 8);
            setMode(next);
          }}
        />
        <span className="letters">{formatMode(mode)}</span>
        <button type="button" className="soft" onClick={() => setMode(0o644)}>
          {t('usualFile')}
        </button>
        <button type="button" className="soft" onClick={() => setMode(0o755)}>
          {t('usualFolder')}
        </button>
      </div>
      <footer>
        <button type="button" className="soft" onClick={closeDialog}>
          {t('cancel')}
        </button>
        <button className="main">{t('apply')}</button>
      </footer>
    </Modal>
  );
}

export function SettingsDialog() {
  const t = useText();
  const settings = useStore((state) => state.settings);
  const version = useStore((state) => state.version);
  const choice = <K extends keyof Settings>(key: K, value: Settings[K], text: string) => (
    <button
      type="button"
      aria-pressed={settings[key] === value}
      onClick={() => saveSettings({ [key]: value } as Partial<Settings>)}
    >
      {text}
    </button>
  );
  return (
    <Modal title={t('settings')} size="medium">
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
      <label className="check">
        <input
          type="checkbox"
          checked={settings.hiddenRemote}
          onChange={(event) => saveSettings({ hiddenRemote: event.target.checked })}
        />
        {t('showHiddenRemote')}
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={settings.hiddenLocal}
          onChange={(event) => saveSettings({ hiddenLocal: event.target.checked })}
        />
        {t('showHiddenLocal')}
      </label>
      <p className="hint">{t('about', { version })}</p>
    </Modal>
  );
}
