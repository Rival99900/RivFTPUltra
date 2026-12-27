/** The Markdown of GitHub, as far as release notes and README files need it. */
export type Block =
  | { kind: 'text'; text: string }
  | { kind: 'title'; level: number; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'line' }
  | { kind: 'quote'; blocks: Block[] }
  | { kind: 'list'; ordered: boolean; items: Item[] }
  | { kind: 'table'; head: string[]; rows: string[][] };

interface Item {
  text: string;
  /** For a box to tick. */
  done?: boolean;
  blocks: Block[];
}

const bullet = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;
const cells = (line: string) =>
  line
    .trim()
    .replace(/^\||\|$/g, '')
    .split(/(?<!\\)\|/)
    .map((cell) => cell.trim().replaceAll('\\|', '|'));

export function blocksOf(source: string): Block[] {
  const lines = source.replace(/<!--[\s\S]*?-->/g, '').split(/\r?\n/);
  const out: Block[] = [];
  let at = 0;
  const starts = (line: string) =>
    /^\s*$|^#{1,6}\s|^\s*(```|~~~)|^>|^\s*([-*_])(\s*\2){2,}\s*$/.test(line) || bullet.test(line);
  while (at < lines.length) {
    const line = lines[at];
    const title = /^(#{1,6})\s+(.*?)\s*#*$/.exec(line);
    const fence = /^\s*(```|~~~)/.exec(line);
    if (!line.trim()) at += 1;
    else if (title) {
      out.push({ kind: 'title', level: title[1].length, text: title[2] });
      at += 1;
    } else if (fence) {
      const body: string[] = [];
      for (at += 1; at < lines.length && !lines[at].trim().startsWith(fence[1]); at += 1)
        body.push(lines[at]);
      out.push({ kind: 'code', text: body.join('\n') });
      at += 1;
    } else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      out.push({ kind: 'line' });
      at += 1;
    } else if (line.startsWith('>')) {
      const body: string[] = [];
      for (; at < lines.length && lines[at].startsWith('>'); at += 1)
        body.push(lines[at].replace(/^>\s?/, ''));
      out.push({ kind: 'quote', blocks: blocksOf(body.join('\n')) });
    } else if (bullet.test(line)) {
      const [, indent, mark] = bullet.exec(line) ?? [];
      const items: Item[] = [];
      while (at < lines.length) {
        const hit = bullet.exec(lines[at]);
        if (!hit || hit[1].length !== indent.length || /\d/.test(hit[2]) !== /\d/.test(mark)) break;
        const box = /^\[([ xX])\]\s+(.*)$/.exec(hit[3]);
        const inside: string[] = [];
        let text = box ? box[2] : hit[3];
        for (at += 1; at < lines.length; at += 1) {
          const next = lines[at];
          const deeper = /^(\s*)/.exec(next)?.[1].length ?? 0;
          if (!next.trim()) {
            // An empty line only stays inside when something deeper follows.
            const after = lines[at + 1] ?? '';
            if (!after.trim() || (/^(\s*)/.exec(after)?.[1].length ?? 0) <= indent.length) break;
            inside.push('');
          } else if (deeper > indent.length) {
            if (inside.length === 0 && !starts(next)) text += ` ${next.trim()}`;
            else inside.push(next.slice(Math.min(deeper, indent.length + 2)));
          } else if (starts(next)) break;
          else text += ` ${next.trim()}`;
        }
        items.push({ text, blocks: blocksOf(inside.join('\n')), ...(box && { done: box[1] !== ' ' }) });
        while (at + 1 < lines.length && !lines[at].trim() && bullet.exec(lines[at + 1])?.[1] === indent)
          at += 1;
      }
      out.push({ kind: 'list', ordered: /\d/.test(mark), items });
    } else if (line.includes('|') && /^[\s|:-]*-[\s|:-]*$/.test(lines[at + 1] ?? '')) {
      const head = cells(line);
      const rows: string[][] = [];
      for (at += 2; at < lines.length && lines[at].includes('|'); at += 1) rows.push(cells(lines[at]));
      out.push({ kind: 'table', head, rows });
    } else {
      const body = [line.trim()];
      for (at += 1; at < lines.length && !starts(lines[at]); at += 1) body.push(lines[at].trim());
      out.push({ kind: 'text', text: body.join(' ') });
    }
  }
  return out;
}
