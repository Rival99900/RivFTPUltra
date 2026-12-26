import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow, ProgressBarStatus, UserAttentionType } from '@tauri-apps/api/window';
import { useEffect } from 'react';
import type { Job } from './types';

/** How far the current transfers are, all together. Null when nothing moves. */
export function overall(jobs: Record<number, Job>) {
  const list = Object.values(jobs);
  const moving = list.filter((job) => ['running', 'waiting', 'conflict'].includes(job.state));
  if (moving.length === 0) return null;
  const speed = moving.reduce((sum, job) => sum + (job.state === 'running' ? job.speed : 0), 0);
  // What just finished belongs to the same batch: the bar must not jump back.
  const first = Math.min(...moving.map((job) => job.id));
  const batch = list
    .filter((job) => job.id >= first && ['done', 'skipped'].includes(job.state))
    .concat(moving);
  const size = batch.reduce((sum, job) => sum + job.size, 0);
  const done = batch.reduce((sum, job) => sum + (moving.includes(job) ? job.done : job.size), 0);
  return {
    left: moving.length,
    share: size > 0 ? Math.min(1, done / size) : 0,
    speed,
    seconds: speed > 0 ? (size - done) / speed : Infinity,
  };
}

/** The same progress on the button of the window in the taskbar. */
export function useTaskbar(jobs: Record<number, Job>): void {
  const now = overall(jobs);
  const percent = now ? Math.round(now.share * 100) : null;
  useEffect(() => {
    if (!isTauri()) return;
    const status = percent === null ? ProgressBarStatus.None : ProgressBarStatus.Normal;
    // Not every system has such a bar.
    getCurrentWindow()
      .setProgressBar({ status, progress: percent ?? 0 })
      .catch(() => {});
  }, [percent]);
}

/** The button of the window lights up when the work is over and the person is elsewhere. */
export function callForAttention(): void {
  if (!isTauri() || document.hasFocus()) return;
  getCurrentWindow()
    .requestUserAttention(UserAttentionType.Informational)
    .catch(() => {});
}
