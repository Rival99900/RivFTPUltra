import { execFile } from 'node:child_process';
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { expect, it } from 'vitest';
// @ts-expect-error The script of the workflows has no types.
import { altstore, changes, fileName, latest, plain, releaseNotes } from '../../.github/scripts/release.mjs';

const run = promisify(execFile);
const script = resolve('.github/scripts/release.mjs');

/** A small `gh` that keeps the releases in a folder. */
const fakeGh = `#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const [, , , action, ...rest] = process.argv;
const home = process.env.FAKE_GITHUB;
const tag = rest[0];
const dir = path.join(home, tag ?? '');
const after = (flag) => rest[rest.indexOf(flag) + 1];
const fail = (text) => { console.error(text); process.exit(1); };
if (action === 'list') {
  const tags = fs.readdirSync(home).map((tagName) => ({ tagName }));
  console.log(JSON.stringify(tags));
} else if (action === 'create') {
  if (fs.existsSync(dir)) fail('already exists');
  fs.mkdirSync(dir);
  fs.copyFileSync(after('--notes-file'), path.join(home, tag, 'notes'));
} else if (!fs.existsSync(dir)) fail('release not found');
else if (action === 'view') {
  const names = fs.readdirSync(dir).filter((name) => name !== 'notes');
  console.log(JSON.stringify({ assets: names.map((name) => ({ name })) }));
} else if (action === 'edit') fs.copyFileSync(after('--notes-file'), path.join(dir, 'notes'));
else if (action === 'delete-asset') fs.rmSync(path.join(dir, rest[1]));
else if (action === 'upload') {
  for (const file of rest.slice(1).filter((item) => item !== '--clobber')) {
    const target = path.join(dir, path.basename(file));
    if (fs.existsSync(target) && !rest.includes('--clobber')) fail('asset exists');
    fs.copyFileSync(file, target);
  }
} else if (action === 'download') {
  const name = after('--pattern');
  if (!fs.existsSync(path.join(dir, name))) fail('no asset');
  fs.copyFileSync(path.join(dir, name), path.join(after('--dir'), name));
}
`;

const { version } = JSON.parse(readFileSync('package.json', 'utf8'));
const tag = `v${version}`;

/** GitHub with an older release, and a way to publish the files of one platform. */
function github() {
  const root = mkdtempSync(join(tmpdir(), 'release-test-'));
  const home = join(root, 'github');
  mkdirSync(join(home, 'v0.0.9'), { recursive: true });
  const older = {
    apps: [{ versions: [{ version: '0.0.9', buildVersion: '1', date: '2026-12-26T21:39:46.428Z' }] }],
  };
  writeFileSync(join(home, 'v0.0.9/altstore-source.json'), JSON.stringify(older));
  mkdirSync(join(root, 'bin'));
  writeFileSync(join(root, 'bin/gh'), fakeGh);
  chmodSync(join(root, 'bin/gh'), 0o755);
  const publish = async (platform: string, files: string[], step = 'publish') => {
    const cwd = join(root, platform);
    mkdirSync(join(cwd, 'out'), { recursive: true });
    for (const name of ['package.json', 'CHANGELOG.md']) cpSync(name, join(cwd, name));
    for (const name of files) writeFileSync(join(cwd, 'out', fileName(version, name)), `content of ${name}`);
    const PATH = `${join(root, 'bin')}${delimiter}${process.env.PATH}`;
    const env = { ...process.env, PATH, TAG: tag, FAKE_GITHUB: home, PAUSE: '5' };
    return (await run(process.execPath, [script, step], { cwd, env })).stdout;
  };
  const read = (name: string) => readFileSync(join(home, tag, name), 'utf8');
  return { publish, read, has: (name: string) => existsSync(join(home, tag, name)) };
}

it('finds the part of the changelog about one version', () => {
  const text = '# Changelog\n\n## 0.2.0\n\nNew.\n\n### Fixed\n\n- A\n\n## 0.1.0\n\nFirst.\n';
  expect(changes(text, '0.2.0')).toBe('New.\n\n### Fixed\n\n- A');
  expect(changes(text, '0.1')).toBeNull();
});

