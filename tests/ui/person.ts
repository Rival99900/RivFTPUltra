import { spawn } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { test as base, expect, type Locator, type Page } from '@playwright/test';

export const LAB = '/tmp/rivftp-lab';
type Side = 'local' | 'remote';

/** `seen`: the news of a version only show once, and not in front of every test. */
export const settings = { lang: 'en', theme: 'light', updates: false, seen: '99.0.0' };

/** An engine for each worker, with its own settings and its own home. */
interface Computer {
  url: string;
  home: string;
}

/** Someone in front of the app. */
export class Person {
  constructor(
    readonly page: Page,
    readonly computer: Computer,
  ) {}

  async engine(name: string, args = {}) {
    const answer = await this.page.request.post(`${this.computer.url}/call`, { data: { name, args } });
    return answer.json();
  }

  row(bank: Side, name: string): Locator {
    return this.page
      .locator(`.bank-${bank} .row`)
      .filter({ has: this.page.getByText(name, { exact: true }) });
  }

  dialog(name?: string): Locator {
    return this.page.getByRole('dialog', { name });
  }

  /** Servers already connected, as if the window had just been opened again. */
  async with(...servers: { port: number; name?: string; protocol?: string; dir?: string }[]) {
    for (const { port, name = `Server ${port}`, protocol = 'ftp', dir = '' } of servers) {
      const profile = { name, host: '127.0.0.1', port, protocol, user: 'rivlab', remoteDir: dir };
      const args = { session: `s${port}`, profile, password: 'rivlab-pass', allowPlain: true };
      const answer = await this.engine('session.open', args);
      if (['cert_unknown', 'host_unknown'].includes(answer.code)) {
        await this.engine('trust.add', answer.detail);
        await this.engine('session.open', args);
      }
    }
    await this.page.goto(this.computer.url);
    const list = this.page.locator('.bank-remote .list');
    await expect(list).toHaveAttribute('aria-busy', 'false');
  }

  async fillForm(port: number, choice = 'Something else', protocol = 'ftp') {
    const { page } = this;
    await page.getByRole('button', { name: choice }).click();
    await page.getByRole('textbox', { name: 'Server', exact: true }).fill('127.0.0.1');
    await page.getByLabel('Port').fill(String(port));
    await page.getByLabel('User name').fill('rivlab');
    await page.getByLabel('Password', { exact: true }).fill('rivlab-pass');
    if (choice === 'Something else') await page.getByLabel('Connection type').selectOption(protocol);
    await page.getByRole('button', { name: 'Connect without saving' }).click();
  }

  /** Opens a folder by its path, like Ctrl L does. */
  async goTo(path: string, bank = 'remote'): Promise<void> {
    await this.page.locator(`.bank-${bank} .list`).click({ position: { x: 40, y: 60 } });
    await this.page.keyboard.press('Control+l');
    await this.dialog().getByRole('textbox').fill(path);
    await this.page.keyboard.press('Enter');
  }
}

/** A folder that only one test uses, on one of the servers. Returns its place on the disk. */
export function workFolder(server: string, name: string): string {
  const disk = `${LAB}/${server}/work/${name}`;
  rmSync(disk, { recursive: true, force: true });
  mkdirSync(disk);
  chmodSync(disk, 0o777);
  return disk;
}

/** The parts whose content is wider than the room they have, with no way to scroll to it. */
export const tooWide = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll('body *')]
      .filter((box) => {
        const { overflowX, textOverflow, display } = getComputedStyle(box);
        if (display === 'none' || display === 'inline' || box.closest('svg, input, .cm-editor, .stream'))
          return false;
        if (['auto', 'scroll'].includes(overflowX) || textOverflow === 'ellipsis') return false;
        return box.clientWidth > 0 && box.scrollWidth > box.clientWidth + 1;
      })
      .map((box) => `${box.tagName}.${box.className} ${box.scrollWidth} > ${box.clientWidth}`),
  );

export const test = base.extend<{ person: Person }, { computer: Computer }>({
  computer: [
    async ({}, use, { parallelIndex }) => {
      // The account of the servers must be able to change what the tests write.
      process.umask(0);
      const port = 4200 + parallelIndex;
      const root = `/tmp/rivftp-ui/${parallelIndex}`;
      const home = `${root}/home`;
      rmSync(root, { recursive: true, force: true });
      mkdirSync(home, { recursive: true });
      const cwd = fileURLToPath(new URL('../..', import.meta.url));
      const engine = spawn(`${cwd}/target/debug/rivftp-bridge`, {
        cwd,
        stdio: 'ignore',
        env: {
          ...process.env,
          HOME: home,
          RIVFTP_DATA: `${root}/data`,
          RIVFTP_BRIDGE_PORT: String(port),
          RIVFTP_NO_OPEN: '1',
          // The page for phones: a test machine has no home network.
          RIVFTP_SHARE_IP: '127.0.0.1',
        },
      });
      const url = `http://127.0.0.1:${port}`;
      await expect(async () => expect((await fetch(url)).ok).toBe(true)).toPass({ intervals: [50] });
      await use({ url, home });
      engine.kill();
    },
    { scope: 'worker' },
  ],

  person: async ({ page, computer }, use) => {
    if (!existsSync(LAB)) throw new Error('Start the servers first: npm run lab');
    const person = new Person(page, computer);
    rmSync(computer.home, { recursive: true, force: true });
    mkdirSync(`${computer.home}/folder`, { recursive: true });
    writeFileSync(`${computer.home}/hello.txt`, 'hello');
    writeFileSync(`${computer.home}/second.txt`, 'second');
    const { sessions, profiles } = await person.engine('app.start');
    for (const { id } of sessions) await person.engine('session.close', { session: id });
    for (const { id } of profiles) await person.engine('profile.delete', { id });
    await person.engine('transfer.clear');
    await person.engine('settings.save', { settings });
    for (const name of ['journal', 'notes', 'tasks', 'queue', 'left'])
      await person.engine('memo.save', { name, value: null });
    const problems: string[] = [];
    page.on('pageerror', (error) => problems.push(error.message));
    await page.goto(computer.url);
    await use(person);
    expect(problems).toEqual([]);
  },
});

export { expect };
