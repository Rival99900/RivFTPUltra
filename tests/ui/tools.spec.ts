import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { expect, test, workFolder, type Person } from './person';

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

test('the history takes things back, one by one', async ({ page, person }) => {
  const disk = await open(person, 'ui-history', { 'a.txt': 'a', 'b.txt': 'b' });
  await person.row('remote', 'a.txt').click();
  await page.keyboard.press('F2');
  await person.dialog().getByRole('textbox').fill('new.txt');
  await page.keyboard.press('Enter');
  await expect(person.row('remote', 'new.txt')).toBeVisible();
  await person.row('remote', 'b.txt').click();
  await page.keyboard.press('Delete');
  await expect(person.row('remote', 'b.txt')).toHaveCount(0);

  await page.locator('.bank-remote .list').focus();
  await page.keyboard.press('Control+z');
  await expect(person.row('remote', 'b.txt')).toBeVisible();
  // The message with its own Undo has nothing left to offer.
  await expect(page.locator('.toast').getByRole('button', { name: 'Undo' })).toHaveCount(0);
  await page.getByRole('button', { name: 'History', exact: true }).click();
  await expect(page.locator('.deed')).toHaveCount(2);
  await page.locator('.deed').nth(1).getByRole('button', { name: 'Undo' }).click();
  await expect(person.row('remote', 'a.txt')).toBeVisible();
  await expect(page.locator('.deed.undone')).toHaveCount(2);
  expect(readFileSync(`${disk}/a.txt`, 'utf8')).toBe('a');
  await page.locator('.bank-remote .list').focus();
  await page.keyboard.press('Control+z');
  await expect(page.locator('.toast').filter({ hasText: 'Nothing to undo here' })).toBeVisible();

  // It is still there after a restart.
  await expect(async () => {
    expect(await person.engine('memo.load', { name: 'journal' })).toHaveLength(2);
  }).toPass();
});

test('a note stays on its file, even with another name', async ({ page, person }) => {
  await open(person, 'ui-note', { 'a.txt': 'a' });
  await person.row('remote', 'a.txt').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Add a note' }).click();
  await person.dialog().getByRole('textbox').fill('Do not touch');
  await page.keyboard.press('Enter');
  await expect(page.locator('.row .note')).toHaveText('Do not touch');
  await person.row('remote', 'a.txt').click();
  await page.keyboard.press('F2');
  await person.dialog().getByRole('textbox').fill('b.txt');
  await page.keyboard.press('Enter');
  await expect(person.row('remote', 'b.txt').locator('.note')).toHaveText('Do not touch');
  await page.keyboard.press('Alt+Enter');
  await person.dialog('b.txt').getByRole('textbox', { name: 'Note' }).fill('');
  await page.keyboard.press('Escape');
  await expect(page.locator('.row .note')).toHaveCount(0);
});

test('tells what changed in a folder since it was remembered', async ({ page, person }) => {
  const disk = await open(person, 'ui-changes', { 'a.txt': 'a', 'b.txt': 'b' });
  await tool(person, 'What changed?');
  await page.getByRole('button', { name: 'Remember this folder' }).click();
  const compare = page.getByRole('button', { name: 'See what changed' });
  await compare.click();
  await expect(page.getByText(/Nothing changed since/)).toBeVisible();
  writeFileSync(`${disk}/a.txt`, 'longer');
  writeFileSync(`${disk}/c.txt`, 'c');
  await compare.click();
  await expect(page.locator('.change')).toHaveText(['Added (1)', 'Changed (1)']);
  await expect(page.locator('.result').filter({ hasText: 'a.txt' })).toContainText('1 B → 6 B');
  await page.locator('.result').filter({ hasText: 'c.txt' }).click();
  await expect(person.row('remote', 'c.txt')).toHaveAttribute('aria-selected', 'true');
});

test('the check-up finds what should not be in the open', async ({ page, person }) => {
  await open(person, 'ui-health', { '.env': 'KEY=1', 'info.php': '', 'index.html': '' });
  await tool(person, 'Check-up');
  await page.getByRole('button', { name: /^Check / }).click();
  const list = page.locator('.checks');
  await expect(list).toContainText('1 file that holds secrets');
  await expect(list).toContainText('1 test or setup page left behind');
  await expect(list).toContainText('The connection is not encrypted');
  await list.getByText('Show').first().click();
  await expect(list.locator('.result').first()).toContainText('.env');
});

test('duplicates go, and one copy always stays', async ({ page, person }) => {
  const disk = await open(person, 'ui-twins', { 'a.txt': 'same', 'in/a.txt': 'same', 'b.txt': 'other' });
  await tool(person, 'Duplicates');
  await page.getByRole('button', { name: /^Look in / }).click();
  await page.getByRole('button', { name: 'Tick every copy but the oldest' }).click();
  const boxes = person.dialog().getByRole('checkbox');
  await expect(boxes).toHaveCount(2);
  await expect(boxes.first()).toBeDisabled();
  await page.getByRole('button', { name: 'Delete 1 copy' }).click();
  await expect(page.locator('.toast').getByRole('button', { name: 'Undo' })).toBeVisible();
  expect([`${disk}/a.txt`, `${disk}/in/a.txt`].filter(existsSync)).toHaveLength(1);
});

