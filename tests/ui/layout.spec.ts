import { mkdirSync, writeFileSync } from 'node:fs';
import { expect, test, tooWide, workFolder } from './person';

/** Every dialog that can be opened from a page. */
const dialogs = ['Search', 'Hidden files', 'Compare', 'usage', 'server'];

for (const [size, width, height] of [
  ['the smallest window', 900, 560],
  ['a phone', 360, 700],
] as const)
  for (const lang of ['en', 'fr'])
    test(`nothing overflows in ${size} (${lang})`, async ({ page, person }) => {
      await page.setViewportSize({ width, height });
      const settings = { lang, theme: 'dark', updates: false, seen: '99.0.0' };
      const profile = {
        name: 'A server with a rather long name, on purpose',
        template: 'website',
        host: 'ftp.a-long-address.example.org',
        user: 'someone@example.org',
        savePassword: false,
      };
      await person.engine('settings.save', { settings });
      const { profile: known } = await person.engine('profile.save', { profile });
      const names = 'a-file-with-quite-a-long-name-'.repeat(4);
      const ends = { profile: known.id, way: 'download', local: `/home/${names}`, remote: `/${names}` };
      const left = { ...ends, size: 3e9, mtime: null, choice: 'resume' };
      const task = { ...ends, id: 't', name: names, mode: 'dated', lastRun: Date.now() / 1000, every: 168 };
      await person.engine('memo.save', { name: 'left', value: [left, left, left, left] });
      await person.engine('memo.save', { name: 'tasks', value: [task] });
      await page.reload();
      await expect(page.locator('html')).toHaveAttribute('lang', lang);
      expect(await tooWide(page)).toEqual([]);

      for (let index = 0; index < 5; index += 1) {
        await page.locator('.template').nth(index).click();
        await page.locator('.connect summary').click();
        expect(await tooWide(page)).toEqual([]);
        await page.locator('.connect header .round').click();
      }

      await person.with({ port: 2101, name: profile.name }, { port: 2104, name: 'Other' });
      expect(await tooWide(page)).toEqual([]);

      // Deep folders and long names, on both sides, stay there for all the dialogs.
      const long = 'a-folder-with-quite-a-long-name';
      const deep = `${long}/another-${long}/last-${long}`;
      const file = `hello-${'long-name-'.repeat(9)}.txt`;
      const disk = workFolder('pureftpd', `wide-${width}-${lang}`);
      for (const root of [person.computer.home, disk]) {
        mkdirSync(`${root}/${deep}`, { recursive: true });
        writeFileSync(`${root}/${deep}/${file}`, root === disk ? 'word '.repeat(90) : 'hello');
      }
      for (const [bank, root] of [
        ['remote', `/work/wide-${width}-${lang}`],
        ['local', person.computer.home],
      ]) {
        if (width < 700)
          await page
            .getByRole('tab')
            .nth(bank === 'local' ? 0 : 1)
            .click();
        await page.locator(`.bank-${bank} .list`).click();
        await page.keyboard.press('Control+l');
        await person.dialog().getByRole('textbox').fill(`${root}/${deep}`);
        await page.keyboard.press('Enter');
        await expect(page.locator(`.bank-${bank} .row`)).toHaveCount(1);
        expect(await tooWide(page), `deep ${bank}`).toEqual([]);
        // The folder in front of us shows, not the start of its path.
        await expect(page.locator(`.bank-${bank} .crumbs button`).last()).toBeInViewport({ ratio: 0.9 });
      }
      for (const [index, name] of dialogs.entries()) {
        const button = page.locator('.toolbar button:not([aria-pressed])').nth(index);
        await button.click();
        await expect(person.dialog(), name).toBeVisible();
        expect(await tooWide(page), name).toEqual([]);
        await page.keyboard.press('Escape');
        await expect(person.dialog()).toHaveCount(0);
      }
      // The windows of the toolbox, and what they find.
      const toolbox = page.locator('.tools-button');
      await toolbox.click();
      const cards = page.locator('.tools').first().locator('button');
      expect(await tooWide(page), 'toolbox').toEqual([]);
      const count = await cards.count();
      await page.keyboard.press('Escape');
      // All but the alarm and the history, which open no window.
      for (const index of [0, 1, 2, 3, 4, 6, 9]) {
        expect(index).toBeLessThan(count);
        await toolbox.click();
        await cards.nth(index).click();
        await expect(page.locator('.tools')).toHaveCount(0);
        const start = person.dialog().locator('form > .line .main, .gauges ~ footer .main');
        if (await start.count()) {
          await start.click();
          await expect(start).toBeEnabled();
        }
        const compare = person.dialog().locator('.cards .soft');
        if (await compare.count()) await compare.first().click();
        await expect(person.dialog().getByRole('progressbar')).toHaveCount(0);
        expect(await tooWide(page), `tool ${index}`).toEqual([]);
        await page.keyboard.press('Escape');
        await expect(person.dialog()).toHaveCount(0);
      }
      // Two texts, and what a comparison proposes.
      const item = page.locator('.bank-local .row').first();
      await item.click();
      await toolbox.click();
      await page
        .locator('.tools')
        .last()
        .getByText(/See the differences|Voir les différences/)
        .click();
      await expect(person.dialog().locator('.lines .new')).toBeVisible();
      expect(await tooWide(page), 'texts').toEqual([]);
      await page.keyboard.press('Escape');
      await page.locator('.toolbar button:not([aria-pressed])').nth(2).click();
      await person.dialog().locator('.main').click();
      await person.dialog().locator('.mirror button').first().click();
      expect(await tooWide(page), 'mirror').toEqual([]);
      await page.keyboard.press('Escape');
      await expect(person.dialog()).toHaveCount(0);
      // The menus and the questions about files.
      if (width > 700) {
        await item.click({ button: 'right' });
        expect(await tooWide(page), 'menu').toEqual([]);
        await page.keyboard.press('Escape');
        for (const key of ['F2', 'Delete', 'Control+k']) {
          await item.click();
          await page.keyboard.press(key);
          await expect(person.dialog(), key).toBeVisible();
          expect(await tooWide(page), key).toEqual([]);
          await page.keyboard.press('Escape');
          await expect(person.dialog()).toHaveCount(0);
        }
      }
      await page.locator('.top > .round').last().click();
      await expect(person.dialog()).toBeVisible();
      expect(await tooWide(page)).toEqual([]);
      await person
        .dialog()
        .getByRole('button', { name: /shortcuts|Raccourcis/ })
        .click();
      expect(await tooWide(page)).toEqual([]);
      await page.keyboard.press('Escape');
      await person
        .dialog()
        .getByRole('button', { name: /What’s new|Nouveautés/ })
        .click();
      expect(await tooWide(page), 'news').toEqual([]);
      await page.keyboard.press('Escape');
      await page.keyboard.press('Escape');

      // What the system answers is in the language of the app too.
      const saved = await person.engine('profile.save', {
        profile: { ...profile, name: 'Closed', host: '127.0.0.1', port: 9, protocol: 'ftp' },
      });
      await page.reload();
      await page.getByRole('button', { name: /another page|autre page/ }).click();
      expect(await tooWide(page), 'pages').toEqual([]);
      await page.getByRole('menuitem', { name: 'Closed' }).click();
      const toast = page.locator('.toast.bad');
      await toast.locator('summary').click();
      await expect(toast).toContainText(
        lang === 'fr' ? 'L’appareil a refusé la connexion' : 'The device refused the connection',
      );
      expect(await tooWide(page), 'toast').toEqual([]);
      await person.engine('profile.delete', { id: saved.profile.id });
    });

