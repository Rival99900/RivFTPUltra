import type { Entry } from '../lib/types';

/** Drawn for the app on a 20 by 20 grid, 1.6 stroke. */
const shapes = {
  up: 'M10 16V5M5.500 9 10 4.500 14.500 9',
  refresh: 'M16 10a6 6 0 1 1-1.900-4.400M16.300 3v3.400h-3.400',
  plus: 'M10 4.500v11M4.500 10h11',
  close: 'm5.500 5.500 9 9m0-9-9 9',
  search: 'M13 13l3.500 3.500M14 8.800a5.200 5.200 0 1 1-10.400 0 5.200 5.200 0 0 1 10.400 0z',
  settings: 'M4 6h6m4 0h2M4 14h2m4 0h6M12 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM8 16a2 2 0 1 0 0-4 2 2 0 0 0 0 4z',
  servers: 'M4 4.500h12v4.500H4zM4 11h12v4.500H4zM6.800 6.800h.01M6.800 13.200h.01',
  lock: 'M5 9h10v7H5zM7 9V6.800a3 3 0 0 1 6 0V9',
  unlock: 'M5 9h10v7H5zM7 9V6.500a3 3 0 0 1 5.800-1',
  right: 'M4 10h11.500M11 5.500l4.500 4.500-4.500 4.500',
  left: 'M16 10H4.500M9 5.500 4.500 10 9 14.500',
  chevron: 'm8 5.500 4.500 4.500L8 14.500',
  down: 'm5.500 8 4.500 4.500L14.500 8',
  check: 'm4.500 10.500 3.700 3.700 7.300-8',
  pause: 'M7.500 5v10M12.500 5v10',
  play: 'M7 4.800v10.400l8-5.200z',
  tools: 'M4 5h12M4 10h8M4 15h5M15 12v5M12.500 14.500h5',
  cup: 'M3.500 6.500h10.500v4.800a4.200 4.200 0 0 1-4.200 4.200H7.700a4.200 4.200 0 0 1-4.200-4.200zM14 8h1.100a2.300 2.300 0 0 1 0 4.600h-1.300M6.200 2.500v1.500M8.800 2.500v1.500M11.400 2.500v1.500',
  code: 'M7 6 3 10l4 4M13 6l4 4-4 4',
  folder: 'M3 5.500h4.800l1.600 1.800H17v8.200H3z',
  copy: 'M7.500 7.500h9v9h-9zM12.500 7.500v-4h-9v9h4',
  trophy:
    'M6.500 3.500h7v4.500a3.500 3.500 0 0 1-7 0zM6.500 5H4v1.200a2.500 2.500 0 0 0 2.700 2.500M13.500 5H16v1.200a2.500 2.500 0 0 1-2.700 2.500M10 11.500v3M7 16.500h6',
  save: 'M4 3.500h10l2.500 2.500V16.500H3.500v-13zM7 3.500v4h5.500v-4M6.500 16.500v-5h7v5',
  star: 'm10 3.300 2 4.300 4.700.600-3.500 3.200.900 4.700L10 13.800l-4.100 2.300.900-4.700-3.500-3.200 4.700-.600z',
  gallery:
    'M3.500 3.500h5.500v5.500H3.500zM11 3.500h5.500v5.500H11zM3.500 11h5.500v5.500H3.500zM11 11h5.500v5.500H11z',
  list: 'M3.500 5.500h13M3.500 10h13M3.500 14.500h13',
  dots: 'M10 4.800v.01M10 10v.01M10 15.200v.01',
  live: 'M10 10v.01M6.800 13.200a4.500 4.500 0 0 1 0-6.400M13.200 6.800a4.500 4.500 0 0 1 0 6.400M4.300 15.700a8 8 0 0 1 0-11.400M15.700 4.300a8 8 0 0 1 0 11.400',
  shield:
    'M10 2.800 4 5v4.800c0 3.600 2.500 6.200 6 7.400 3.500-1.200 6-3.800 6-7.400V5zM7.300 10l2 2 3.500-4',
  update: 'M10 3.500v8.500M6.500 8.500 10 12l3.500-3.500M4 16.500h12',
  computer: 'M3 4.500h14v9H3zM7.500 16.500h5M10 13.500v3',
  radar: 'M10 10l4.500-4.500M10 3a7 7 0 1 0 7 7M10 6.500a3.500 3.500 0 1 0 3.500 3.500',
  info: 'M10 9.200V14M10 6.400h.01M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0z',
  lantern:
    'M7 7.500h6l1.200 6.500H5.800zM6.800 16.500h6.400M8 7.500V6a2 2 0 0 1 4 0v1.500M10 2.500V4M10 10v1.800',
  website:
    'M3 10a7 7 0 1 0 14 0 7 7 0 0 0-14 0zM3 10h14M10 3c2.400 2.200 2.400 11.800 0 14M10 3c-2.400 2.200-2.400 11.800 0 14',
  ssh: 'M3.500 4.500h13v11h-13zM6.500 8l2.200 2-2.200 2M10.500 12.500h3',
  console:
    'M6.500 6h7c2.500 0 3.800 7.500 2.300 8.600-1.500 1-2.400-2.100-3.800-2.100H8c-1.400 0-2.300 3.100-3.800 2.100C2.700 13.500 4 6 6.500 6zM7 8.300v2M6 9.300h2M12.800 9.300h.01',
  nas: 'M5 3.500h10v13H5zM5 8h10M5 12.200h10M12.500 5.800h.01M12.500 10.100h.01M12.500 14.400h.01',
  other: 'M4 6h6m4 0h2M4 14h2m4 0h6M12 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM8 16a2 2 0 1 0 0-4 2 2 0 0 0 0 4z',
  desktop: 'M3.500 4.500h13v8.500h-13zM7.500 16h5M10 13v3',
  toolbox: 'M3 7.500h14v8.500H3zM7 7.500V5h6v2.500M3 11.500h5M12 11.500h5M8 10.300h4v2.500H8z',
  clock: 'M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0zM10 6v4.200l2.800 1.700',
  camera: 'M3 6.500h3.300L7.700 4.500h4.600l1.400 2H17V15.500H3zM13 11a3 3 0 1 1-6 0 3 3 0 0 1 6 0z',
  pulse: 'M2.500 10.500h3.300l2-5.500 3.700 10 2.200-4.500h3.800',
  phone: 'M6 2.800h8v14.400H6zM9.200 14.600h1.600',
  zip: 'M5 2.500h10v15H5zM10 2.500v1.500M10 6v1.500M10 9.500v1M8.500 10.500h3v3.500h-3z',
  note: 'M4 3.500h12v9l-4 4H4zM16 12.500h-4v4M7 7.500h6M7 10.500h3',
  bell: 'M5 13.500c1-1.200 1.300-2.500 1.300-4.500a3.700 3.700 0 0 1 7.400 0c0 2 .300 3.300 1.300 4.500zM8.500 16.300h3M10 5.300V3.500',
  bolt: 'M11.200 2.800 4.800 11h4.400l-.900 6.200L15.200 9h-4.600z',
  history: 'M4 10a6.300 6.300 0 1 1 1.700 4.300M3.700 14.800v-3h3M10 6.500V10l2.500 1.500',
  follow:
    'M2.800 10S5.500 5.500 10 5.500 17.200 10 17.200 10 14.500 14.500 10 14.500 2.800 10 2.800 10zM12 10a2 2 0 1 1-4 0 2 2 0 0 1 4 0z',
  question:
    'M7.300 7.300a2.700 2.700 0 1 1 4 2.500c-.900.500-1.300 1-1.300 2M10 14.500v.01M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0z',
  gauge: 'M3.500 14.500a7 7 0 1 1 13 0M10 11.500l3.200-3.700M10 11.500v.01',
  bin: 'M4 5.500h12M8 5.500v-2h4v2M5.500 5.500l.800 11h7.400l.800-11M8.500 8.500v5M11.500 8.500v5',
  first: 'M4.500 4h11M10 16.500V7.500M6 11.500l4-4 4 4',
  weigh:
    'M10 3.500v13M6 16.500h8M4 6h12M4 6l-2 5.500a2.200 2.200 0 0 0 4 0zM16 6l-2 5.500a2.200 2.200 0 0 0 4 0z',
  texts:
    'M3 4h5.500v12H3zM11.500 4H17v12h-5.500zM4.800 7.500h2M4.800 10.500h2M13.300 7.500h2M13.300 12.500h2',
  home: 'M4 9.500 10 4l6 5.500M5.500 8.500V16h9V8.500',
} as const;

