import { describe, expect, it } from 'vitest';
import { crumbs, formatMode, formatSize, joinPath, parentPath, parseAddress, sortEntries } from './format';
import type { Entry } from './types';

const entry = (name: string, kind: Entry['kind'] = 'file', size = 0): Entry => ({
  name,
  kind,
  size,
  mtime: null,
  precise: false,
  mode: null,
  owner: null,
  group: null,
  target: null,
  hidden: null,
});

describe('paths', () => {
  it('goes up and down on both kinds of computers', () => {
    expect(joinPath('local', 'C:\\Users', 'riv')).toBe('C:\\Users\\riv');
    expect(joinPath('local', 'C:\\', 'Users')).toBe('C:\\Users');
    expect(joinPath('remote', '/', 'www')).toBe('/www');
    expect(parentPath('local', 'C:\\Users\\riv')).toBe('C:\\Users');
    expect(parentPath('local', 'C:\\Users')).toBe('C:\\');
    expect(parentPath('local', 'C:\\')).toBeNull();
    expect(parentPath('remote', '/www')).toBe('/');
    expect(parentPath('remote', '/')).toBeNull();
    // A backslash is a normal character in a server file name.
    expect(parentPath('remote', '/a/b\\c')).toBe('/a');
  });

  it('lists every step', () => {
    expect(crumbs('remote', '/a/b').map((step) => step.path)).toEqual(['/', '/a', '/a/b']);
    expect(crumbs('local', 'D:\\x').map((step) => step.name)).toEqual(['D:', 'x']);
  });
});

describe('addresses', () => {
  it('understands what people paste', () => {
    expect(parseAddress('ftp.example.org')).toMatchObject({
      protocol: 'auto',
      host: 'ftp.example.org',
      port: 0,
    });
    expect(parseAddress('192.168.1.20:2121')).toMatchObject({ host: '192.168.1.20', port: 2121 });
    expect(parseAddress('sftp://riv:p%40ss@host.org:2222/var/www')).toEqual({
      protocol: 'sftp',
      user: 'riv',
      password: 'p@ss',
      host: 'host.org',
      port: 2222,
      path: '/var/www',
    });
    expect(parseAddress('riv@host:22')).toMatchObject({ protocol: 'sftp', user: 'riv' });
    expect(parseAddress('two words')).toBeNull();
  });
});

describe('display', () => {
  it('uses the units of each language', () => {
    expect(formatSize(1536, 'fr')).toBe('1,5\u00a0Ko');
    expect(formatSize(1536, 'en')).toBe('1.5\u00a0KB');
    expect(formatSize(12, 'en')).toBe('12\u00a0B');
  });

  it('writes the rights like a server does', () => {
    expect(formatMode(0o644)).toBe('rw-r--r--');
    expect(formatMode(null)).toBe('');
  });

  it('keeps folders first and counts like people', () => {
    const names = (ascending: boolean) =>
      sortEntries([entry('f10'), entry('f2'), entry('z', 'dir')], 'name', ascending).map((e) => e.name);
    expect(names(true)).toEqual(['z', 'f2', 'f10']);
    expect(names(false)).toEqual(['z', 'f10', 'f2']);
  });
});
