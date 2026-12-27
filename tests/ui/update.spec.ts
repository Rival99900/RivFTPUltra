import type { Page } from '@playwright/test';
import { expect, settings, test, tooWide } from './person';

const asset = (name: string) => ({
  name: `RivFTPUltra-9.1.0-${name}`,
  browser_download_url: `https://github.com/Rival99900/RivFTPUltra/releases/download/v9.1.0/${name}`,
  digest: `sha256:${'a'.repeat(64)}`,
});
const releases = [
  {
    tag_name: 'v9.1.0',
    body: '**Speed**\n\n- Twice as *fast*, see `param.sfo`.\n\n## Download\n\n| For | File |\n|---|---|',
    html_url: 'https://github.com/Rival99900/RivFTPUltra/releases/tag/v9.1.0',
    published_at: '2027-01-10T10:00:00Z',
    assets: ['Android.apk', 'iPhone-iPad.ipa', 'Ubuntu-Debian-Chromebook-x64.deb'].map(asset),
  },
  { tag_name: 'v9.0.0', body: '- Something skipped', html_url: 'https://github.com/', assets: [] },
];

/** GitHub with a newer version, and an app that believes it runs on another system. */
async function world(page: Page, platform: string) {
  await page.route('https://api.github.com/**', (route) =>
    route.fulfill({ json: releases, headers: { 'Access-Control-Allow-Origin': '*' } }),
  );
  await page.route('https://raw.githubusercontent.com/**', (route) =>
    route.fulfill({
      body: '# Nouveautés\n\n## 9.1.0\n\n- Deux fois plus rapide\n',
      headers: { 'Access-Control-Allow-Origin': '*' },
    }),
  );
  const asked: string[] = [];
  await page.route('**/call', async (route) => {
    const { name, args } = route.request().postDataJSON();
    if (name === 'link.open') asked.push(args.url);
    if (name !== 'app.start') return route.continue();
    const answer = await route.fetch();
    return route.fulfill({ response: answer, json: { ...(await answer.json()), platform } });
  });
  return asked;
}

test('a computer updates itself, after showing what is new', async ({ page, person }) => {
  await person.engine('settings.save', { settings: { ...settings, updates: true } });
  await world(page, 'windows');
  // The window of Tauri, with the engine of the tests behind it.
  await page.addInitScript(() => {
    const listeners: number[] = [];
    const box = window as unknown as Record<string, unknown>;
    box.isTauri = true;
    box.tell = (payload: unknown) =>
      listeners.forEach((id) => (box[`_${id}`] as (event: unknown) => void)({ event: 'engine', payload }));
    let next = 1;
    box.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
      transformCallback: (run: unknown) => {
        box[`_${next}`] = run;
        return next++;
      },
      invoke: async (
        command: string,
        args: { name: string; args: unknown; event?: string; handler?: number },
      ) => {
        if (command === 'plugin:event|listen' && args.event === 'engine') listeners.push(args.handler!);
        if (command !== 'call') return next;
        if (args.name === 'update.possible') return true;
        if (args.name === 'update.check') return { version: '9.1.0', notes: 'plain' };
        if (args.name === 'update.install') return new Promise(() => (box.installing = true));
        const answer = await fetch('/call', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(args),
        });
        return answer.json();
      },
    };
  });
  await page.reload();
  await page.getByRole('button', { name: 'Update to 9.1.0' }).click();
  const box = person.dialog('A new version is ready');
  // The versions that were skipped are told too, as they look on GitHub and without the table.
  await expect(box.locator('article')).toHaveCount(2);
  await expect(box.locator('article').first().locator('em')).toHaveText('fast');
  await expect(box.locator('code')).toHaveText('param.sfo');
  await expect(box.locator('table')).toHaveCount(0);
  await box.getByRole('button', { name: 'Update now' }).click();
  await page.waitForFunction(() => 'installing' in window);
  await page.evaluate(() =>
    (window as unknown as { tell: (news: unknown) => void }).tell({ name: 'update', data: 42 }),
  );
  await expect(box.getByRole('status')).toHaveText('42 %');
  await page.keyboard.press('Escape');
  await expect(page.locator('.update-button')).toHaveText('42 %');
});

test('Android downloads and checks the APK by itself', async ({ page, person }) => {
  await person.engine('settings.save', { settings: { ...settings, updates: true } });
  await world(page, 'android');
  await page.addInitScript(() => {
    const box = window as unknown as Record<string, unknown>;
    box.RivPhone = {
      filesAllowed: () => true,
      keepAwake: () => {},
      update: (...args: string[]) => (box.given = args),
    };
  });
  await page.reload();
  await page.getByRole('button', { name: 'Update to 9.1.0' }).click();
  await page.getByRole('button', { name: 'Update now' }).click();
  expect(await page.evaluate(() => (window as unknown as { given: string[] }).given)).toEqual([
    releases[0].assets[0].browser_download_url,
    'a'.repeat(64),
  ]);
  await page.evaluate(() => window.rivUpdate?.('67'));
  await expect(person.dialog().getByRole('status')).toHaveText('67 %');
  await page.evaluate(() => window.rivUpdate?.('failed: no space'));
  await expect(page.locator('.toast.bad')).toContainText('The update did not work');
  await expect(page.getByRole('button', { name: 'Update now' })).toBeEnabled();
});

test('an iPhone goes through its store, in French on a small screen', async ({ page, person }) => {
  await page.setViewportSize({ width: 360, height: 700 });
  await person.engine('settings.save', { settings: { ...settings, lang: 'fr', updates: true } });
  const asked = await world(page, 'ios');
  await page.reload();
  await page.locator('.update-button').click();
  await expect(person.dialog().locator('.news')).toContainText('Deux fois plus rapide');
  expect(await tooWide(page)).toEqual([]);
  await page.getByRole('button', { name: 'SideStore' }).click();
  await expect
    .poll(() => asked)
    .toEqual([`sidestore://install?url=${encodeURIComponent(releases[0].assets[1].browser_download_url)}`]);
});

test('the news of a version show once after an update', async ({ page, person }) => {
  await person.engine('settings.save', { settings: { ...settings, seen: '1.0.0' } });
  await page.reload();
  const box = person.dialog('RivFTPUltra is up to date');
  await expect(box.locator('article').first()).toContainText('Version 1.');
  await expect(box.locator('article').filter({ hasText: 'Version 1.0.0' })).toHaveCount(0);
  await box.getByRole('button', { name: 'Close' }).last().click();
  await expect(async () => {
    expect((await person.engine('app.start')).settings.seen).not.toBe('1.0.0');
  }).toPass();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Where do you want to go?' })).toBeVisible();
  await expect(person.dialog()).toHaveCount(0);
});
