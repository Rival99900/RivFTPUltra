import { readdirSync } from 'node:fs';
import { expect, settings, test, tooWide } from './person';

/** An invented PS4, see `make_tree` in tests/servers/console.py. */
const console = {
  name: 'My PS4',
  host: '127.0.0.1',
  port: 2107,
  protocol: 'ftp',
  template: 'console',
  parallel: 1,
  savePassword: false,
};

test.beforeEach(async ({ page, person }) => {
  await person.engine('profile.save', { profile: console });
  await page.reload();
  await page.locator('.server').filter({ hasText: 'My PS4' }).click();
  await expect(page.locator('.bank-remote .row').first()).toBeVisible();
});

test('a favorite is kept on a server that was just used', async ({ page, person }) => {
  const remote = page.locator('.bank-remote');
  await remote.locator('.row').getByText('data', { exact: true }).dblclick();
  await expect(remote.locator('.row').filter({ hasText: 'GoldHEN' })).toBeVisible();
  await remote.getByRole('button', { name: 'Favorites' }).click();
  await page.getByRole('menuitem', { name: 'Add this folder to the favorites' }).click();
  await expect(remote.locator('.starred')).toBeVisible();
  await expect.poll(async () => (await person.engine('app.start')).profiles[0].bookmarks).toEqual(['/data']);
  await expect(page.locator('.toast.bad')).toHaveCount(0);
});

test('closed items, games by their name, and the way back', async ({ page, person }) => {
  const remote = page.locator('.bank-remote');
  await person.goTo('/user/app');
  const game = remote.locator('.row').filter({ hasText: 'CUSA90001' });
  await expect(game).toContainText('The Lighthouse Keeper');
  // Found by its name, not by its number.
  await remote.getByRole('searchbox').fill('paper');
  await expect(remote.locator('.row')).toHaveCount(1);
  await expect(remote.locator('.row')).toContainText('CUSA90002');
  await remote.getByRole('searchbox').fill('');
  await remote.getByRole('button', { name: 'Show as a gallery' }).click();
  await expect(remote.locator('.tile img')).toHaveCount(3);
  await remote.getByRole('button', { name: 'Show as a list' }).click();

  await remote.getByRole('button', { name: 'Parent folder' }).click();
  await expect(remote.locator('.row').filter({ hasText: 'license' })).toContainText('name only');
  await remote.getByRole('button', { name: 'Previous folder' }).click();
  await expect(game).toBeVisible();
  await remote.locator('.list').click();
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(remote.locator('.row').filter({ hasText: 'system_data' })).toBeVisible();
  await page.keyboard.press('Alt+ArrowRight');
  await expect(game).toBeVisible();
});

test('the folders of the console, and its hidden files', async ({ page, person }) => {
  await page.locator('.toolbar').getByRole('button', { name: 'Folders of the console' }).click();
  await expect(person.dialog()).toContainText('Account Marin');
  await person.dialog().getByRole('button', { name: 'Saves /user/home' }).click();
  await expect(page.locator('.bank-remote .crumbs')).toContainText('savedata');
  await expect(page.locator('.bank-remote .tile').first()).toBeVisible();

  await person.goTo('/');
  await page.locator('.toolbar').getByRole('button', { name: 'Find every hidden file' }).click();
  // Nothing to type: it starts by itself.
  for (const name of ['.locked', 'license', 'sandbox', 'vsh'])
    await expect(person.dialog().locator('.result').filter({ hasText: name })).toBeVisible();
  await expect(person.dialog().locator('.result').filter({ hasText: 'config.ini' })).toHaveCount(0);
});

test('the system of the console is not deleted by accident', async ({ page, person }) => {
  const remote = page.locator('.bank-remote');
  await remote.locator('.row').getByText('system', { exact: true }).click();
  await page.keyboard.press('Delete');
  await expect(person.dialog()).toContainText('belongs to the system of the console');
  await page.keyboard.press('Escape');
  await expect(remote.locator('.row').getByText('system', { exact: true })).toBeVisible();
});

