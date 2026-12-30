export interface Line {
  /** `same`, or on one side only. */
  kind: 'same' | 'gone' | 'new';
  text: string;
  /** The number of the line on each side. */
  before: number | null;
  after: number | null;
}

/** More changes than this, and the texts have too little in common to be shown line by line. */
const LIMIT = 1000;

const split = (text: string) => {
  const lines = text.replaceAll('\r\n', '\n').split('\n');
  // The end of the last line is not one more line.
  if (lines.at(-1) === '') lines.pop();
  return lines;
};

/** The shortest way from one text to the other, by the method of Eugene Myers. */
export function compareLines(before: string, after: string): Line[] {
  const [a, b] = [split(before), split(after)];
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start += 1;
  let end = 0;
  while (end < a.length - start && end < b.length - start && a.at(-1 - end) === b.at(-1 - end)) end += 1;
  const steps = middle(a.slice(start, a.length - end), b.slice(start, b.length - end));
  const lines: Line[] = [];
  let [x, y] = [0, 0];
  const add = (kind: Line['kind']) => {
    if (kind === 'new') lines.push({ kind, text: b[y], before: null, after: ++y });
    else if (kind === 'gone') lines.push({ kind, text: a[x], before: ++x, after: null });
    else lines.push({ kind, text: a[x], before: ++x, after: ++y });
  };
  for (let index = 0; index < start; index += 1) add('same');
  steps.forEach(add);
  for (let index = 0; index < end; index += 1) add('same');
  return lines;
}

function middle(a: string[], b: string[]): Line['kind'][] {
  const all = (): Line['kind'][] => [...a.map(() => 'gone' as const), ...b.map(() => 'new' as const)];
  if (a.length === 0 || b.length === 0) return all();
  const most = Math.min(a.length + b.length, LIMIT);
  // For each diagonal, how far one can go. A copy of each round is kept to walk back.
  let far = new Map<number, number>([[1, 0]]);
  const rounds: Map<number, number>[] = [];
  for (let changes = 0; changes <= most; changes += 1) {
    rounds.push(new Map(far));
    const next = new Map(far);
    for (let k = -changes; k <= changes; k += 2) {
      const down = k === -changes || (k !== changes && (far.get(k - 1) ?? -1) < (far.get(k + 1) ?? -1));
      let x = down ? (far.get(k + 1) ?? 0) : (far.get(k - 1) ?? 0) + 1;
      let y = x - k;
      while (x < a.length && y < b.length && a[x] === b[y]) {
        x += 1;
        y += 1;
      }
      next.set(k, x);
      if (x >= a.length && y >= b.length) return walkBack(rounds, a.length, b.length);
    }
    far = next;
  }
  return all();
}

function walkBack(rounds: Map<number, number>[], endX: number, endY: number): Line['kind'][] {
  const steps: Line['kind'][] = [];
  let [x, y] = [endX, endY];
  for (let changes = rounds.length - 1; changes >= 0; changes -= 1) {
    const far = rounds[changes];
    const k = x - y;
    const down = k === -changes || (k !== changes && (far.get(k - 1) ?? -1) < (far.get(k + 1) ?? -1));
    const from = down ? k + 1 : k - 1;
    const oldX = far.get(from) ?? 0;
    const oldY = oldX - from;
    while (x > oldX && y > oldY) {
      steps.push('same');
      x -= 1;
      y -= 1;
    }
    if (changes > 0) steps.push(down ? 'new' : 'gone');
    [x, y] = [oldX, oldY];
  }
  return steps.reverse();
}

/** Long stretches without a change are folded: only a few lines around each change stay. */
export function fold(lines: Line[], around = 3): (Line | { hidden: number })[] {
  const near = new Set<number>();
  lines.forEach((line, index) => {
    if (line.kind === 'same') return;
    for (let at = index - around; at <= index + around; at += 1) near.add(at);
  });
  const out: (Line | { hidden: number })[] = [];
  let hidden = 0;
  lines.forEach((line, index) => {
    if (near.has(index)) {
      if (hidden > 0) out.push({ hidden });
      hidden = 0;
      out.push(line);
    } else hidden += 1;
  });
  if (hidden > 0) out.push({ hidden });
  return out;
}
