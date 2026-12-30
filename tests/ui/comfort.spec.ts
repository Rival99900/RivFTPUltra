import { existsSync, mkdirSync, readFileSync, readdirSync, utimesSync, writeFileSync } from 'node:fs';
import { expect, settings, test, workFolder, type Person } from './person';

/** A page on a folder of its own. */
async function open(person: Person, name: string, files: Record<string, string>): Promise<string> {
  const disk = workFolder('vsftpd', name);
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(`${disk}/${path}`.replace(/\/[^/]*$/, ''), { recursive: true });
    writeFileSync(`${disk}/${path}`, text);
  }
  await person.with({ port: 2101, dir: `/work/${name}` });
  return disk;
}

const tool = async (person: Person, name: string) => {
  await person.page.locator('.tools-button').click();
  await person.dialog('Toolbox').getByText(name, { exact: true }).click();
};

test('a file that comes down has its own name from the first byte', async ({ page, person }) => {
  const disk = workFolder('pureftpd', 'ui-name');
  writeFileSync(`${disk}/save.bin`, Buffer.alloc(9_000_000, 7));
  await person.engine('settings.save', { settings: { ...settings, speedLimit: 4 } });
  await person.with({ port: 2104, dir: '/work/ui-name' });
  await person.row('remote', 'save.bin').click();
  await page.locator('.river').getByRole('button', { name: 'Get' }).click();
  await expect(page.locator('.job.running')).toBeVisible();
  await expect.poll(() => readdirSync(person.computer.home)).toContain('save.bin');
  expect(readdirSync(person.computer.home).filter((name) => name.includes('rivpart'))).toEqual([]);
  await expect(page.locator('.job.done')).toHaveCount(1);
  expect(readFileSync(`${person.computer.home}/save.bin`)).toHaveLength(9_000_000);
});

test('a router without SFTP opens all the same', async ({ page, person }) => {
  const disk = workFolder('scp', 'ui');
  writeFileSync(`${disk}/config.txt`, 'one');
  await person.fillForm(2108, 'Something else', 'scp');
  await person.dialog().getByRole('button', { name: 'Trust and connect' }).click();
  await expect(page.locator('.bank-remote .row').first()).toBeVisible();
  await person.goTo(disk);
  await expect(person.row('remote', 'config.txt')).toBeVisible();
  await person.row('local', 'hello.txt').click();
  await page.locator('.river').getByRole('button', { name: 'Send' }).click();
  await expect(person.row('remote', 'hello.txt')).toBeVisible();
  expect(readFileSync(`${disk}/hello.txt`, 'utf8')).toBe('hello');

  await page.getByRole('button', { name: 'About this server' }).click();
  const about = person.dialog('About this server');
  await expect(about.locator('.facts')).toContainText('SCP');
  await about
    .getByRole('textbox', { name: 'Run a command on the server' })
    .fill('cat config.txt; ls | wc -l');
  await page.keyboard.press('Enter');
  await expect(about.locator('pre').first()).toHaveText(/one\s*2/);
});

test('a locked server only gives', async ({ page, person }) => {
  const disk = await open(person, 'ui-lock', { 'a.txt': 'a' });
  await tool(person, 'Lock this server');
  await expect(page.locator('.chip.locked')).toBeVisible();
  await person.row('remote', 'a.txt').click();
  await page.keyboard.press('Delete');
  await expect(page.locator('.toast.bad')).toContainText('This server is locked');
  expect(existsSync(`${disk}/a.txt`)).toBe(true);
  await page.locator('.river').getByRole('button', { name: 'Get' }).click();
  await expect(person.row('local', 'a.txt')).toBeVisible();
  await page.locator('.chip.locked').click();
  await person.dialog('Unlock this server?').getByRole('button', { name: 'Unlock this server' }).click();
  await expect(page.locator('.chip.locked')).toHaveCount(0);
  await page.locator('.bank-remote .list').focus();
  await page.keyboard.press('Delete');
  await expect(person.row('remote', 'a.txt')).toHaveCount(0);
});

