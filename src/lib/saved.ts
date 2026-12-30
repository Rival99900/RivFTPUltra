import { attempt, complain, connect, say, toast, transfer } from './actions';
import { asEngineError, call } from './engine';
import { baseName, joinPath, stamp } from './format';
import { get, set } from './store';
import type { Entry, SavedTask, Side } from './types';

function keep(tasks: SavedTask[]): void {
  set({ tasks });
  void call('memo.save', { name: 'tasks', value: tasks }).catch(complain);
}

export const addTask = (task: SavedTask) => keep([...get().tasks, task]);
export const removeTask = (id: string) => keep(get().tasks.filter((task) => task.id !== id));
export const changeTask = (id: string, patch: Partial<SavedTask>) =>
  keep(get().tasks.map((task) => (task.id === id ? { ...task, ...patch } : task)));

/** The hours that a task can wait between two runs on its own. */
export const RHYTHMS = [0, 1, 24, 168] as const;

/** One click: connects if it must, then sends or gets the folder the way it was chosen once. */
export async function runSaved(task: SavedTask, alone = false): Promise<void> {
  const open = get().tabs.find((tab) => tab.session.profile.id === task.profile);
  if (open) {
    if (!alone) set({ active: open.id });
    return move(task, open.id);
  }
  const profile = get().profiles.find((item) => item.id === task.profile);
  if (!profile) return toast('bad', say('taskOrphan'), say('taskOrphanHelp'));
  await connect(profile, {
    at: { local: task.local, remote: task.remote },
    // Nobody may be there to answer a question.
    ...(alone && { quiet: true, behind: true }),
    // The password may be asked in between.
    then: (tab) => void move(task, tab),
  });
}

const move = (task: SavedTask, tab: string) =>
  attempt(async () => {
    const [from, to]: Side[] = task.way === 'upload' ? ['local', 'remote'] : ['remote', 'local'];
    const { entries } = await call<{ entries: Entry[] }>(`${from}.list`, { session: tab, path: task[from] });
    const items = entries
      .filter((entry) => entry.name !== '.rivftp-trash')
      .map((entry) => ({
        path: joinPath(from, task[from], entry.name),
        kind: entry.kind,
        size: entry.size,
        mtime: entry.mtime,
      }));
    if (items.length === 0) return toast('good', say('emptyFolder'), undefined, task[from]);
    let into = task[to];
    if (task.mode === 'dated') {
      into = joinPath(to, into, `${baseName(task[from]) || task.name} ${stamp()}`);
      await call(`${to}.mkdir`, { session: tab, path: into });
    }
    await transfer(tab, task.way, items, into, task.mode === 'dated' ? 'replace' : 'newer');
    changeTask(task.id, { lastRun: Math.floor(Date.now() / 1000) });
  });

/** When each task was last started on its own, so that a server that is off is not asked each minute. */
const tried = new Map<string, number>();
const PATIENCE = 15 * 60;

/** The tasks whose time has come. */
export const due = (tasks: SavedTask[], now: number, attempts: ReadonlyMap<string, number> = tried) =>
  tasks.filter(
    ({ id, every, lastRun }) =>
      every && now - lastRun >= every * 3600 && now - (attempts.get(id) ?? 0) >= PATIENCE,
  );

/** Starts the tasks that have a rhythm. It only works while the app is open, and says so. */
export async function runDue(): Promise<void> {
  const now = Math.floor(Date.now() / 1000);
  for (const task of due(get().tasks, now)) {
    tried.set(task.id, now);
    toast('good', say('taskAlone', { name: task.name }));
    await runSaved(task, true).catch((error) => complain(asEngineError(error)));
  }
}
