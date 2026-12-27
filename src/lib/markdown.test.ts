import { renderToStaticMarkup } from 'react-dom/server';
import { createElement } from 'react';
import { expect, it, vi } from 'vitest';
import { blocksOf } from './markdown';

vi.stubGlobal('navigator', { language: 'en' });
vi.stubGlobal('window', { addEventListener: () => {} });
const { Markdown } = await import('../parts/Markdown');
const html = (text: string) => renderToStaticMarkup(createElement(Markdown, { text }));

it('reads what release notes are made of', () => {
  const kinds = blocksOf(
    '# Title\n\nWords\ngo on.\n\n- a\n- b\n  - inside\n\n1. one\n\n> said\n\n```\ncode\n```\n\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |',
  );
  expect(kinds.map((block) => block.kind)).toEqual([
    'title',
    'text',
    'list',
    'list',
    'quote',
    'code',
    'line',
    'table',
  ]);
  expect(kinds[1]).toEqual({ kind: 'text', text: 'Words go on.' });
  expect(html('- a\n  - b')).toContain('<li>a<ul><li>b</li></ul></li>');
});

it('draws the words like GitHub does', () => {
  expect(html('**bold** *soft* `x < y` ~~no~~ <kbd>Ctrl</kbd>')).toBe(
    '<div class="markdown"><p><strong>bold</strong> <em>soft</em> <code>x &lt; y</code> <s>no</s> <kbd>Ctrl</kbd></p></div>',
  );
  expect(html('- [x] done')).toContain('class="done"');
  // The names of files are full of underscores and stars that mean nothing.
  expect(html('my_file_name.txt and *.php')).toContain('my_file_name.txt and *.php');
});

it('never lets a release bring code or strange links into the app', () => {
  const bad = html(
    '<script>alert(1)</script> <img src=x onerror=alert(1)> [a](javascript:alert(1)) <b>c</b>',
  );
  expect(bad).not.toMatch(/<script|<img|<b>|href="javascript/);
  expect(html('[site](https://example.org)')).toContain('href="https://example.org"');
});
