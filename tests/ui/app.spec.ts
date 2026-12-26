import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// These tests use the interface like a person would, on real servers. See tests/servers/lab.sh.
const LAB = '/tmp/rivftp-lab';
const HOME = `${LAB}/home`;

const row = (page: Page, side: 'local' | 'remote', name: string) =>
  page.locator(`.${side} .row`).filter({ has: page.getByText(name, { exact: true }) });

async function engine(page: Page, name: string, args = {}) {
  const answer = await page.request.post('/call', { data: { name, args } });
  return answer.json();
}

async function connect(page: Page, port: number, choice = 'Something else', protocol = 'ftp') {
  await page.getByRole('button', { name: choice }).click();
  await page.getByRole('textbox', { name: 'Server', exact: true }).fill('127.0.0.1');
  await page.getByLabel('Port').fill(String(port));
  await page.getByLabel('User name').fill('rivlab');
  await page.getByLabel('Password', { exact: true }).fill('rivlab-pass');
  if (choice === 'Something else') await page.getByLabel('Connection type').selectOption(protocol);
  await page.getByRole('button', { name: 'Connect without saving' }).click();
}

test.beforeEach(async ({ page }) => {
  rmSync('/tmp/rivftp-lab/home', { recursive: true, force: true });
  mkdirSync(`${HOME}/folder`, { recursive: true });
  writeFileSync(`${HOME}/hello.txt`, 'hello');
  writeFileSync(`${HOME}/second.txt`, 'second');
  const { sessions, profiles } = await engine(page, 'app.start');
  for (const { id } of sessions) await engine(page, 'session.close', { session: id });
  for (const { id } of profiles) await engine(page, 'profile.delete', { id });
  await engine(page, 'transfer.clear');
  await engine(page, 'settings.save', { settings: { lang: 'en', theme: 'light' } });
  await page.goto('/');
});

test('hidden files are visible, and one click hides them', async ({ page }) => {
  await connect(page, 2101);
  await expect(row(page, 'remote', '.env')).toBeVisible();
  await expect(page.locator('.remote .pane-foot')).toContainText('4 hidden');
  await page.locator('.remote .lantern').click();
  await expect(row(page, 'remote', '.env')).toHaveCount(0);
  await expect(row(page, 'remote', 'backups')).toBeVisible();
});

test('the deep look finds a file that no listing shows', async ({ page }) => {
  await connect(page, 2103);
  await expect(row(page, 'remote', '.bashrc')).toBeVisible();
  await expect(row(page, 'remote', '.env')).toHaveCount(0);
  await page.getByRole('button', { name: 'Look deeper' }).click();
  await page.getByRole('button', { name: 'Start' }).click();
  await expect(row(page, 'remote', '.env')).toContainText('never listed');
  // It opens like any other file.
  await row(page, 'remote', '.env').dblclick();
  await expect(page.locator('.cm-content')).toContainText('APP_ENV=demo');
});

test('a new certificate is a question', async ({ page }) => {
  await engine(page, 'trust.add', { address: '127.0.0.1:2102', fingerprint: '' });
  await connect(page, 2102, 'Website');
  const question = page.getByRole('dialog');
  await expect(question).toContainText('Fingerprint');
  await question.getByRole('button', { name: /trust/i }).click();
  await expect(page.locator('.remote .chip')).toHaveText('Encrypted');
});

test('no password leaves in clear without a yes', async ({ page }) => {
  await connect(page, 2101, 'Website');
  const question = page.getByRole('dialog', { name: 'This server does not encrypt anything' });
  await question.getByRole('button', { name: 'Connect without encryption' }).click();
  await expect(page.locator('.remote .chip')).toHaveText('Not encrypted');
});

test('files are dragged from one side to a folder of the other', async ({ page }) => {
  await connect(page, 2101);
  await row(page, 'local', 'hello.txt').click();
  await row(page, 'local', 'second.txt').click({ modifiers: ['Control'] });
  await expect(page.locator('.local .pane-foot')).toContainText('2 selected');
  await expect(row(page, 'remote', 'logs')).toBeVisible();
  const from = (await row(page, 'local', 'hello.txt').boundingBox())!;
  const to = (await row(page, 'remote', 'logs').boundingBox())!;
  await page.mouse.move(from.x + 60, from.y + 15);
  await page.mouse.down();
  await page.mouse.move(from.x + 90, from.y + 20, { steps: 3 });
  await expect(page.locator('.ghost')).toHaveText('2 items');
  await page.mouse.move(to.x + 60, to.y + 15, { steps: 6 });
  await page.mouse.up();
  await expect(page.locator('.job.done')).toHaveCount(2);
  expect(readFileSync(`${LAB}/vsftpd/logs/hello.txt`, 'utf8')).toBe('hello');
  expect(readFileSync(`${LAB}/vsftpd/logs/second.txt`, 'utf8')).toBe('second');
  await expect(page.locator('.local .pane-foot')).toContainText('2 selected');
  rmSync(`${LAB}/vsftpd/logs/hello.txt`);
  rmSync(`${LAB}/vsftpd/logs/second.txt`);
});

