import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { expect, LAB, test, workFolder } from './person';

test('hidden files are visible, and one click hides them', async ({ page, person }) => {
  await person.fillForm(2101);
  await expect(person.row('remote', '.env')).toBeVisible();
  await expect(page.locator('.bank-remote .pane-foot')).toContainText(/\d hidden/);
  await page.locator('.bank-remote .lantern').click();
  await expect(person.row('remote', '.env')).toHaveCount(0);
  await expect(person.row('remote', 'backups')).toBeVisible();
});

test('the deep look finds a file that no listing shows', async ({ page, person }) => {
  await person.with({ port: 2103 });
  await expect(person.row('remote', '.env')).toHaveCount(0);
  await page.getByRole('button', { name: 'Look deeper' }).click();
  await page.getByRole('button', { name: 'Start' }).click();
  await expect(person.row('remote', '.env')).toContainText('never listed');
  // It opens like any other file.
  await person.row('remote', '.env').dblclick();
  await expect(page.locator('.cm-content')).toContainText('APP_ENV=demo');
});

test('a new certificate is a question', async ({ page, person }) => {
  await person.engine('trust.add', { address: '127.0.0.1:2102', fingerprint: '' });
  await person.fillForm(2102, 'Website');
  await expect(person.dialog()).toContainText('Fingerprint');
  await person.dialog().getByRole('button', { name: /trust/i }).click();
  await expect(page.locator('.bank-remote .chip')).toHaveText('Encrypted');
});

test('no password leaves in clear without a yes', async ({ page, person }) => {
  await person.fillForm(2101, 'Website');
  await person
    .dialog('This server does not encrypt anything')
    .getByRole('button', { name: /without/ })
    .click();
  await expect(page.locator('.bank-remote .chip')).toHaveText('Not encrypted');
});

test('everything works from the keyboard', async ({ page, person }) => {
  const disk = workFolder('console', 'keys');
  mkdirSync(`${disk}/logs`);
  writeFileSync(`${disk}/logs/access.log`, 'log');
  writeFileSync(`${disk}/last.txt`, 'last');
  await person.with({ port: 2106, dir: '/work/keys' });
  await page.locator('.bank-remote .list').focus();
  await page.keyboard.press('l');
  await expect(page.locator('.bank-remote .row.at')).toContainText('logs');
  await page.keyboard.press('Enter');
  await expect(person.row('remote', 'access.log')).toBeVisible();
  await page.keyboard.press('Backspace');
  await expect(page.locator('.bank-remote .row.at')).toContainText('logs');

  await page.keyboard.press('Control+k');
  await page.keyboard.type('new fold');
  await page.keyboard.press('Enter');
  await page.keyboard.type('made by keys');
  await page.keyboard.press('Enter');
  await expect(person.row('remote', 'made by keys')).toBeVisible();
  await page.locator('.bank-remote .list').focus();
  await page.keyboard.press('Shift+Delete');
  await page.keyboard.press('Enter');
  await expect(person.row('remote', 'made by keys')).toHaveCount(0);
  expect(existsSync(`${disk}/made by keys`)).toBe(false);
});

test('a deletion on the server is undone in one click', async ({ page, person }) => {
  const disk = workFolder('vsftpd', 'undo');
  writeFileSync(`${disk}/precious.txt`, 'precious');
  await person.with({ port: 2101, dir: '/work/undo' });
  await person.row('remote', 'precious.txt').click();
  await page.keyboard.press('Delete');
  await expect(person.row('remote', 'precious.txt')).toHaveCount(0);
  expect(existsSync(`${disk}/precious.txt`)).toBe(false);
  await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect(person.row('remote', 'precious.txt')).toBeVisible();
  expect(readFileSync(`${disk}/precious.txt`, 'utf8')).toBe('precious');
});

test('many files are renamed at once, after a look at the result', async ({ page, person }) => {
  const disk = workFolder('pureftpd', 'batch');
  for (const name of ['IMG 1.jpg', 'IMG 2.jpg', 'notes.txt']) writeFileSync(`${disk}/${name}`, name);
  await person.with({ port: 2104, dir: '/work/batch' });
  await person.row('remote', 'IMG 1.jpg').click();
  await person.row('remote', 'IMG 2.jpg').click({ modifiers: ['Control'] });
  await page.keyboard.press('F2');
  const dialog = person.dialog('Rename these items');
  await dialog.getByLabel('Find').fill('IMG ');
  await dialog.getByLabel('Replace with').fill('Holidays ');
  await expect(dialog.locator('.names .new').first()).toHaveText('Holidays 1.jpg');
  await dialog.getByRole('button', { name: 'Rename' }).click();
  await expect(person.row('remote', 'Holidays 2.jpg')).toBeVisible();
  expect(readFileSync(`${disk}/Holidays 1.jpg`, 'utf8')).toBe('IMG 1.jpg');
});

