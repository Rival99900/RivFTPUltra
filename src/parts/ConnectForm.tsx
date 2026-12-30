import { useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { complain, connect, saveProfile } from '../lib/actions';
import { overSsh, wholeNumber } from '../lib/format';
import { useStore } from '../lib/store';
import type { Profile, Protocol } from '../lib/types';
import { Icon } from './Icon';

const usualPort: Record<Protocol, number> = {
  auto: 21,
  ftp: 21,
  ftps: 21,
  'ftps-implicit': 990,
  sftp: 22,
  scp: 22,
};

/** A color tells the site that is live from the one for tests. */
const colors: [Key, string][] = [
  ['color_none', ''],
  ['color_red', '#e5484d'],
  ['color_orange', '#f08a24'],
  ['color_green', '#35a76a'],
  ['color_blue', '#3f8ef0'],
  ['color_purple', '#9a63e0'],
  ['color_pink', '#e0569b'],
];

export function ConnectForm(props: { profile: Profile; password?: string; close: () => void }) {
  const t = useText();
  const sshKeys = useStore((state) => state.sshKeys);
  const profiles = useStore((state) => state.profiles);
  const mobile = useStore((state) => state.mobile);
  const [profile, setProfile] = useState(props.profile);
  const [password, setPassword] = useState(props.password ?? '');
  const [busy, setBusy] = useState(false);
  const change = (patch: Partial<Profile>) => setProfile((before) => ({ ...before, ...patch }));
  const { template } = props.profile;
  const known = props.profile.id !== '';
  const ssh = overSsh(profile.protocol);
  const keys = [...new Set([...sshKeys, props.profile.keyFile].filter((key) => key && key !== '@agent'))];
  const gates = profiles.filter((other) => overSsh(other.protocol) && other.id !== profile.id);
  const agent = profile.keyFile === '@agent';

  const submit = async (save: boolean) => {
    setBusy(true);
    try {
      const target = save ? await saveProfile(profile, password) : profile;
      // A second try after a failure must not save a second server.
      setProfile(target);
      // An empty field on a known server means "use the saved password".
      const secret = password || (known ? undefined : '');
      if (await connect(target, { password: secret })) props.close();
    } catch (error) {
      complain(error);
    }
    setBusy(false);
  };

  const keep = async () => {
    if (!profile.host) return;
    try {
      await saveProfile(profile, password);
      props.close();
    } catch (error) {
      complain(error);
    }
  };

  return (
    <form
      className="connect"
      onSubmit={(event) => {
        event.preventDefault();
        void submit(true);
      }}
    >
      <header>
        <button
          type="button"
          className="round"
          aria-label={t('back')}
          title={t('back')}
          onClick={props.close}
        >
          <Icon name="left" />
        </button>
        <h1>{t(template as Key)}</h1>
      </header>
      <div className="fields">
        <label className="wide">
          {t('name')}
          <input
            value={profile.name}
            placeholder={t('namePlaceholder')}
            onChange={(event) => change({ name: event.target.value })}
          />
        </label>
        <label>
          {t('host')}
          <input
            autoFocus={!known && !props.profile.host}
            required
            value={profile.host}
            spellCheck={false}
            placeholder={template === 'console' || template === 'nas' ? '192.168.1.20' : 'ftp.example.org'}
            onChange={(event) => change({ host: event.target.value.trim() })}
          />
        </label>
        <label className="short">
          {t('port')}
          <input
            type="number"
            min={1}
            max={65535}
            value={profile.port || ''}
            placeholder={String(usualPort[profile.protocol])}
            onChange={(event) => change({ port: wholeNumber(event.target.value, 65535) })}
          />
        </label>
        <label>
          {t('user')}
          <input
            value={profile.user}
            spellCheck={false}
            autoComplete="off"
            onChange={(event) => change({ user: event.target.value })}
          />
        </label>
        <label>
          {t(ssh && profile.keyFile && !agent ? 'passphrase' : 'password')}
          <input
            type="password"
            autoFocus={!known && props.profile.host !== ''}
            disabled={ssh && agent}
            value={password}
            autoComplete="off"
            placeholder={known && profile.savePassword ? t('passwordKept') : ''}
            onChange={(event) => setPassword(event.target.value)}
          />
        </label>
        {ssh && (
          <label className="wide">
            {t('keyFile')}
            <select value={profile.keyFile} onChange={(event) => change({ keyFile: event.target.value })}>
              <option value="">{t('noKey')}</option>
              {!mobile && <option value="@agent">{t('sshAgent')}</option>}
              {keys.map((key) => (
                <option key={key}>{key}</option>
              ))}
            </select>
          </label>
        )}
      </div>
      <label className="check">
        <input
          type="checkbox"
          checked={profile.savePassword}
          onChange={(event) => change({ savePassword: event.target.checked })}
        />
        {t(mobile ? 'passwordSafePhone' : 'passwordSafe')}
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={profile.readOnly}
          onChange={(event) => change({ readOnly: event.target.checked })}
        />
        <span>
          {t('readOnly')}
          <small>{t('readOnlyHelp')}</small>
        </span>
      </label>
      <details open={template === 'other'}>
        <summary>{t('moreOptions')}</summary>
        <div className="fields">
          <label className="wide">
            {t('protocol')}
            <select
              value={profile.protocol}
              onChange={(event) => {
                const protocol = event.target.value as Protocol;
                const usual = profile.port === usualPort[profile.protocol];
                change({ protocol, port: usual ? 0 : profile.port });
              }}
            >
              <option value="auto">{t('auto')}</option>
              <option value="ftps">{t('ftps')}</option>
              <option value="ftps-implicit">{t('ftpsImplicit')}</option>
              <option value="sftp">{t('sftp')}</option>
              <option value="scp">{t('scp')}</option>
              <option value="ftp">{t('ftp')}</option>
            </select>
          </label>
          <label>
            {t('remoteDir')}
            <input
              value={profile.remoteDir}
              spellCheck={false}
              placeholder="/"
              onChange={(event) => change({ remoteDir: event.target.value })}
            />
          </label>
          <label>
            {t('localDir')}
            <input
              value={profile.localDir}
              spellCheck={false}
              onChange={(event) => change({ localDir: event.target.value })}
            />
          </label>
          <label className="short">
            {t('parallel')}
            <input
              type="number"
              min={1}
              max={10}
              value={profile.parallel}
              onChange={(event) => change({ parallel: wholeNumber(event.target.value, 10) || 1 })}
            />
          </label>
          {ssh && gates.length > 0 && (
            <label>
              {t('jump')}
              <select value={profile.jump} onChange={(event) => change({ jump: event.target.value })}>
                <option value="">{t('noJump')}</option>
                {gates.map((gate) => (
                  <option key={gate.id} value={gate.id}>
                    {gate.name || gate.host}
                  </option>
                ))}
              </select>
            </label>
          )}
          <label className={ssh && gates.length > 0 ? 'wide' : undefined}>
            {t('webAddress')}
            <input
              value={profile.webAddress}
              spellCheck={false}
              placeholder="https://example.org"
              onChange={(event) => change({ webAddress: event.target.value.trim() })}
            />
          </label>
          <fieldset className="wide">
            <legend>{t('color')}</legend>
            <div className="colors">
              {colors.map(([name, value]) => (
                <button
                  type="button"
                  key={name}
                  aria-label={t(name)}
                  title={t(name)}
                  aria-pressed={profile.color === value}
                  style={{ '--mark': value || undefined }}
                  onClick={() => change({ color: value })}
                />
              ))}
            </div>
          </fieldset>
        </div>
        {!ssh && (
          <label className="check">
            <input
              type="checkbox"
              checked={profile.active}
              onChange={(event) => change({ active: event.target.checked })}
            />
            {t('activeMode')}
          </label>
        )}
      </details>
      <footer>
        {!known && (
          <button
            type="button"
            className="soft"
            disabled={busy || !profile.host}
            onClick={() => void submit(false)}
          >
            {t('connectOnce')}
          </button>
        )}
        <button type="button" className="soft" disabled={busy || !profile.host} onClick={() => void keep()}>
          {t('save')}
        </button>
        <button className="main" disabled={busy}>
          {t(busy ? 'connecting' : 'saveAndConnect')}
        </button>
      </footer>
    </form>
  );
}
