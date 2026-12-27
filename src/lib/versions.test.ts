import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import { newerThan, newsFromChangelog, newsSince, updateFrom, type Release } from './versions';

const release = (version: string, more: Partial<Release> = {}): Release => ({
  tag_name: `v${version}`,
  body: `New in ${version}.\n\n## Download\n\n| a | b |`,
  html_url: 'https://github.com/',
  published_at: '2026-12-26T21:39:46Z',
  assets: [],
  ...more,
});

it('compares versions as numbers', () => {
  expect(newerThan('0.10.0', '0.9.9')).toBe(true);
  expect(newerThan('0.1.0', '0.1.0')).toBe(false);
  expect(newerThan('1.0', '1.0.1')).toBe(false);
});

it('waits for the file of this system before announcing a release', () => {
  const apk = {
    name: 'RivFTPUltra-0.2.0-Android.apk',
    browser_download_url: 'https://github.com/a.apk',
    digest: `sha256:${'a'.repeat(64)}`,
  };
  const found = release('0.2.0', { assets: [apk] });
  expect(updateFrom(found, 'android')).toMatchObject({
    version: '0.2.0',
    file: 'https://github.com/a.apk',
    sum: 'a'.repeat(64),
  });
  expect(updateFrom(found, 'ios')).toBeNull();
  expect(updateFrom(found, 'freebsd')).toBeNull();
});

it('tells the news of every version that was skipped, without the table of files', () => {
  const list = [release('1.1.0'), release('1.10.0'), release('1.2.0'), release('2.0.0', { draft: true })];
  const news = newsSince(list, '1.1.0');
  expect(news.map((item) => item.version)).toEqual(['1.10.0', '1.2.0']);
  expect(news[0]).toEqual({ version: '1.10.0', notes: 'New in 1.10.0.', at: 1798321186 });
});

it('has the same versions in both changelogs', () => {
  const [english, french] = ['CHANGELOG.md', 'CHANGELOG.fr.md'].map((file) =>
    newsFromChangelog(readFileSync(file, 'utf8')),
  );
  expect(french.map((item) => item.version)).toEqual(english.map((item) => item.version));
  expect(english[0].notes).not.toContain('## ');
});
