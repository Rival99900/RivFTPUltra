#!/usr/bin/env node
// Everything a release needs, one step at a time:
//   check                  the versions, the changelog and the secrets agree with TAG
//   collect <name> <path>  puts a built file (or the one of a folder) in out/, with its public name
//   sign                   signs the files of out/ that installed copies download, when Tauri did not
//   tidy                   once every platform is there, removes the files that only served to publish
//   publish                adds out/ to the release of TAG, without waiting for the other platforms
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { appendFileSync, copyFileSync, existsSync, mkdirSync, mkdtempSync } from 'node:fs';
import { readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const OUT = 'out';
const REPOSITORY = process.env.GITHUB_REPOSITORY || 'Rival99900/RivFTPUltra';
const SITE = `https://github.com/${REPOSITORY}`;
const TAG = process.env.TAG ?? '';

/** What a release holds: the end of each file, and who it is for. */
export const downloads = [
  ['Windows-Setup.exe', 'Windows 10 and 11, installer'],
  ['Windows-Portable.exe', 'Windows, nothing to install'],
  ['Linux.AppImage', 'Linux, any distribution'],
  ['Ubuntu-Debian-Chromebook-x64.deb', 'Debian, Ubuntu, Mint, Chromebook (Intel, AMD)'],
  ['Chromebook-RaspberryPi-arm64.deb', 'Chromebook (ARM), Raspberry Pi'],
  ['macOS.dmg', 'macOS 11 and later, every Mac (Intel, M1 and later)'],
  ['Android.apk', 'Android 8 and later'],
  ['iPhone-iPad.ipa', 'iPhone and iPad, iOS 15 and later'],
];

/** The files that installed copies download to replace themselves. */
const updaters = {
  'Windows-Setup.exe': ['windows-x86_64'],
  'Windows-Portable.exe': ['windows-x86_64-portable'],
  'Linux.AppImage': ['linux-x86_64'],
  'Ubuntu-Debian-Chromebook-x64.deb': ['linux-x86_64-deb'],
  'Chromebook-RaspberryPi-arm64.deb': ['linux-aarch64-deb'],
  'macOS-update.app.tar.gz': ['darwin-x86_64', 'darwin-aarch64'],
};

/** The page that opens a store of the iPhone and gives it our source. */
const stores = [
  ['SideStore', 'sidestore'],
  ['AltStore Classic', 'altstore'],
  ['Feather', 'feather'],
  ['LiveContainer', 'livecontainer'],
];
const addTo = (id) =>
  `https://altdirect.app/?url=${encodeURIComponent(`${SITE}/releases/latest/download/altstore-source.json`)}&r=${id}`;

const signed = (names, end) => names.some((name) => name.endsWith(`-${end}.sig`));
const version = () => JSON.parse(readFileSync('package.json', 'utf8')).version;
export const fileName = (number, end) => `RivFTPUltra-${number}-${end}`;
const link = (number, end) => `${SITE}/releases/download/v${number}/${fileName(number, end)}`;

/** The part of the changelog about one version. */
export function changes(text, number) {
  const parts = text.split(/^## /m).slice(1);
  const part = parts.find((item) => item.split('\n', 1)[0].trim().split(' ')[0] === number);
  return part ? part.slice(part.indexOf('\n')).trim() : null;
}

export function releaseNotes(number, news, names) {
  const ready = ([end]) => names.includes(fileName(number, end));
  const missing = downloads.filter((item) => !ready(item)).length;
  const rows = downloads.map((item) => {
    const [end, who] = item;
    return `| ${who} | ${ready(item) ? `[${fileName(number, end)}](${link(number, end)})` : 'still being built'} |`;
  });
  return [
    ...(missing ? ['> Some files are still being built. They appear here by themselves.', ''] : []),
    // On the page of a release, nothing stands above these titles: they can be larger.
    news.replace(/^### /gm, '## '),
    '',
    '## Download',
    '',
    '| For | File |',
    '| --- | --- |',
    ...rows,
    '',
    `iPhone and iPad: add the app to ${stores.map(([name, id]) => `[${name}](${addTo(id)})`).join(', ')}, and the updates follow.`,
    '',
    `How to install on each system: [README](${SITE}#install), [en français](${SITE}/blob/main/README.fr.md#installer).`,
  ].join('\n');
}

/** What installed copies read to know if there is something newer. */
export function latest(number, notes, signatures, date = new Date()) {
  const platforms = {};
  for (const [end, systems] of Object.entries(updaters)) {
    const signature = signatures[fileName(number, end)];
    if (signature) for (const system of systems) platforms[system] = { signature, url: link(number, end) };
  }
  return { version: number, notes, pub_date: date.toISOString(), platforms };
}

/** The words alone: SideStore and AltStore do not read Markdown. */
export const plain = (text) =>
  text
    .replace(/<[^>]+>/g, '')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/^(#+|>) /gm, '')
    .replace(/(?<!\w)_([^_\n]+)_(?!\w)/g, '$1')
    .replace(/^- /gm, '• ')
    .replace(/\*\*|`/g, '');

/** `2026-12-27`. AltStore and SideStore refuse a whole source for a date with milliseconds. */
const day = (date) => new Date(date).toISOString().slice(0, 10);

/** The source that SideStore, AltStore, Feather and LiveContainer read, with the versions before this one. */
export function altstore(number, news, file, before, date = new Date()) {
  const entry = {
    version: number,
    date: day(date),
    localizedDescription: plain(news),
    downloadURL: link(number, 'iPhone-iPad.ipa'),
    size: file.length,
    sha256: createHash('sha256').update(file).digest('hex'),
    minOSVersion: '15.0',
  };
  const older = (before?.apps?.[0]?.versions ?? [])
    .filter((item) => item.version !== number)
    .map(({ buildVersion: _, ...item }) => ({
      ...item,
      ...(item.date && { date: day(item.date) }),
      ...(item.localizedDescription && { localizedDescription: plain(item.localizedDescription) }),
    }));
  const icon = `https://raw.githubusercontent.com/${REPOSITORY}/main/src-tauri/icons/icon.png`;
  return {
    name: 'RivFTPUltra',
    identifier: 'com.rival99900.rivftpultra.source',
    subtitle: 'FTP, FTPS, SFTP and SCP on iPhone and iPad',
    description: 'The iPhone and iPad app of RivFTPUltra, released with the versions for computers.',
    website: SITE,
    iconURL: icon,
    tintColor: '#0B7791',
    apps: [
      {
        name: 'RivFTPUltra',
        bundleIdentifier: 'com.rival99900.rivftpultra',
        developerName: 'Rival99900',
        subtitle: 'Your servers, hidden files included',
        localizedDescription:
          'Browse, edit and move the files of your servers over FTP, FTPS, SFTP and SCP. Hidden files are shown, deletions can be undone, and two servers can exchange files directly.',
        iconURL: icon,
        tintColor: '#0B7791',
        category: 'utilities',
        versions: [entry, ...older].slice(0, 20),
        appPermissions: {
          entitlements: [],
          privacy: {
            NSLocalNetworkUsageDescription:
              'RivFTPUltra connects to the file servers of your own network, such as a console, a NAS or a computer.',
          },
        },
      },
    ],
    news: [],
  };
}

function stop(text) {
  console.log(`::error::${text}`);
  process.exit(1);
}

function check() {
  const number = version();
  const problems = [];
  const cargo = readFileSync('Cargo.toml', 'utf8').match(/^version = "(.+)"$/m)?.[1];
  if (cargo !== number) problems.push(`Cargo.toml says ${cargo}, package.json says ${number}`);
  for (const file of ['CHANGELOG.md', 'CHANGELOG.fr.md'])
    if (!changes(readFileSync(file, 'utf8'), number)) problems.push(`${file} has no "## ${number}"`);
  if (TAG) {
    if (TAG !== `v${number}`) problems.push(`The tag ${TAG} does not match the version ${number}`);
    const secrets = ['TAURI_SIGNING_PRIVATE_KEY', 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD'];
    for (const name of [...secrets, 'ANDROID_KEYSTORE_BASE64', 'ANDROID_KEYSTORE_PASSWORD'])
      if (!process.env[name]) problems.push(`The secret ${name} is missing (Settings, Secrets, Actions)`);
  }
  if (problems.length > 0) stop(problems.join('. '));
  console.log(`Version ${number} is ready${TAG ? ` for ${TAG}` : ' for a trial'}.`);
}

function collect(end, path) {
  if (!existsSync(path)) stop(`${path} was not built`);
  const kind = end.slice(end.indexOf('.'));
  let source = path;
  if (statSync(path).isDirectory()) {
    const found = readdirSync(path).filter((name) => name.endsWith(kind));
    if (found.length !== 1) stop(`${path} holds ${found.length} files ending with ${kind}`);
    source = join(path, found[0]);
  }
  mkdirSync(OUT, { recursive: true });
  const target = join(OUT, fileName(version(), end));
  copyFileSync(source, target);
  if (existsSync(`${source}.sig`)) copyFileSync(`${source}.sig`, `${target}.sig`);
  const size = `${(statSync(target).size / 1048576).toFixed(1)} MB`;
  console.log(`${target}, ${size}`);
  if (process.env.GITHUB_STEP_SUMMARY)
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `- ${fileName(version(), end)}, ${size}\n`);
}

/** Installed copies only accept files signed with our key. Tauri signs some of them by itself. */
function sign() {
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY) return console.log('No key: nothing is signed.');
  for (const end of Object.keys(updaters)) {
    const file = join(OUT, fileName(version(), end));
    if (!existsSync(file) || existsSync(`${file}.sig`)) continue;
    const run = spawnSync('npx', ['tauri', 'signer', 'sign', file], {
      encoding: 'utf8',
      shell: process.platform === 'win32',
    });
    if (run.status !== 0 || !existsSync(`${file}.sig`)) stop(`${file} was not signed: ${run.stderr}`);
    console.log(`${file} is signed`);
  }
}

const pause = (seconds) =>
  new Promise((done) => setTimeout(done, seconds * Number(process.env.PAUSE ?? 1000)));

/** Runs the GitHub tool. The network of a runner can fail for a moment. */
async function gh(args, { tries = 5, quiet = false } = {}) {
  for (let turn = 1; ; turn += 1) {
    const run = spawnSync('gh', args, { encoding: 'utf8' });
    if (run.status === 0) return run.stdout;
    if (turn === tries) {
      if (quiet) return null;
      throw new Error(`gh ${args.join(' ')}: ${run.stderr}`);
    }
    await pause(turn * 5);
  }
}

async function publish() {
  const number = version();
  const news = changes(readFileSync('CHANGELOG.md', 'utf8'), number);
  const work = mkdtempSync(join(tmpdir(), 'release-'));
  const notes = join(work, 'notes.md');
  const names = async () =>
    JSON.parse(await gh(['release', 'view', TAG, '--json', 'assets'])).assets.map(({ name }) => name);
  const upload = (paths, ...more) => gh(['release', 'upload', TAG, ...paths, ...more]);

  // The first platform creates the release. Two of them can be first at the same time.
  if ((await gh(['release', 'view', TAG], { tries: 1, quiet: true })) === null) {
    writeFileSync(notes, releaseNotes(number, news, []));
    const made = ['release', 'create', TAG, '--verify-tag', '--title', TAG, '--notes-file', notes];
    if ((await gh(made, { tries: 1, quiet: true })) === null) await gh(['release', 'view', TAG]);
  }
  await upload(
    readdirSync(OUT).map((name) => join(OUT, name)),
    '--clobber',
  );

  // The iPhone source: the versions before come from the release before.
  const source = join(work, 'altstore-source.json');
  const ipa = join(OUT, fileName(number, 'iPhone-iPad.ipa'));
  if (existsSync(ipa) || !(await names()).includes('altstore-source.json')) {
    const list = JSON.parse(
      await gh(['release', 'list', '--exclude-drafts', '--limit', '20', '--json', 'tagName']),
    );
    const before = list.map(({ tagName }) => tagName).find((tag) => tag !== TAG);
    const asked = before && [
      'release',
      'download',
      before,
      '--pattern',
      'altstore-source.json',
      '--dir',
      work,
    ];
    if (asked) await gh(asked, { tries: 2, quiet: true });
    const kept = existsSync(source) ? JSON.parse(readFileSync(source, 'utf8')) : null;
    if (existsSync(ipa)) {
      writeFileSync(source, `${JSON.stringify(altstore(number, news, readFileSync(ipa), kept), null, 2)}\n`);
      await upload([source], '--clobber');
      // Until its own app is ready, a new release shows the source of the one before. Without
      // --clobber: the real one may have come in the meantime.
    } else if (kept) await gh(['release', 'upload', TAG, source], { tries: 1, quiet: true });
  }

  // A finished release keeps its signatures in latest.json only.
  const kept = mkdtempSync(join(work, 'kept-'));
  const held = await names();
  if (Object.keys(updaters).some((end) => held.includes(fileName(number, end)) && !signed(held, end)))
    await gh(['release', 'download', TAG, '--pattern', 'latest.json', '--dir', kept], { quiet: true });
  const old = existsSync(join(kept, 'latest.json'))
    ? JSON.parse(readFileSync(join(kept, 'latest.json'), 'utf8')).platforms
    : {};

  // The list for the updates and the notes are made from what the release holds now, and made
  // again when another platform came at the same time.
  let seen = await names();
  for (;;) {
    const signatures = {};
    for (const [end, [system]] of Object.entries(updaters))
      if (old[system]) signatures[fileName(number, end)] = old[system].signature;
    for (const name of seen.filter((item) => item.endsWith('.sig'))) {
      const dir = mkdtempSync(join(work, 'sig-'));
      await gh(['release', 'download', TAG, '--pattern', name, '--dir', dir]);
      signatures[name.slice(0, -4)] = readFileSync(join(dir, name), 'utf8').trim();
    }
    const file = join(work, 'latest.json');
    writeFileSync(file, `${JSON.stringify(latest(number, news, signatures), null, 2)}\n`);
    await upload([file], '--clobber');
    writeFileSync(notes, releaseNotes(number, news, seen));
    await gh(['release', 'edit', TAG, '--notes-file', notes]);
    await pause(8);
    const now = await names();
    const ours = (list) =>
      list
        .filter((name) => name.startsWith('RivFTPUltra-'))
        .sort()
        .join();
    if (ours(now) === ours(seen)) break;
    seen = now;
  }
  const left = downloads.filter(([end]) => !seen.includes(fileName(number, end))).map(([end]) => end);
  console.log(`Published: ${readdirSync(OUT).join(', ')}`);
  console.log(left.length > 0 ? `Still expected: ${left.join(', ')}` : 'The release is complete.');
}

/** The signatures are in latest.json by now: people only see files that they can use. */
async function tidy() {
  const number = version();
  const { assets } = JSON.parse(await gh(['release', 'view', TAG, '--json', 'assets']));
  const seen = assets.map(({ name }) => name);
  const missing = [...downloads.map(([end]) => end), ...Object.keys(updaters)]
    .map((end) => fileName(number, end))
    .filter((name) => !seen.includes(name));
  if (missing.length > 0) stop(`The release has no ${missing.join(', ')}`);
  const work = mkdtempSync(join(tmpdir(), 'release-'));
  await gh(['release', 'download', TAG, '--pattern', 'latest.json', '--dir', work]);
  const { platforms } = JSON.parse(readFileSync(join(work, 'latest.json'), 'utf8'));
  const unknown = Object.values(updaters)
    .flat()
    .filter((system) => !platforms[system]);
  if (unknown.length > 0) stop(`latest.json has nothing for ${unknown.join(', ')}`);
  for (const name of seen.filter((item) => item.endsWith('.sig')))
    await gh(['release', 'delete-asset', TAG, name, '--yes']);
  console.log(`${TAG} is complete: ${downloads.length} files to choose from.`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [step, ...args] = process.argv.slice(2);
  if (step === 'check') check();
  else if (step === 'collect') collect(args[0], args[1]);
  else if (step === 'sign') sign();
  else if (step === 'publish') await publish();
  else if (step === 'tidy') await tidy();
  else stop(`Unknown step ${step}`);
}
