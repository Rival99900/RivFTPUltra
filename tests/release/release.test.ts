import { execFile } from 'node:child_process';
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { expect, it } from 'vitest';
// @ts-expect-error The script of the workflows has no types.
import { changes, fileName, latest } from '../../.github/scripts/release.mjs';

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
  const older = { apps: [{ versions: [{ version: '0.0.9' }] }] };
  writeFileSync(join(home, 'v0.0.9/altstore-source.json'), JSON.stringify(older));
  mkdirSync(join(root, 'bin'));
  writeFileSync(join(root, 'bin/gh'), fakeGh);
  chmodSync(join(root, 'bin/gh'), 0o755);
  const publish = async (platform: string, files: string[]) => {
    const cwd = join(root, platform);
    mkdirSync(join(cwd, 'out'), { recursive: true });
    for (const name of ['package.json', 'CHANGELOG.md']) cpSync(name, join(cwd, name));
    for (const name of files) writeFileSync(join(cwd, 'out', fileName(version, name)), `content of ${name}`);
    const PATH = `${join(root, 'bin')}${delimiter}${process.env.PATH}`;
    const env = { ...process.env, PATH, TAG: tag, FAKE_GITHUB: home, PAUSE: '5' };
    return (await run(process.execPath, [script, 'publish'], { cwd, env })).stdout;
  };
  const read = (name: string) => readFileSync(join(home, tag, name), 'utf8');
  return { publish, read, has: (name: string) => existsSync(join(home, tag, name)) };
}

it('finds the part of the changelog about one version', () => {
  const text = '# Changelog\n\n## 0.2.0\n\nNew.\n\n### Fixed\n\n- A\n\n## 0.1.0\n\nFirst.\n';
  expect(changes(text, '0.2.0')).toBe('New.\n\n### Fixed\n\n- A');
  expect(changes(text, '0.1')).toBeNull();
});

it('gives both kinds of Macs the same file', () => {
  const list = latest('1.0.0', '', { [fileName('1.0.0', 'mac-universal.app.tar.gz')]: 'signed' });
  expect(Object.keys(list.platforms)).toEqual(['darwin-x86_64', 'darwin-aarch64']);
});

it('publishes the first platform alone, then the others as they come', { timeout: 30_000 }, async () => {
  const { publish, read, has } = github();
  expect(await publish('android', ['android.apk'])).toContain('Still expected: win-x64-setup.exe');
  expect(read('notes')).toContain('Some files are still being built');
  expect(JSON.parse(read('latest.json')).platforms).toEqual({});
  // iPhones keep seeing the version before.
  expect(JSON.parse(read('altstore-source.json')).apps[0].versions[0].version).toBe('0.0.9');

  // Two platforms end at the same moment, and both are in the list of the updates.
  await Promise.all([
    publish('windows', ['win-x64-setup.exe', 'win-x64-setup.exe.sig', 'win-x64-portable.exe']),
    publish('mac', ['mac-universal.dmg', 'mac-universal.app.tar.gz', 'mac-universal.app.tar.gz.sig']),
  ]);
  const { platforms } = JSON.parse(read('latest.json'));
  expect(Object.keys(platforms).sort()).toEqual(['darwin-aarch64', 'darwin-x86_64', 'windows-x86_64']);
  expect(platforms['windows-x86_64'].signature).toBe('content of win-x64-setup.exe.sig');

  await publish('ios', ['ios.ipa']);
  const { versions } = JSON.parse(read('altstore-source.json')).apps[0];
  expect(versions.map((item: { version: string }) => item.version)).toEqual([version, '0.0.9']);
  expect(versions[0].size).toBe('content of ios.ipa'.length);

  const last = await publish('linux', ['linux-x86_64.AppImage', 'linux-amd64.deb', 'linux-arm64.deb']);
  expect(last).toContain('The release is complete.');
  expect(read('notes')).not.toContain('still being built');
  expect(has('latest.json')).toBe(true);
});