export type IconName = keyof typeof shapes;

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 20 20" aria-hidden="true">
      <path d={shapes[name]} strokeWidth={name === 'dots' ? 2.6 : undefined} />
    </svg>
  );
}

const families: Record<string, string> = {
  image: 'png jpg jpeg gif webp svg ico bmp avif dds',
  code: 'html htm css scss js mjs cjs ts tsx jsx php py rb go rs c h cpp java sh bat ps1 sql json xml yml yaml toml vue lua',
  archive: 'zip gz tar rar 7z xz bz2 tgz iso pkg deb jar',
  media: 'mp3 wav ogg flac mp4 mkv avi mov webm at9',
};

export function family(name: string): string {
  const ext = name.toLowerCase().split('.').pop() ?? '';
  return Object.keys(families).find((key) => families[key].split(' ').includes(ext)) ?? 'plain';
}

/** A folder, a sheet with a colored corner, or a sheet with an arrow for links. */
export function FileIcon({ entry, size = 20 }: { entry: Entry; size?: number }) {
  if (entry.kind === 'dir')
    return (
      <svg className="file-icon folder" width={size} height={size} viewBox="0 0 20 20" aria-hidden="true">
        <path d="M2.500 5.500a1.500 1.500 0 0 1 1.500-1.500h3.600l1.900 2H16a1.500 1.500 0 0 1 1.500 1.500V15a1.500 1.500 0 0 1-1.500 1.500H4A1.500 1.500 0 0 1 2.500 15z" />
      </svg>
    );
  const type = entry.kind === 'link' ? 'link' : family(entry.name);
  return (
    <svg className={`file-icon ${type}`} width={size} height={size} viewBox="0 0 20 20" aria-hidden="true">
      <path
        className="sheet"
        d="M5 2.500h6.500L16 7v9.500a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-13a1 1 0 0 1 1-1z"
      />
      {type === 'link' ? (
        <path className="sign" d="M7 14c0-3 1.500-4.500 5-4.500M10 7.300l2.300 2.200L10 11.700" />
      ) : (
        <path className="corner" d="M11.500 2.500 16 7h-3.500a1 1 0 0 1-1-1z" />
      )}
    </svg>
  );
}