test('a file is edited on the server, and its previous version comes back', async ({ page, person }) => {
  const disk = workFolder('pureftpd', 'edit');
  writeFileSync(`${disk}/.user.ini`, 'memory_limit = 64M\n');
  await person.with({ port: 2104, dir: '/work/edit' });
  await person.row('remote', '.user.ini').dblclick();
  await page.locator('.cm-content').press('Control+End');
  await page.keyboard.type('; edited');
  await page.keyboard.press('Control+s');
  await expect(page.locator('.toast.good')).toContainText('Saved');
  expect(readFileSync(`${disk}/.user.ini`, 'utf8')).toBe('memory_limit = 64M\n; edited');

  await page.getByLabel('Previous versions').selectOption({ index: 1 });
  await expect(page.locator('.cm-content')).not.toContainText('edited');
  await page.locator('.cm-content').press('Control+s');
  await expect.poll(() => readFileSync(`${disk}/.user.ini`, 'utf8')).toBe('memory_limit = 64M\n');
});

test('pictures are seen in the gallery', async ({ page, person }) => {
  const disk = workFolder('sftp', 'gallery');
  const dot =
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
  writeFileSync(`${disk}/dot.png`, Buffer.from(dot, 'base64'));
  writeFileSync(`${disk}/text.txt`, 'text');
  await person.with({ port: 2105, protocol: 'sftp', dir: disk });
  await page.locator('.bank-remote').getByRole('button', { name: 'Show as a gallery' }).click();
  await expect(person.row('remote', 'dot.png').locator('img')).toHaveAttribute('src', /^data:image/);
  await expect(person.row('remote', 'text.txt').locator('svg')).toBeVisible();
  await page.locator('.bank-remote .list').focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(person.row('remote', 'text.txt')).toHaveAttribute('aria-selected', 'true');
});

test('a favorite folder is one click away', async ({ page, person }) => {
  await person.with({ port: 2101 });
  await person.row('remote', 'public_html').first().dblclick();
  await expect(person.row('remote', 'index.html')).toBeVisible();
  const star = page.locator('.bank-remote').getByRole('button', { name: 'Favorites' });
  await star.click();
  await page.getByRole('menuitem', { name: 'Add this folder' }).click();
  await page.locator('.bank-remote').getByRole('button', { name: 'Parent folder' }).click();
  await star.click();
  await page.getByRole('menuitem', { name: '/public_html' }).click();
  await expect(person.row('remote', 'index.html')).toBeVisible();
});

test('a saved server comes back, and the search shows hidden files', async ({ page, person }) => {
  await page.getByLabel('Paste an address').fill('ftp://rivlab@127.0.0.1:2101/public_html');
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByLabel('Name', { exact: true }).fill('My site');
  await page.getByLabel('Password', { exact: true }).fill('rivlab-pass');
  await page.getByText('More options').click();
  await page.getByLabel('Connection type').selectOption('ftp');
  await page.getByRole('button', { name: 'Green' }).click();
  await page.getByLabel(/Remember it/).uncheck();
  await page.getByRole('button', { name: 'Save and connect' }).click();
  await expect(person.row('remote', 'index.html')).toBeVisible();
  await expect(page.locator('.tab-wrap.marked')).toBeVisible();
  await page.getByRole('button', { name: 'Search on the server' }).click();
  await page.keyboard.type('.htaccess');
  await page.keyboard.press('Enter');
  await expect(page.locator('.result')).toContainText('/public_html');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Servers', exact: true }).click();
  await expect(page.locator('.server')).toContainText('My site');
  const saved = readFileSync(`${person.computer.home}/../data/servers.json`, 'utf8');
  expect(saved).toContain('My site');
  expect(saved).not.toContain('rivlab-pass');
  expect(existsSync(LAB)).toBe(true);
});

