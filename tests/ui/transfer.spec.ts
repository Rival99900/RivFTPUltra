import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { expect, test, workFolder } from './person';

test('files are dragged from one side to a folder of the other', async ({ page, person }) => {
  const disk = workFolder('vsftpd', 'drag');
  mkdirSync(`${disk}/logs`);
  await person.with({ port: 2101, dir: '/work/drag' });
  await person.row('local', 'hello.txt').click();
  await person.row('local', 'second.txt').click({ modifiers: ['Control'] });
  await expect(page.locator('.bank-local .pane-foot')).toContainText('2 selected');
  const from = (await person.row('local', 'hello.txt').boundingBox())!;
  const to = (await person.row('remote', 'logs').boundingBox())!;
  await page.mouse.move(from.x + 60, from.y + 15);
  await page.mouse.down();
  await page.mouse.move(from.x + 90, from.y + 20, { steps: 3 });
  await expect(page.locator('.ghost')).toHaveText('2 items');
  await page.mouse.move(to.x + 60, to.y + 15, { steps: 6 });
  await page.mouse.up();
  await expect(page.locator('.job.done')).toHaveCount(2);
  expect(readFileSync(`${disk}/logs/hello.txt`, 'utf8')).toBe('hello');
  expect(readFileSync(`${disk}/logs/second.txt`, 'utf8')).toBe('second');
  await expect(page.locator('.bank-local .pane-foot')).toContainText('2 selected');
});

test('a file with the same name is a question', async ({ page, person }) => {
  const { home } = person.computer;
  writeFileSync(`${home}/access.log`, 'mine, longer than the other');
  await person.with({ port: 2101, dir: '/logs' });
  await person.row('remote', 'access.log').click();
  await page.locator('.river').getByRole('button', { name: 'Get' }).click();
  const question = person.dialog('access.log already exists');
  await question.getByRole('button', { name: 'Keep both' }).click();
  await expect(person.row('local', 'access (2).log')).toBeVisible();
  expect(readFileSync(`${home}/access.log`, 'utf8')).toContain('mine');
});

test('two servers side by side exchange a file', async ({ page, person }) => {
  const disk = workFolder('sftp', 'side');
  await person.with(
    { port: 2101, name: 'Old host', dir: '/public_html' },
    { port: 2105, name: 'New host', protocol: 'sftp', dir: disk },
  );
  await page.locator('.bank-local .source').click();
  await page.getByRole('menuitem', { name: 'Old host' }).click();
  await person.row('local', 'css').dblclick();
  await expect(person.row('local', 'style.css')).toBeVisible();
  await page.locator('.bank-local').getByRole('button', { name: 'Parent folder' }).click();
  await person.row('local', 'index.html').click();
  await page.locator('.river').getByRole('button', { name: 'Copy' }).first().click();
  await expect(person.row('remote', 'index.html')).toBeVisible();
  expect(readFileSync(`${disk}/index.html`)).toEqual(
    readFileSync('/tmp/rivftp-lab/vsftpd/public_html/index.html'),
  );

  // The page of the old host shows the same folder, and closing it gives this computer back.
  await page.getByRole('button', { name: 'Close the connection to Old host' }).click();
  await expect(person.row('local', 'hello.txt')).toBeVisible();
});

test('copy on one page, paste on another', async ({ page, person }) => {
  const disk = workFolder('pureftpd', 'paste');
  await person.with(
    { port: 2104, name: 'Target', dir: '/work/paste' },
    { port: 2101, name: 'Source', dir: '/logs' },
  );
  await person.row('remote', 'access.log').click();
  await page.keyboard.press('Control+c');
  await page.keyboard.press('Control+2');
  await expect(page.locator('.tab[aria-current=true]')).toHaveText('Target');
  await page.locator('.bank-remote .list').focus();
  await page.keyboard.press('Control+v');
  await expect(person.row('remote', 'access.log')).toBeVisible();
  expect(existsSync(`${disk}/access.log`)).toBe(true);
});

test('pages are duplicated and closed like in a browser', async ({ page, person }) => {
  await person.with({ port: 2101, name: 'Site', dir: '/logs' });
  await page.getByRole('button', { name: 'Open another page' }).click();
  await page.getByRole('menuitem', { name: 'Duplicate Site' }).click();
  await expect(page.locator('.tab-wrap')).toHaveCount(2);
  await expect(person.row('remote', 'access.log')).toBeVisible();
  await page.keyboard.press('Control+w');
  await expect(page.locator('.tab-wrap')).toHaveCount(1);
  await page.locator('.tab-wrap .tab').click({ button: 'middle' });
  await expect(page.getByRole('heading', { name: 'Where do you want to go?' })).toBeVisible();
});

test('a live folder sends what is saved, until it is stopped', async ({ page, person }) => {
  const disk = workFolder('proftpd', 'live-ui');
  const { home } = person.computer;
  await person.with({ port: 2103, dir: '/work/live-ui' });
  await page.getByRole('button', { name: 'Live folder' }).click();
  await person.dialog().getByRole('button', { name: 'Start' }).click();
  const stop = page.getByRole('button', { name: 'Stop the live folder' });
  await expect(stop).toBeVisible();
  writeFileSync(`${home}/folder/new.css`, 'a {}');
  await expect.poll(() => existsSync(`${disk}/folder/new.css`)).toBe(true);
  await stop.click();
  await expect(page.getByRole('button', { name: 'Live folder' })).toBeVisible();
});
