import { expect, it } from 'vitest';
import { en } from '../i18n/en';
import { aboutKeys, aboutName } from './about';

it('explains usual names, whatever their letters', () => {
  expect(aboutName('.htaccess', false)).toEqual({ text: 'about_htaccess', advice: 'keep' });
  expect(aboutName('Thumbs.db', false)?.advice).toBe('free');
  expect(aboutName('error_log', false)?.text).toBe('about_log');
  expect(aboutName('blog.php', false)?.text).toBe('about_php');
  expect(aboutName('phpinfo.php', false)?.text).toBe('about_testPage');
  expect(aboutName('node_modules', true)?.text).toBe('about_nodeModules');
  expect(aboutName('holiday.jpg', false)).toBeNull();
  // A file and a folder with the same name are two things.
  expect(aboutName('.git', false)).toBeNull();
});

it('has words for each of them, and no word too many', () => {
  const written = Object.keys(en).filter((key) => key.startsWith('about_'));
  expect(written.sort()).toEqual([...aboutKeys].sort());
});
