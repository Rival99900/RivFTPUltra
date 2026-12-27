import { attempt, complain, connect, say, toast, transfer } from './actions';
import { call } from './engine';
import { baseName, joinPath, stamp } from './format';
import { get, set } from './store';
import type { Entry, SavedTask, Side } from './types';

function keep(tasks: SavedTask[]): void {
  set({ tasks });
  void call('memo.save', { name: 'tasks', value: tasks }).catch(complain);
}

export const addTask = (task: SavedTask) => keep([...get().tasks, task]);
export const removeTask = (id: string) => keep(get().tasks.filter((task) => task.id !== id));

/** One click: connects if it must, then sends or gets the folder the way it was chosen once. */
export async function runSaved(task: SavedTask): Promise<void> {
  const open = get().tabs.find((tab) => tab.session.profile.id === task.profile);
  if (open) {
    set({ active: open.id });
    return move(task, open.id);
  }
  const profile = get().profiles.find((item) => item.id === task.profile);
  if (!profile) return toast('bad', say('taskOrphan'), say('taskOrphanHelp'));
  await connect(profile, {
    at: { local: task.local, remote: task.remote },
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
    const lastRun = Math.floor(Date.now() / 1000);
    keep(get().tasks.map((item) => (item.id === task.id ? { ...item, lastRun } : item)));
  });
