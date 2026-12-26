import { useRef, useState } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import { complain, connect, importServers, label, removeProfile, runTask } from '../lib/actions';
import { formatDate, parseAddress } from '../lib/format';
import { useStore } from '../lib/store';
import type { Device, Profile, Template } from '../lib/types';
import { ConnectForm } from './ConnectForm';
import { Icon } from './Icon';
import { KofiButton } from './Support';

const empty: Profile = {
  id: '',
  name: '',
  template: 'other',
  protocol: 'auto',
  host: '',
  port: 0,
  user: '',
  keyFile: '',
  jump: '',
  remoteDir: '',
  localDir: '',
  parallel: 3,
  active: false,
  savePassword: true,
  color: '',
  webAddress: '',
  bookmarks: [],
  lastUsed: 0,
};

/** Each choice fills in what beginners should not have to know. */
const templates: { id: Template; start: Partial<Profile> }[] = [
  { id: 'website', start: { protocol: 'auto' } },
  { id: 'ssh', start: { protocol: 'sftp', port: 22 } },
  // Console servers are simple: no encryption, and few connections at once.
  { id: 'console', start: { protocol: 'ftp', port: 2121, parallel: 1, savePassword: false } },
  { id: 'nas', start: { protocol: 'auto', parallel: 2 } },
  { id: 'other', start: {} },
];

export function Home() {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const profiles = useStore((state) => state.profiles);
  const filezilla = useStore((state) => state.filezilla);
  const sshConfig = useStore((state) => state.sshConfig);
  const [form, setForm] = useState<{ profile: Profile; password?: string } | null>(null);
  const [address, setAddress] = useState('');
  const [bad, setBad] = useState(false);
  const [busy, setBusy] = useState('');

  const readAddress = () => {
    const found = parseAddress(address);
    setBad(!found);
    if (!found) return;
    const { path, password, ...rest } = found;
    const template = rest.protocol === 'sftp' ? 'ssh' : 'website';
    setForm({ profile: { ...empty, ...rest, template, remoteDir: path }, password });
    setAddress('');
  };

  const open = async (profile: Profile) => {
    setBusy(profile.id);
    await connect(profile);
    setBusy('');
  };

  if (form)
    return (
      <main className="home">
        <ConnectForm {...form} key={form.profile.id + form.profile.template} close={() => setForm(null)} />
      </main>
    );

  const sorted = [...profiles].sort((a, b) => b.lastUsed - a.lastUsed || label(a).localeCompare(label(b)));
  return (
    <main className="home">
      <section className="home-saved">
        <h1>{t('homeTitle')}</h1>
        <form
          className="address"
          onSubmit={(event) => {
            event.preventDefault();
            readAddress();
          }}
        >
          <input
            aria-label={t('address')}
            placeholder={t('address')}
            value={address}
            spellCheck={false}
            aria-invalid={bad}
            onChange={(event) => {
              setAddress(event.target.value);
              setBad(false);
            }}
          />
          <button className="main" disabled={!address.trim()}>
            {t('go')}
          </button>
        </form>
        <p className={bad ? 'hint bad' : 'hint'}>{t(bad ? 'badAddress' : 'addressHint')}</p>

        <h2>{t('savedServers')}</h2>
        {sorted.length === 0 && <p className="hint">{t('noServers')}</p>}
        <ul className="servers">
          {sorted.map((profile) => (
            <li key={profile.id}>
              <button className="server" onClick={() => void open(profile)} disabled={busy !== ''}>
                <span className="badge" style={{ '--mark': profile.color || undefined }}>
                  <Icon name={profile.template} size={20} />
                </span>
                <span className="server-text">
                  <strong>{label(profile)}</strong>
                  <small>
                    {profile.user ? `${profile.user}@` : ''}
                    {profile.host}
                  </small>
                </span>
                <small className="server-when">
                  {busy === profile.id ? t('connecting') : formatDate(profile.lastUsed, lang)}
                </small>
              </button>
              <button className="quiet" onClick={() => setForm({ profile })}>
                {t('edit')}
              </button>
              <button className="quiet" onClick={() => removeProfile(profile)}>
                {t('remove')}
              </button>
            </li>
          ))}
        </ul>
        {(filezilla || sshConfig) && (
          <div className="imports">
            {filezilla && (
              <button className="soft" onClick={() => void importServers('filezilla')}>
                {t('importFilezilla')}
              </button>
            )}
            {sshConfig && (
              <button className="soft" onClick={() => void importServers('sshConfig')}>
                {t('importSsh')}
              </button>
            )}
          </div>
        )}
        <footer className="home-foot">
          <KofiButton />
        </footer>
      </section>
      <section className="home-new">
        <h2>{t('newConnection')}</h2>
        {templates.map(({ id, start }) => (
          <button
            key={id}
            className="template"
            onClick={() => setForm({ profile: { ...empty, template: id, ...start } })}
          >
            <Icon name={id} size={26} />
            <span>
              <strong>{t(id as Key)}</strong>
              <small>{t(`${id}Help` as Key)}</small>
            </span>
          </button>
        ))}
        <Nearby
          choose={({ banner: _, ...device }) => {
            const { start } = templates.find(({ id }) => id === device.template) ?? templates[4];
            setForm({ profile: { ...empty, ...start, ...device } });
          }}
        />
      </section>
    </main>
  );
}

/** Looks for the file servers of the home network. */
function Nearby({ choose }: { choose: (device: Device) => void }) {
  const t = useText();
  const [devices, setDevices] = useState<Device[] | null>(null);
  const [share, setShare] = useState<number | null>(null);
  const cancel = useRef(() => {});
  const look = async () => {
    setShare(0);
    setDevices(null);
    try {
      setDevices(
        await runTask<Device[]>(
          'task.nearby',
          {},
          ({ at, of }) => of && setShare(Number(at) / of),
          (stop) => (cancel.current = stop),
        ),
      );
    } catch (error) {
      complain(error);
    }
    setShare(null);
  };
  return (
    <div className="nearby">
      <button className="template" onClick={() => (share === null ? void look() : cancel.current())}>
        <Icon name="radar" size={26} />
        <span>
          <strong>{t(share === null ? 'nearby' : 'nearbyStop')}</strong>
          <small>{t('nearbyHelp')}</small>
        </span>
      </button>
      {share !== null && <progress max={1} value={share} aria-label={t('nearby')} />}
      {devices?.length === 0 && <p className="hint">{t('nearbyNone')}</p>}
      {devices?.map((device) => (
        <button key={device.host + device.port} className="device" onClick={() => choose(device)}>
          <Icon name={device.template} />
          <span className="server-text">
            <strong>
              {device.host}:{device.port}
            </strong>
            <small>{device.banner || device.protocol.toUpperCase()}</small>
          </span>
        </button>
      ))}
    </div>
  );
}
