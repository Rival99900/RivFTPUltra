import { execSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

/** Builds the interface and the engine once. Both are instant when nothing changed. */
export default function build(): void {
  const cwd = fileURLToPath(new URL('../..', import.meta.url));
  execSync('npx vite build --logLevel warn && cargo build -q -p rivftp-bridge', { cwd, stdio: 'inherit' });
}
