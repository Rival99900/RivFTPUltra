import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { EngineError } from './types';

type Handler = (name: string, data: unknown) => void;

/** Runs an action of the engine. Fails with an `EngineError`. */
export async function call<T = null>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri()) return invoke<T>('call', { name, args });
  const answer = await fetch('/call', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name, args }),
  });
  const body = await answer.json();
  if (!answer.ok) throw body as EngineError;
  return body as T;
}

export async function listenToEngine(handler: Handler): Promise<void> {
  if (isTauri()) {
    await listen<{ name: string; data: unknown }>('engine', ({ payload }) =>
      handler(payload.name, payload.data),
    );
    return;
  }
  await new Promise<void>((ready) => {
    const source = new EventSource('/events');
    source.onopen = () => ready();
    source.onerror = () => ready();
    source.onmessage = (event) => {
      const { name, data } = JSON.parse(event.data);
      handler(name, data);
    };
  });
}

export function asEngineError(error: unknown): EngineError {
  if (error && typeof error === 'object' && 'code' in error) return error as EngineError;
  return { code: 'system', message: String(error) };
}