it('writes a source that SideStore and AltStore can read', () => {
  const before = { apps: [{ versions: [{ version: '1.0.0', date: '2026-12-26T21:39:46.428Z' }] }] };
  const news = '- **Bold** and `code`, <kbd>Ctrl</kbd>, [site](https://a.org)';
  const source = altstore('1.1.0', news, Buffer.from('ipa'), before, new Date('2026-12-27T10:00:00Z'));
  const [app] = source.apps;
  // Their reader knows two shapes of dates: a date alone, or one without milliseconds.
  const dates = app.versions.map((item: { date: string }) => item.date);
  expect(dates).toEqual(['2026-12-27', '2026-12-26']);
  expect(app.versions[0].localizedDescription).toBe('• Bold and code, Ctrl, site');
  expect(app.versions[0].size).toBe(3);
  for (const key of ['name', 'bundleIdentifier', 'developerName', 'localizedDescription', 'iconURL'])
    expect(app, key).toHaveProperty(key);
  expect(plain('### **Title**\n\n> _Soft **bold**_ in node_modules')).toBe(
    'Title\n\nSoft bold in node_modules',
  );
});

it('has large titles on the page of the release', () => {
  expect(releaseNotes('1.1.0', '### **Files**\n\n- A', [])).toContain('\n## **Files**\n\n- A\n');
});

it('gives the source to each store of the iPhone', () => {
  const notes = releaseNotes('1.1.0', 'New.', []);
  const source = 'https://github.com/Rival99900/RivFTPUltra/releases/latest/download/altstore-source.json';
  for (const store of ['sidestore', 'altstore', 'feather', 'livecontainer'])
    expect(notes).toContain(`https://altdirect.app/?url=${encodeURIComponent(source)}&r=${store}`);
});

it('gives both kinds of Macs the same file', () => {
  const list = latest('1.0.0', '', { [fileName('1.0.0', 'macOS-update.app.tar.gz')]: 'signed' });
  expect(Object.keys(list.platforms)).toEqual(['darwin-x86_64', 'darwin-aarch64']);
});

it('publishes the first platform alone, then the others as they come', { timeout: 30_000 }, async () => {
  const { publish, read, has } = github();
  expect(await publish('android', ['Android.apk'])).toContain('Still expected: Windows-Setup.exe');
  expect(read('notes')).toContain('Some files are still being built');
  expect(JSON.parse(read('latest.json')).platforms).toEqual({});
  // iPhones keep seeing the version before.
  expect(JSON.parse(read('altstore-source.json')).apps[0].versions[0].version).toBe('0.0.9');

  // Two platforms end at the same moment, and both are in the list of the updates.
  await Promise.all([
    publish('windows', [
      'Windows-Setup.exe',
      'Windows-Setup.exe.sig',
      'Windows-Portable.exe',
      'Windows-Portable.exe.sig',
    ]),
    publish('mac', ['macOS.dmg', 'macOS-update.app.tar.gz', 'macOS-update.app.tar.gz.sig']),
  ]);
  const { platforms } = JSON.parse(read('latest.json'));
  expect(Object.keys(platforms).sort()).toEqual([
    'darwin-aarch64',
    'darwin-x86_64',
    'windows-x86_64',
    'windows-x86_64-portable',
  ]);
  expect(platforms['windows-x86_64'].signature).toBe('content of Windows-Setup.exe.sig');

  await publish('ios', ['iPhone-iPad.ipa']);
  const { versions } = JSON.parse(read('altstore-source.json')).apps[0];
  expect(versions.map((item: { version: string }) => item.version)).toEqual([version, '0.0.9']);
  expect(versions[1]).toEqual({ version: '0.0.9', date: '2026-12-26' });
  expect(versions[0].size).toBe('content of iPhone-iPad.ipa'.length);

  const last = await publish('linux', [
    'Linux.AppImage',
    'Linux.AppImage.sig',
    'Ubuntu-Debian-Chromebook-x64.deb',
    'Ubuntu-Debian-Chromebook-x64.deb.sig',
    'Chromebook-RaspberryPi-arm64.deb',
    'Chromebook-RaspberryPi-arm64.deb.sig',
  ]);
  expect(last).toContain('The release is complete.');
  expect(read('notes')).not.toContain('still being built');
  expect(has('latest.json')).toBe(true);

  // People see no signature, and one platform can still be built again later.
  await publish('linux', [], 'tidy');
  expect(has(fileName(version, 'Windows-Setup.exe.sig'))).toBe(false);
  await publish('android', ['Android.apk']);
  const kept = JSON.parse(read('latest.json')).platforms;
  expect(Object.keys(kept)).toHaveLength(7);
  expect(kept['windows-x86_64'].signature).toBe('content of Windows-Setup.exe.sig');
});