test('a server of the home network asks only once to go without encryption', async ({ page, person }) => {
  await person.engine('profile.save', {
    profile: { name: 'Box', host: '127.0.0.1', port: 2101, protocol: 'auto', user: 'rivlab' },
    password: 'rivlab-pass',
  });
  await page.reload();
  const box = page.locator('.server').filter({ hasText: 'Box' });
  await box.click();
  await person.dialog().getByLabel('Password').fill('rivlab-pass');
  await page.keyboard.press('Enter');
  await expect(person.dialog()).toContainText('this answer will be remembered');
  await person.dialog().getByRole('button', { name: 'Connect without encryption' }).click();
  await expect(page.locator('.bank-remote .row').first()).toBeVisible();
  const { profiles } = await person.engine('app.start');
  expect(profiles[0].protocol).toBe('ftp');
});

test('the thank you and the settings', async ({ page, person }) => {
  await expect(page.locator('main').getByRole('button', { name: 'Support me on Ko-fi' })).toBeVisible();
  await page.locator('.top > .round').last().click();
  const card = person.dialog().locator('.support');
  await expect(card).toContainText(/Version \d+\.\d+\.\d+, by Rival99900/);
  await card.getByRole('button', { name: 'Support me on Ko-fi' }).click();
  await card.getByRole('button', { name: 'See it on GitHub' }).click();
  await expect(page.locator('.toast.bad')).toHaveCount(0);
});

test('files are copied and created on this computer too', async ({ page, person }) => {
  const { home } = person.computer;
  await person.with({ port: 2101 });
  await person.row('local', 'hello.txt').click();
  await page.keyboard.press('Control+c');
  await person.row('local', 'folder').dblclick();
  await expect(page.locator('.bank-local .row')).toHaveCount(0);
  await page.locator('.bank-local .list').click();
  await page.keyboard.press('Control+v');
  await expect(person.row('local', 'hello.txt')).toBeVisible();
  expect(readFileSync(`${home}/folder/hello.txt`, 'utf8')).toBe('hello');
  // The mouse knows the way back too.
  await page.locator('.bank-local').getByRole('button', { name: 'Previous folder' }).click();
  await expect(person.row('local', 'second.txt')).toBeVisible();

  await page.locator('.bank-local').getByRole('button', { name: 'More actions' }).click();
  await page.getByRole('menuitem', { name: 'New file' }).click();
  await person.dialog().getByRole('textbox').fill('empty.txt');
  await page.keyboard.press('Enter');
  await expect(person.row('local', 'empty.txt')).toBeVisible();
  expect(readFileSync(`${home}/empty.txt`, 'utf8')).toBe('');
});

test('the rights of a folder reach what it holds', async ({ page, person }) => {
  const disk = workFolder('pureftpd', 'rights');
  await person.with({ port: 2104, dir: '/work/rights' });
  await person.engine('remote.mkdir', { session: 's2104', path: '/work/rights/site' });
  await person.engine('remote.create', { session: 's2104', path: '/work/rights/site/page.html' });
  await page.locator('.bank-remote .list').click();
  await page.keyboard.press('F5');
  await person.row('remote', 'site').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Change rights' }).click();
  await person.dialog().getByLabel('Rights').fill('640');
  await person.dialog().getByLabel('Apply to').selectOption('Only the files inside');
  await person.dialog().getByRole('button', { name: 'Apply' }).click();
  await expect.poll(() => statSync(`${disk}/site/page.html`).mode & 0o777).toBe(0o640);
  expect(statSync(`${disk}/site`).mode & 0o777).not.toBe(0o640);
});

test('a saved server is duplicated, and found among many', async ({ page, person }) => {
  for (const name of ['One', 'Two', 'Three', 'Four', 'Five', 'Raspberry'])
    await person.engine('profile.save', { profile: { name, host: `${name}.example.org` } });
  await page.reload();
  await page.getByRole('searchbox', { name: 'Find a server' }).fill('rasp');
  await expect(page.locator('.server')).toHaveCount(1);
  await page.locator('.servers .round').click();
  await page.getByRole('menuitem', { name: 'Duplicate' }).click();
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Raspberry (2)');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect.poll(async () => (await person.engine('app.start')).profiles.length).toBe(7);
});

test('a second try after a failure saves one server only', async ({ page, person }) => {
  await page.getByRole('button', { name: 'Something else' }).click();
  await page.getByRole('textbox', { name: 'Server', exact: true }).fill('127.0.0.1');
  await page.getByLabel('Port').fill('9');
  for (let tries = 0; tries < 2; tries += 1) {
    await page.getByRole('button', { name: 'Save and connect' }).click();
    await expect(page.locator('.toast.bad').first()).toBeVisible();
    await page.locator('.toast.bad .round').first().click();
  }
  expect((await person.engine('app.start')).profiles).toHaveLength(1);
});
