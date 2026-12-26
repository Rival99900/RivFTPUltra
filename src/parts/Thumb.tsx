import { useEffect, useRef, useState } from 'react';
import { call } from '../lib/engine';
import type { Entry } from '../lib/types';
import { FileIcon } from './Icon';

/** Pictures larger than this keep their icon, so a slow server stays usable. */
const LARGEST = 8 << 20;
const SIDE = 224;
const types: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  avif: 'image/avif',
  bmp: 'image/bmp',
  ico: 'image/x-icon',
  svg: 'image/svg+xml',
};

/** Small versions of the pictures seen lately, by server, path, date and size. */
const seen = new Map<string, Promise<string | null>>();
const KEPT = 600;

/** Reads a picture and makes it small. A game is known by its number, and the engine finds its icon. */
async function shrink(
  session: string | null,
  path: string,
  type: string,
  game: string | null,
): Promise<string | null> {
  const base64 = await (game
    ? call<string | null>('console.icon', { session, id: game })
    : call<string>('file.picture', { session, path }));
  if (!base64) return null;
  const image = new Image();
  image.src = `data:${type};base64,${base64}`;
  await image.decode();
  // Drawings without a size of their own.
  const [width, height] = [image.naturalWidth || SIDE, image.naturalHeight || SIDE];
  const scale = Math.min(1, SIDE / Math.max(width, height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  canvas.getContext('2d')?.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL('image/webp', 0.8);
}

interface Props {
  entry: Entry;
  path: string;
  session: string | null;
  /** The number of the game that this folder belongs to. */
  game?: string | null;
}

export function Thumb({ entry, path, session, game = null }: Props) {
  const box = useRef<HTMLSpanElement>(null);
  const [source, setSource] = useState<string | null>(null);
  const icon = entry.kind === 'dir' ? game : null;
  const type = icon
    ? types.png
    : entry.kind === 'file'
      ? types[entry.name.toLowerCase().split('.').pop() ?? '']
      : undefined;
  const key = icon ? `${session}|${icon}` : [session, path, entry.mtime, entry.size].join('|');

  useEffect(() => {
    setSource(null);
    if (!type || !box.current) return;
    if (!icon && (entry.size === 0 || entry.size > LARGEST)) return;
    let here = true;
    // Only what is on screen is asked, and only when it stays there for a moment.
    let wait: ReturnType<typeof setTimeout>;
    const watch = new IntersectionObserver(([spot]) => {
      clearTimeout(wait);
      if (!spot.isIntersecting) return;
      wait = setTimeout(() => {
        const picture = seen.get(key) ?? shrink(session, path, type, icon).catch(() => null);
        seen.set(key, picture);
        if (seen.size > KEPT) seen.delete(seen.keys().next().value ?? '');
        void picture.then((url) => here && setSource(url));
      }, 120);
    });
    watch.observe(box.current);
    return () => {
      here = false;
      clearTimeout(wait);
      watch.disconnect();
    };
  }, [key, type, entry.size, path, session, icon]);

  return (
    <span className="thumb" ref={box}>
      {source ? <img src={source} alt="" draggable={false} /> : <FileIcon entry={entry} size={44} />}
    </span>
  );
}
