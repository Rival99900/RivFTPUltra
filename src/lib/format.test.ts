import { describe, expect, it } from 'vitest';
import {
  badNames,
  batchName,
  crumbs,
  formatMode,
  formatSize,
  freeName,
  isVital,
  joinPath,
  nameTest,
  parentPath,
  parseAddress,
  sortEntries,
  titleId,
  webLink,
  wholeNumber,
  stamp,
} from './format';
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

describe('names', () => {
  it('a free name keeps the extension', () => {
    expect(freeName('photo.jpg', new Set(['photo.jpg']))).toBe('photo (2).jpg');
    expect(freeName('photo.jpg', new Set(['photo (2).jpg']))).toBe('photo (3).jpg');
    expect(freeName('.env', new Set())).toBe('.env (2)');
  });

  it('many names change with one rule', () => {
    const rule = { find: '', replace: '', before: '', after: '', letters: 'same', from: null } as const;
    expect(batchName('IMG_1.JPG', false, 0, 3, { ...rule, find: 'IMG_', replace: 'sea ' })).toBe('sea 1.JPG');
    expect(batchName('a.txt', false, 8, 12, { ...rule, after: ' ', from: 1 })).toBe('a 09.txt');
    expect(batchName('v1.2 FINAL', true, 0, 1, { ...rule, letters: 'lower' })).toBe('v1.2 final');
    expect([...badNames(['a', 'A', 'b/c', ' ', 'taken', 'fine'], ['Taken'])]).toEqual([
      'A',
      'b/c',
      ' ',
      'taken',
    ]);
  });

  it('a file of a website has an address', () => {
    expect(webLink('example.org', '/', '/public_html/a b/c.php')).toBe('https://example.org/a%20b/c.php');
    expect(webLink('http://example.org/', '/site', '/site/x.css')).toBe('http://example.org/x.css');
    expect(webLink('example.org', '/home/riv', '/home/riv/www')).toBe('https://example.org/');
  });
});

describe('consoles', () => {
  it('knows the number of a game when it sees one', () => {
    expect(titleId('CUSA90001')).toBe('CUSA90001');
    expect(titleId('PPSA90001-app')).toBe('PPSA90001');
    for (const name of ['CUSA9000', 'CUSA900012', 'cusa90001', 'holiday']) expect(titleId(name)).toBeNull();
  });

  it('knows what a console needs to start', () => {
    for (const path of ['/system', '/system_data/priv/mms', '/data', '/user/app', '/user/home/10aa20bb'])
      expect(isVital(path), path).toBe(true);
    for (const path of [
      '/data/homebrew',
      '/user/app/CUSA90001',
      '/user/home/10aa20bb/savedata',
      '/mnt/usb0/a',
    ])
      expect(isVital(path), path).toBe(false);
  });
});

it('keeps a number between its bounds', () => {
  expect(['21', '', 'x', '-4', '3.9', '70000'].map((text) => wholeNumber(text, 65535))).toEqual([
    21, 0, 0, 0, 3, 65535,
  ]);
});

it('stamps the name of a copy with a date that sorts', () => {
  expect(stamp(new Date(2026, 0, 5, 7, 8, 9))).toBe('2026-01-05 07.08.09');
});

it('a pattern is the whole name, and a word is a part of it', () => {
  const pictures = nameTest('*.jpg, photo?.png');
  expect(['a.JPG', 'photo1.png', 'photo10.png', 'a.jpg.txt'].map(pictures)).toEqual([
    true,
    true,
    false,
    false,
  ]);
  expect(nameTest('log')('error_LOG.txt')).toBe(true);
  expect(nameTest('a.b')('axb')).toBe(false);
  expect(nameTest(' , ')('anything')).toBe(false);
});

it('folders are sorted by their weight once it is known', () => {
  const entry = (name: string) => ({ name, kind: 'dir', size: 4096 }) as Entry;
  const list = ['a', 'b', 'c'].map(entry);
  const names = sortEntries(list, 'size', false, { a: 5, b: 50 }).map((item) => item.name);
  expect(names).toEqual(['b', 'a', 'c']);
});