test('a phone shows one side at a time, and works with a finger', async ({ browser, person }) => {
  await person.engine('session.open', {
    session: 'phone',
    profile: { name: 'Site', host: '127.0.0.1', port: 2101, protocol: 'ftp', user: 'rivlab' },
    password: 'rivlab-pass',
  });
  const context = await browser.newContext({
    viewport: { width: 390, height: 780 },
    hasTouch: true,
    isMobile: true,
  });
  const page = await context.newPage();
  await page.goto(person.computer.url);
  const row = (name: string) =>
    page.locator('.row:visible').filter({ has: page.getByText(name, { exact: true }) });
  await expect(page.locator('.bank-local')).toBeHidden();
  await row('logs').tap();
  await row('access.log').tap();
  await expect(row('access.log')).toHaveAttribute('aria-selected', 'true');
  // In the gallery, each name is under its picture.
  await page.locator('.bank-remote .view').tap();
  const picture = (await row('access.log').locator('.thumb').boundingBox())!;
  const name = (await row('access.log').locator('.col-name').boundingBox())!;
  expect(name.y).toBeGreaterThanOrEqual(picture.y + picture.height);
  await page.locator('.river').getByRole('button', { name: 'Get' }).tap();
  await expect(page.locator('.job.done')).toHaveCount(1);
  await page.getByRole('tab', { name: 'This computer' }).tap();
  await expect(page.locator('.bank-remote')).toBeHidden();
  await expect(row('access.log')).toBeVisible();
  await context.close();
});