test('a phone takes a file and sends another', async ({ page, person, context }) => {
  const disk = await open(person, 'ui-phone', { 'photo.txt': 'for the phone' });
  await person.row('remote', 'photo.txt').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Send to a phone' }).click();
  await expect(person.dialog().getByRole('img', { name: 'QR code of the address' })).toBeVisible();
  const address = await person.dialog().locator('code').textContent();
  const phone = await context.newPage();
  await phone.goto(address!);
  const coming = phone.waitForEvent('download');
  await phone.getByText('photo.txt').click();
  const file = await coming;
  expect(readFileSync(await file.path(), 'utf8')).toBe('for the phone');
  await expect(page.locator('.phone-news')).toContainText('photo.txt is on the phone');
  await page.keyboard.press('Escape');
  // The page dies with the window.
  await expect(async () => expect(await phone.goto(address!).catch(() => null)).toBeNull()).toPass();

  await tool(person, 'Receive from a phone');
  await phone.goto((await person.dialog().locator('code').textContent())!);
  await phone.locator('input[type=file]').setInputFiles({
    name: 'été.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('from the phone'),
  });
  await expect(phone.locator('li')).toContainText('Sent');
  await expect(page.locator('.phone-news')).toContainText('été.txt has arrived');
  expect(readFileSync(`${disk}/été.txt`, 'utf8')).toBe('from the phone');
});

test('a folder comes as one ZIP, and a ZIP opens on the server', async ({ page, person, computer }) => {
  const disk = await open(person, 'ui-zip', { 'site/a.txt': 'a', 'site/in/b.txt': 'b' });
  await person.row('remote', 'site').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Get as one ZIP' }).click();
  await expect(person.row('local', 'site.zip')).toBeVisible();
  await person.row('local', 'site.zip').click();
  await page.locator('.river').getByRole('button', { name: 'Send' }).click();
  await person.row('remote', 'site.zip').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Open the ZIP here' }).click();
  await expect(person.row('remote', 'site (2)')).toBeVisible();
  expect(readFileSync(`${disk}/site (2)/site/in/b.txt`, 'utf8')).toBe('b');
  expect(readdirSync(computer.home)).toContain('site.zip');
});

test('a journal shows what is written in it', async ({ page, person }) => {
  const disk = await open(person, 'ui-follow', { 'access.log': 'first line\n' });
  await person.row('remote', 'access.log').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Follow live' }).click();
  const box = page.locator('.follow');
  await expect(box).toContainText('first line');
  appendFileSync(`${disk}/access.log`, 'second error\n');
  await expect(box).toContainText('second error');
  await person.dialog().getByRole('searchbox').fill('ERROR');
  await expect(box).not.toContainText('first line');
});

test('one click on the home page saves a dated copy', async ({ page, person, computer }) => {
  await person.engine('profile.save', {
    profile: {
      name: 'My site',
      host: '127.0.0.1',
      port: 2101,
      protocol: 'ftp',
      user: 'rivlab',
      remoteDir: '/work/ui-task',
    },
  });
  const disk = workFolder('vsftpd', 'ui-task');
  writeFileSync(`${disk}/page.html`, 'hello');
  await page.reload();
  const connect = async (button: string) => {
    await page.getByRole('button', { name: button }).first().click();
    await person.dialog().getByLabel('Password').fill('rivlab-pass');
    await page.keyboard.press('Enter');
    await expect(person.row('remote', 'page.html')).toBeVisible();
  };
  await connect('My site');
  await tool(person, 'One-click task');
  await person.dialog().getByLabel('Name').fill('Nightly');
  await page.getByRole('button', { name: 'Create the task' }).click();
  await page.getByRole('button', { name: /Close the connection/ }).click();

  // Not connected any more: the password is asked, then the task goes on by itself.
  await expect(page.locator('.tasks')).toContainText('never started');
  await connect('Start');
  await expect(page.locator('.job.done')).toHaveCount(1);
  const copy = readdirSync(computer.home).find((name) => /^ui-task \d{4}-\d\d-\d\d /.test(name));
  expect(readFileSync(`${computer.home}/${copy}/page.html`, 'utf8')).toBe('hello');
});

test('what was copied elsewhere becomes a file', async ({ page, person }) => {
  const disk = await open(person, 'ui-paste', { 'a.txt': 'a' });
  const paste = (text: string, picture = false) =>
    page.locator('.bank-remote .list').evaluate(
      (list, [words, image]) => {
        const data = new DataTransfer();
        if (image) data.items.add(new File([words as string], 'image.png', { type: 'image/png' }));
        else data.setData('text/plain', words as string);
        list.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true }));
      },
      [text, picture] as const,
    );
  await paste('not a real picture', true);
  await expect(person.dialog('Save the copied picture').getByRole('textbox')).toHaveValue(
    /^Screenshot .+\.png$/,
  );
  await person.dialog().getByRole('textbox').fill('shot.png');
  await page.keyboard.press('Enter');
  await expect(person.row('remote', 'shot.png')).toBeVisible();
  // A name already taken is never crushed.
  await paste('words');
  await person.dialog('Save the copied text').getByRole('textbox').fill('a.txt');
  await page.keyboard.press('Enter');
  await expect(page.locator('.toast.bad')).toContainText('already taken');
  expect(readFileSync(`${disk}/a.txt`, 'utf8')).toBe('a');
});

test('says when something moves in a folder', async ({ page, person }) => {
  // Fifteen seconds are nothing for a person, and a lot for a test.
  await page.clock.install();
  const disk = await open(person, 'ui-alarm', { 'a.txt': 'a' });
  await tool(person, 'Warn me');
  await expect(page.locator('.toast')).toContainText('You will be warned');
  writeFileSync(`${disk}/new.txt`, 'x');
  await page.clock.fastForward(16_000);
  await expect(page.locator('.toast').filter({ hasText: 'New: new.txt.' })).toBeVisible();
  await expect(person.row('remote', 'new.txt')).toBeVisible();
  await page.locator('.toolbar').getByRole('button', { name: 'Stop warning me' }).click();
  await expect(page.locator('.toast').filter({ hasText: 'No more warnings' })).toBeVisible();
});