test('two versions of a text, line by line', async ({ page, person }) => {
  const text = Array.from({ length: 40 }, (_, at) => `line ${at}`);
  await open(person, 'ui-texts', { 'hello.txt': text.join('\n') });
  writeFileSync(`${person.computer.home}/hello.txt`, text.with(20, 'mine').join('\n'));
  await person.row('remote', 'hello.txt').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'See the differences' }).click();
  const dialog = person.dialog('See the differences');
  await expect(dialog.locator('.lines .gone')).toContainText('line 20');
  await expect(dialog.locator('.lines .new')).toContainText('mine');
  await expect(dialog).toContainText('1 removed, 1 added');
  await expect(dialog.locator('.folded').first()).toHaveText('17 identical lines');
  await dialog.getByRole('button', { name: 'Show everything' }).click();
  await expect(dialog.locator('.lines > div')).toHaveCount(41);
  await page.keyboard.press('Escape');

  // The same from the question that a transfer asks.
  await person.row('remote', 'hello.txt').click();
  await page.locator('.river').getByRole('button', { name: 'Get' }).click();
  await person
    .dialog('hello.txt already exists')
    .getByRole('button', { name: 'See the differences' })
    .click();
  await expect(dialog.locator('.lines .new')).toContainText('line 20');
  await page.keyboard.press('Escape');
  await person.dialog('hello.txt already exists').getByRole('button', { name: 'Keep the old one' }).click();
  await expect(page.locator('.job.skipped')).toHaveCount(1);
});

test('one side becomes the copy of the other, and the rest goes to the bin', async ({ page, person }) => {
  const disk = await open(person, 'ui-mirror', { 'old.txt': 'old', 'hello.txt': 'server', 'a.psd': '' });
  await person.engine('settings.save', { settings: { ...settings, skipNames: '*.psd' } });
  await page.reload();
  await page.getByRole('button', { name: 'Compare both sides' }).click();
  const dialog = person.dialog('Compare both sides');
  await dialog.getByRole('button', { name: 'Compare', exact: true }).click();
  await dialog.getByRole('button', { name: 'The server becomes like here' }).click();
  await expect(dialog).not.toContainText('a.psd');
  await dialog.getByRole('button', { name: 'Send 2, 1 to the bin' }).click();
  await expect(page.locator('.job.done')).toHaveCount(2);
  await expect.poll(() => existsSync(`${disk}/old.txt`)).toBe(false);
  expect(readFileSync(`${disk}/hello.txt`, 'utf8')).toBe('hello');
  await page.locator('.toast').getByRole('button', { name: 'Undo' }).click();
  await expect.poll(() => existsSync(`${disk}/old.txt`)).toBe(true);
});

test('folders have a weight, and names are picked by a pattern', async ({ page, person }) => {
  await open(person, 'ui-weight', { 'big/a': 'x'.repeat(5000), 'small/a': 'x', 'b.jpg': '', 'c.jpg': '' });
  const list = page.locator('.bank-remote .list');
  await list.click({ button: 'right', position: { x: 60, y: 220 } });
  await page.getByRole('menuitem', { name: 'Weigh the folders' }).click();
  await expect(person.row('remote', 'big')).toContainText('4.9 KB');
  await expect(person.row('remote', 'small')).toContainText('1 B');
  await page.locator('.bank-remote .columns').getByRole('button', { name: 'Size' }).click();
  await expect(page.locator('.bank-remote .row').first()).toContainText('big');

  await list.focus();
  await page.keyboard.press('Control+Shift+A');
  await person.dialog('Select by name').getByRole('textbox').fill('*.jpg');
  await page.keyboard.press('Enter');
  const foot = page.locator('.bank-remote .pane-foot');
  await expect(foot).toContainText('2 selected');
  await list.focus();
  await page.keyboard.press('Control+i');
  await expect(foot).toContainText('2 folders selected');
});

