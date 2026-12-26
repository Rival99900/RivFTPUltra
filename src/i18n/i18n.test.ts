import { readFileSync, readdirSync } from 'node:fs';
import { expect, it, vi } from 'vitest';
import { en, type Key } from './en';
import { fr } from './fr';

vi.stubGlobal('navigator', { language: 'en' });
const { translate } = await import('.');

const holes = (text: string) => [...new Set(text.match(/\{\w+\}/g))].sort();

it('has the same blanks to fill in both languages', () => {
  for (const key of Object.keys(en) as Key[]) expect(holes(fr[key]), key).toEqual(holes(en[key]));
});

it('counts like people do', () => {
  expect(translate('fr', 'items', { count: 1 })).toBe('1 élément');
  expect(translate('fr', 'items', { count: 3 })).toBe('3 éléments');
  expect(translate('en', 'items', { count: 0 })).toBe('0 items');
});

it('explains every error the engine can send', () => {
  const folder = new URL('../../core/src/', import.meta.url);
  const codes = new Set<string>();
  for (const file of readdirSync(folder)) {
    const source = readFileSync(new URL(file, folder), 'utf8').split('#[cfg(test)]')[0];
    for (const [, code] of source.matchAll(/Error::new\(\s*"(\w+)"/g)) codes.add(code);
    if (file === 'error.rs') for (const [, code] of source.matchAll(/=> "(\w+)"/g)) codes.add(code);
  }
  // Handled by their own screens, or impossible from the interface.
  for (const code of [
    'cancelled',
    'plain_only',
    'changed_on_server',
    'bad_request',
    'no_session',
    'bad_file',
  ])
    codes.delete(code);
  expect(codes.size).toBeGreaterThan(25);
  for (const code of codes) expect(en, code).toHaveProperty(`err_${code}`);
});
