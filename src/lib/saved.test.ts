import { expect, test } from 'vitest';
import { due } from './saved';
import type { SavedTask } from './types';

const task = (id: string, every: number, lastRun: number) => ({ id, every, lastRun }) as SavedTask;

test('a task starts on its own when its time has come, and waits after a failure', () => {
  const now = 1_000_000;
  const list = [
    task('click', 0, 0),
    task('late', 24, now - 90_000),
    task('early', 24, now - 80_000),
    task('hour', 1, now - 3600),
    task('failed', 1, now - 9000),
  ];
  const names = due(list, now, new Map([['failed', now - 60]])).map(({ id }) => id);
  expect(names).toEqual(['late', 'hour']);
});
