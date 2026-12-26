/** A release, as GitHub describes it. */
export interface Release {
  tag_name: string;
  body: string | null;
  html_url: string;
  assets: { name: string }[];
}

/** The end of the file that each system needs, when the app cannot replace itself. */
const files: Record<string, string> = {
  windows: '-portable.exe',
  linux: '.deb',
  macos: '.dmg',
  android: '.apk',
  ios: '.ipa',
};

/** What this system can get from a release. Null while its file is still being built. */
export function updateFrom(release: Release, platform: string) {
  const ready = release.assets.some(({ name }) => name.endsWith(files[platform] ?? '?'));
  if (!ready) return null;
  return {
    version: release.tag_name.replace(/^v/, ''),
    notes: release.body ?? '',
    page: release.html_url,
  };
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
