import { expect, test } from 'vitest';
import { compareLines, fold } from './lines';

const seen = (before: string, after: string) =>
  compareLines(before, after)
    .map((line) => ({ same: ' ', gone: '-', new: '+' })[line.kind] + line.text)
    .join('|');

test('finds the shortest way from one text to the other', () => {
  expect(seen('a\nb\nc\n', 'a\nc\nd\n')).toBe(' a|-b| c|+d');
  expect(seen('same', 'same')).toBe(' same');
  expect(seen('', 'a\nb')).toBe('+a|+b');
  expect(seen('a\nb', '')).toBe('-a|-b');
  expect(seen('a\r\nb\r\n', 'a\nb\n')).toBe(' a| b');
  expect(seen('1\n2\n3\n4\n5', '0\n1\n3\n4\nx\n5')).toBe('+0| 1|-2| 3| 4|+x| 5');
});

test('rebuilds both texts, whatever they are', () => {
  let seed = 7;
  const next = (most: number) => (seed = (seed * 48271) % 2147483647) % most;
  for (let round = 0; round < 200; round += 1) {
    const make = () => Array.from({ length: next(14) }, () => 'abcd'[next(4)]);
    const [a, b] = [make(), make()];
    const lines = compareLines(a.join('\n'), b.join('\n'));
    expect(lines.filter((line) => line.kind !== 'new').map((line) => line.text)).toEqual(a);
    expect(lines.filter((line) => line.kind !== 'gone').map((line) => line.text)).toEqual(b);
  }
});

test('texts without anything in common do not freeze the window', () => {
  const make = (letter: string) => Array.from({ length: 20_000 }, (_, at) => letter + at).join('\n');
  const start = performance.now();
  expect(compareLines(make('a'), make('b'))).toHaveLength(40_000);
  expect(performance.now() - start).toBeLessThan(3000);
});

test('folds what did not change', () => {
  const text = Array.from({ length: 30 }, (_, at) => `line ${at}`);
  const rows = fold(compareLines(text.join('\n'), text.with(15, 'new').join('\n')), 2);
  expect(rows[0]).toEqual({ hidden: 13 });
  expect(rows.at(-1)).toEqual({ hidden: 12 });
  expect(rows).toHaveLength(8);
});