test('what was cut by a restart goes on', async ({ page, person }) => {
  const disk = workFolder('vsftpd', 'ui-left');
  writeFileSync(`${disk}/movie.bin`, 'whole file');
  const profile = { name: 'Host', host: '127.0.0.1', port: 2101, protocol: 'ftp', user: 'rivlab' };
  const saved = await person.engine('profile.save', { profile: { ...profile, savePassword: false } });
  const local = `${person.computer.home}/movie.bin`;
  writeFileSync(local, 'whole');
  const job = { profile: saved.profile.id, way: 'download', local, remote: '/work/ui-left/movie.bin' };
  await person.engine('memo.save', {
    name: 'left',
    value: [{ ...job, size: 10, mtime: null, choice: 'resume' }],
  });
  await page.reload();
  await expect(page.locator('.unfinished')).toContainText('1 transfer was not finished');
  await page.locator('.unfinished').getByRole('button', { name: 'Continue' }).click();
  await person.dialog().getByLabel('Password').fill('rivlab-pass');
  await page.keyboard.press('Enter');
  await expect(page.locator('.job.done')).toHaveCount(1);
  expect(readFileSync(local, 'utf8')).toBe('whole file');
  expect(await person.engine('memo.load', { name: 'left' })).toEqual([]);
});

test('the computer can rest once everything has arrived', async ({ page, person }) => {
  const disk = workFolder('pureftpd', 'ui-rest');
  writeFileSync(`${disk}/save.bin`, Buffer.alloc(6_000_000, 7));
  await person.engine('settings.save', { settings: { ...settings, speedLimit: 4 } });
  await person.with({ port: 2104, dir: '/work/ui-rest' });
  await person.row('remote', 'save.bin').click();
  await page.locator('.river').getByRole('button', { name: 'Get' }).click();
  await page.getByLabel('When everything is finished').selectOption('off');
  const question = person.dialog('The transfers are finished');
  await expect(question).toContainText(/turns off in \d+ seconds/);
  await question.getByRole('button', { name: 'Do nothing' }).click();
  await expect(question).toHaveCount(0);
  await expect(page.locator('.job.done')).toHaveCount(1);
});

test('the speed is told in plain words', async ({ person }) => {
  const disk = await open(person, 'ui-speed', {});
  await tool(person, 'Speed test');
  const dialog = person.dialog('Speed test');
  await dialog.getByRole('button', { name: 'Start' }).click();
  await expect(dialog.locator('.gauge strong').first()).toContainText('/s');
  await expect(dialog.locator('.gauge').last()).toContainText('1 GB in');
  await expect(dialog).toContainText('The server answers in');
  expect(readdirSync(disk)).toEqual([]);
});

test('a task starts on its own when its time has come', async ({ page, person }) => {
  const disk = workFolder('sftp', 'ui-alone');
  writeFileSync(`${disk}/data.txt`, 'fresh');
  utimesSync(`${disk}/data.txt`, 1_700_000_000, 1_700_000_000);
  const profile = { name: 'Box', host: '127.0.0.1', port: 2105, protocol: 'sftp', user: 'rivlab' };
  const saved = await person.engine('profile.save', { profile: { ...profile, savePassword: false } });
  await person.with({ port: 2105, protocol: 'sftp' });
  await person.engine('session.open', { session: 'box', profile: saved.profile, password: 'rivlab-pass' });
  const local = `${person.computer.home}/copy`;
  mkdirSync(local);
  const task = { id: 't', name: 'Nightly', profile: saved.profile.id, way: 'download', mode: 'newer' };
  await person.engine('memo.save', {
    name: 'tasks',
    value: [{ ...task, local, remote: disk, lastRun: 1, every: 24 }],
  });
  await page.reload();
  await expect(page.locator('.toast').first()).toContainText('Nightly is starting on its own', {
    timeout: 8000,
  });
  await expect
    .poll(() => existsSync(`${local}/data.txt`) && readFileSync(`${local}/data.txt`, 'utf8'))
    .toBe('fresh');
});

test('everything can be made larger', async ({ page, person }) => {
  await person.with({ port: 2101 });
  const height = async () => (await page.locator('.top').boundingBox())!.height;
  const before = await height();
  await page.keyboard.press('Control++');
  await expect.poll(height).toBeGreaterThan(before);
  await page.keyboard.press('Control+0');
  await expect.poll(height).toBe(before);
});