test('the properties of a game, and what its param.sfo says', async ({ page, person }) => {
  const remote = page.locator('.bank-remote');
  await person.goTo('/user/app');
  await remote.locator('.row').filter({ hasText: 'CUSA90001' }).click();
  await page.keyboard.press('Alt+Enter');
  await expect(person.dialog()).toContainText('The Lighthouse Keeper');
  await expect(person.dialog()).toContainText('20,000 bytes');
  await page.keyboard.press('Escape');

  await person.goTo('/system_data/priv/appmeta/CUSA90002');
  await remote.locator('.row').first().click();
  await page.keyboard.press(' ');
  await expect(person.dialog().locator('.fields-table')).toContainText('Paper Boats');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Alt+Enter');
  await person.dialog().getByRole('button', { name: 'Compute' }).click();
  await expect(person.dialog().locator('code').last()).toHaveText(/^[0-9a-f]{64}$/);
});

for (const [lang, width, height] of [
  ['en', 900, 560],
  ['fr', 900, 560],
  ['en', 360, 700],
  ['fr', 360, 700],
] as const)
  test(`the screens of the console fit in ${width} pixels (${lang})`, async ({ page, person }) => {
    await page.setViewportSize({ width, height });
    await person.engine('settings.save', { settings: { ...settings, lang, theme: 'dark' } });
    await page.reload();
    await person.goTo('/user/app');
    await expect(page.locator('.bank-remote .title').first()).toBeVisible();
    expect(await tooWide(page), 'games').toEqual([]);
    await page.locator('.bank-remote .row').first().click();
    for (const key of ['Alt+Enter', 'Delete']) {
      if (key === 'Delete') {
        await person.goTo('/user');
        await page.locator('.bank-remote .row').getByText('app', { exact: true }).click();
      }
      await page.keyboard.press(key);
      await expect(person.dialog(), key).toBeVisible();
      expect(await tooWide(page), key).toEqual([]);
      await page.keyboard.press('Escape');
      await expect(person.dialog()).toHaveCount(0);
    }
    await page.locator('.bank-remote .row').getByText('app', { exact: true }).click();
    await page
      .locator('.bank-remote')
      .getByRole('button', { name: /More actions|Autres actions/ })
      .click();
    expect(await tooWide(page), 'menu').toEqual([]);
    await page.getByRole('menuitem', { name: /Change rights|Changer les droits/ }).click();
    // The system of the console comes with a warning first.
    await person.dialog().locator('.danger').click();
    await expect(person.dialog().locator('.rights')).toBeVisible();
    expect(await tooWide(page), 'rights').toEqual([]);
    await page.keyboard.press('Escape');
    await page.locator('.toolbar button').first().click();
    await expect(person.dialog().locator('.spot').first()).toBeVisible();
    expect(await tooWide(page), 'folders of the console').toEqual([]);
    await person
      .dialog()
      .getByRole('button', { name: /Save my console|Sauvegarder ma console/ })
      .click();
    await expect(person.dialog().locator('.picks .check').first()).toBeVisible();
    expect(await tooWide(page), 'copy of the console').toEqual([]);
    await page.keyboard.press('Escape');
    await person.goTo('/');
    await page.locator('.toolbar .amber').click();
    await expect(person.dialog().locator('.result')).not.toHaveCount(0);
    expect(await tooWide(page), 'hidden files').toEqual([]);
  });

test('the saves of a console are copied in a dated folder', async ({ page, person }) => {
  await page.locator('.tools-button').click();
  await person.dialog('Toolbox').getByText('Save my console', { exact: true }).click();
  const dialog = person.dialog('Save my console');
  await expect(dialog.getByRole('checkbox', { name: /Saves/ }).first()).toBeChecked();
  await expect(dialog.locator('.picks')).not.toContainText('…');
  await dialog.getByRole('button', { name: /^Copy here/ }).click();
  await expect
    .poll(() => readdirSync(person.computer.home).some((name) => name.startsWith('My PS4 2')))
    .toBe(true);
  await expect(page.locator('.job.failed')).toHaveCount(0);
});
