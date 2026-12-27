/** A release, as GitHub describes it. */
export interface Release {
  tag_name: string;
  body: string | null;
  html_url: string;
  published_at?: string | null;
  draft?: boolean;
  prerelease?: boolean;
  assets: { name: string; browser_download_url?: string; digest?: string | null }[];
}

/** The news of one version. */
export interface News {
  version: string;
  notes: string;
  /** Seconds since 1970. */
  at: number | null;
}

/** The end of the file that each system needs. */
const files: Record<string, string> = {
  windows: '-Portable.exe',
  linux: '.deb',
  macos: '.dmg',
  android: '.apk',
  ios: '.ipa',
};

const number = (release: Release) => release.tag_name.replace(/^v/, '');

/** What this system can get from a release. Null while its file is still being built. */
export function updateFrom(release: Release, platform: string) {
  const file = release.assets.find(({ name }) => name.endsWith(files[platform] ?? '?'));
  if (!file) return null;
  return {
    version: number(release),
    notes: release.body ?? '',
    page: release.html_url,
    file: file.browser_download_url ?? null,
    sum: file.digest?.replace(/^sha256:/, '') ?? null,
  };
}

/** The releases after `current`, the most recent first, without their table of files. */
export function newsSince(releases: Release[], current: string): News[] {
  return releases
    .filter((release) => !release.draft && !release.prerelease && newerThan(number(release), current))
    .sort((a, b) => (newerThan(number(a), number(b)) ? -1 : 1))
    .map((release) => ({
      version: number(release),
      notes: (release.body ?? '').split(/^## Download\b/m)[0].trim(),
      at: release.published_at ? Math.floor(Date.parse(release.published_at) / 1000) : null,
    }));
}

/** The versions of the changelog that travels with the app. */
export function newsFromChangelog(text: string): News[] {
  return text
    .split(/^## /m)
    .slice(1)
    .map((part) => ({
      version: part.split('\n', 1)[0].trim().split(' ')[0],
      notes: part.slice(part.indexOf('\n')).trim(),
      at: null,
    }));
}

export function newerThan(a: string, b: string): boolean {
  const numbers = (version: string) => version.split(/[.-]/).map((part) => Number.parseInt(part, 10) || 0);
  const [left, right] = [numbers(a), numbers(b)];
  for (let index = 0; index < 3; index += 1) {
    const step = (left[index] ?? 0) - (right[index] ?? 0);
    if (step !== 0) return step > 0;
  }
  return false;
}