test('a file with the same name is a question', async ({ page }) => {
  writeFileSync(`${HOME}/access.log`, 'mine, longer than the other');
  await connect(page, 2101);
  await row(page, 'remote', 'logs').dblclick();
  await row(page, 'remote', 'access.log').click();
  await page.locator('.river').getByRole('button', { name: 'Get' }).click();
  const question = page.getByRole('dialog', { name: 'access.log already exists' });
  await question.getByRole('button', { name: 'Keep both' }).click();
  await expect(row(page, 'local', 'access (2).log')).toBeVisible();
  expect(readFileSync(`${HOME}/access.log`, 'utf8')).toContain('mine');
});

test('everything works from the keyboard', async ({ page }) => {
  await connect(page, 2106);
  const list = page.locator('.remote .list');
  await expect(row(page, 'remote', 'logs')).toBeVisible();
  await list.focus();
  await page.keyboard.press('l');
  await page.keyboard.press('l');
  await expect(page.locator('.remote .row.at')).toContainText('logs');
  await page.keyboard.press('Enter');
  await expect(row(page, 'remote', 'access.log')).toBeVisible();
  await page.keyboard.press('Backspace');
  await expect(page.locator('.remote .row.at')).toContainText('logs');

  await page.keyboard.press('Control+k');
  await page.keyboard.type('new fold');
  await page.keyboard.press('Enter');
  await page.keyboard.type('made by keys');
  await page.keyboard.press('Enter');
  await expect(row(page, 'remote', 'made by keys')).toBeVisible();
  await list.focus();
  await page.keyboard.press('Delete');
  await page.keyboard.press('Enter');
  await expect(row(page, 'remote', 'made by keys')).toHaveCount(0);
  expect(existsSync(`${LAB}/console/made by keys`)).toBe(false);
});

test('a file is edited on the server', async ({ page }) => {
  await connect(page, 2104);
  await row(page, 'remote', 'public_html').first().dblclick();
  await row(page, 'remote', '.user.ini').dblclick();
  await page.locator('.cm-content').press('Control+End');
  await page.keyboard.type('; edited');
  await page.keyboard.press('Control+s');
  await expect(page.locator('.toast.good')).toContainText('Saved');
  const file = `${LAB}/pureftpd/public_html/.user.ini`;
  expect(readFileSync(file, 'utf8')).toMatch(/64M\n.*; edited$/s);
});

test('a saved server comes back, and the search shows hidden files', async ({ page }) => {
  await page.getByLabel('Paste an address').fill('ftp://rivlab@127.0.0.1:2101/public_html');
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByLabel('Name', { exact: true }).fill('My site');
  await page.getByLabel('Password', { exact: true }).fill('rivlab-pass');
  await page.getByText('More options').click();
  await page.getByLabel('Connection type').selectOption('ftp');
  await page.getByLabel(/Remember it/).uncheck();
  await page.getByRole('button', { name: 'Save and connect' }).click();
  await expect(row(page, 'remote', 'index.html')).toBeVisible();
  await page.getByRole('button', { name: 'Search on the server' }).click();
  await page.keyboard.type('.htaccess');
  await page.keyboard.press('Enter');
  await expect(page.locator('.result')).toContainText('/public_html');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Servers', exact: true }).click();
  await expect(page.locator('.server')).toContainText('My site');
  expect(readFileSync(`${LAB}/app-data/servers.json`, 'utf8')).not.toContain('rivlab-pass');
});

for (const lang of ['en', 'fr'])
  test(`nothing overflows in the smallest window (${lang})`, async ({ page }) => {
    await page.setViewportSize({ width: 900, height: 560 });
    await connect(page, 2101);
    await expect(row(page, 'remote', '.git')).toBeVisible();
    await engine(page, 'settings.save', { settings: { lang, theme: 'dark' } });
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('lang', lang);
    await expect(page.locator('.remote .row').first()).toBeVisible();
    const wide = await page.evaluate(() =>
      [
        ...document.querySelectorAll(
          '.top, .toolbar, .pane-head, .path, .find, .columns, .pane-foot, .dock header',
        ),
      ]
        .filter((box) => box.scrollWidth > box.clientWidth + 1)
        .map((box) => box.className || box.parentElement?.className),
    );
    expect(wide).toEqual([]);
  });
