import { useRef, useState, type MouseEvent } from 'react';
import { useText } from '../i18n';
import type { Key } from '../i18n/en';
import {
  complain,
  connect,
  forgetUnfinished,
  importServers,
  label,
  removeProfile,
  resumeUnfinished,
  runTask,
} from '../lib/actions';
import { baseName, formatDate, formatSize, overSsh, parseAddress } from '../lib/format';
import { set, useStore } from '../lib/store';
import { changeTask, removeTask, RHYTHMS, runSaved } from '../lib/saved';
import type { Device, Profile, SavedTask, Template } from '../lib/types';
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
  readOnly: false,
  color: '',
  webAddress: '',
  bookmarks: [],
  lastUsed: 0,
};

/** The same settings for another account or another folder. Its password is not copied. */
const twinOf = (profile: Profile): Profile => ({
  ...profile,
  id: '',
  name: `${label(profile)} (2)`,
  lastUsed: 0,
});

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
  const [wanted, setWanted] = useState('');

  const readAddress = () => {
    const found = parseAddress(address);
    setBad(!found);
    if (!found) return;
    const { path, password, ...rest } = found;
    const template = overSsh(rest.protocol) ? 'ssh' : 'website';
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

  const sorted = profiles
    .filter((item) => `${label(item)} ${item.user}@${item.host}`.toLowerCase().includes(wanted.toLowerCase()))
    .sort((a, b) => b.lastUsed - a.lastUsed || label(a).localeCompare(label(b)));
  const more = (event: MouseEvent, profile: Profile) => {
    const { right, bottom } = event.currentTarget.getBoundingClientRect();
    const items = [
      { label: t('edit'), run: () => setForm({ profile }) },
      { label: t('duplicateServer'), run: () => setForm({ profile: twinOf(profile) }) },
      null,
      { label: t('remove'), danger: true, run: () => removeProfile(profile) },
    ];
    set({ menu: { x: right - 220, y: bottom + 4, items } });
  };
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

        <Unfinished />
        <Tasks />
        <div className="home-title">
          <h2>{t('savedServers')}</h2>
          {profiles.length > 5 && (
            <input
              type="search"
              aria-label={t('findServer')}
              placeholder={t('findServer')}
              value={wanted}
              spellCheck={false}
              onChange={(event) => setWanted(event.target.value)}
            />
          )}
        </div>
        {sorted.length === 0 && wanted && <p className="hint">{t('nothingMatches', { text: wanted })}</p>}
        {profiles.length === 0 && <p className="hint">{t('noServers')}</p>}
        <ul className="servers">
          {sorted.map((profile) => (
            <li
              key={profile.id}
              onContextMenu={(event) => {
                event.preventDefault();
                more(event, profile);
              }}
            >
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
              <button
                className="round"
                aria-label={`${t('moreActions')}, ${label(profile)}`}
                aria-haspopup="menu"
                title={t('moreActions')}
                onClick={(event) => more(event, profile)}
              >
                <Icon name="dots" />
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

/** What the last visit left in the middle. */
function Unfinished() {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const list = useStore((state) => state.unfinished);
  const [busy, setBusy] = useState(false);
  if (list.length === 0) return null;
  const size = list.reduce((sum, item) => sum + item.size, 0);
  const names = list.slice(0, 3).map((item) => baseName(item.local));
  return (
    <div className="unfinished" role="status">
      <Icon name="history" size={22} />
      <span className="server-text">
        <strong>{t('unfinished', { count: list.length })}</strong>
        <small>
          {names.join(', ')}
          {list.length > 3 && '…'} ({formatSize(size, lang)})
        </small>
      </span>
      <button className="soft" disabled={busy} onClick={() => void forgetUnfinished()}>
        {t('unfinishedForget')}
      </button>
      <button
        className="main"
        disabled={busy}
        onClick={() => {
          setBusy(true);
          void resumeUnfinished().finally(() => setBusy(false));
        }}
      >
        {t(busy ? 'connecting' : 'unfinishedResume')}
      </button>
    </div>
  );
}

/** The transfers that start again with one click. */
function Tasks() {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const tasks = useStore((state) => state.tasks);
  const profiles = useStore((state) => state.profiles);
  const [busy, setBusy] = useState('');
  if (tasks.length === 0) return null;
  const run = async (task: SavedTask) => {
    setBusy(task.id);
    await runSaved(task);
    setBusy('');
  };
  const more = (event: MouseEvent, { id, every = 0 }: SavedTask) => {
    const { right, bottom } = event.currentTarget.getBoundingClientRect();
    const items = [
      ...RHYTHMS.map((hours) => ({
        label: t(`every_${hours}`),
        checked: every === hours,
        run: () => changeTask(id, { every: hours }),
      })),
      null,
      { label: t('remove'), danger: true, run: () => removeTask(id) },
    ];
    set({ menu: { x: right - 220, y: bottom + 4, items } });
  };
  return (
    <>
      <h2>{t('yourTasks')}</h2>
      <ul className="servers tasks">
        {tasks.map((task) => {
          const { id, name, way, mode, local, remote, lastRun, every } = task;
          const profile = profiles.find((item) => item.id === task.profile);
          const server = `${profile ? label(profile) : '?'} ${baseName(remote)}`;
          const [from, to] = way === 'upload' ? [baseName(local), server] : [server, baseName(local)];
          return (
            <li key={id}>
              <span className="badge" style={{ '--mark': profile?.color || undefined }}>
                <Icon name="bolt" size={20} />
              </span>
              <span className="server-text">
                <strong>{name}</strong>
                <small title={`${local} ↔ ${remote}`}>
                  {from} → {to}, {t(`task_${mode}`).toLowerCase()}
                  {every ? `, ${t(`every_${every}` as Key).toLowerCase()}` : ''}
                </small>
              </span>
              <small className="server-when">{lastRun ? formatDate(lastRun, lang) : t('taskNever')}</small>
              <button className="main" disabled={busy !== ''} onClick={() => void run(task)}>
                {t(busy === id ? 'connecting' : 'taskRun')}
              </button>
              <button
                className="round"
                aria-label={`${t('moreActions')}, ${name}`}
                aria-haspopup="menu"
                title={t('moreActions')}
                onClick={(event) => more(event, task)}
              >
                <Icon name="dots" />
              </button>
            </li>
          );
        })}
      </ul>
    </>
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
