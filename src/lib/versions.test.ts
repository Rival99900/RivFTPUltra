import { expect, it } from 'vitest';
import { newerThan, updateFrom } from './versions';

it('compares versions as numbers', () => {
  expect(newerThan('0.10.0', '0.9.9')).toBe(true);
  expect(newerThan('0.1.0', '0.1.0')).toBe(false);
  expect(newerThan('1.0', '1.0.1')).toBe(false);
});

it('waits for the file of this system before announcing a release', () => {
  const release = {
    tag_name: 'v0.2.0',
    body: null,
    html_url: 'https://github.com/',
    assets: [{ name: 'RivFTPUltra-0.2.0-Android.apk' }],
  };
  expect(updateFrom(release, 'android')?.version).toBe('0.2.0');
  expect(updateFrom(release, 'ios')).toBeNull();
  expect(updateFrom(release, 'freebsd')).toBeNull();
});
