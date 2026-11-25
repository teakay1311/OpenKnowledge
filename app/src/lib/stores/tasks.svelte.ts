import type { TaskJobItem } from '../types/domain';
import { isTauriRuntime } from '../adapters/tauri-native';
import { ipcCommands, mapTaskJobViewToTaskJobItem } from '../ipc/commands';

function createTasksStore() {
  let jobs = $state<TaskJobItem[]>([]);
  let expanded = $state(false);
  let visible = $state(false);

  const activeCount = $derived(
    jobs.filter((j) => j.status === 'running' || j.status === 'queued').length,
  );
  const completedCount = $derived(
    jobs.filter((j) => j.status === 'success' || j.status === 'partial').length,
  );

  async function hydrateFromBackend(openIfActive = false): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const views = await ipcCommands.getTaskSnapshot();
      const mapped = views.map(mapTaskJobViewToTaskJobItem);
      jobs = mapped;
      visible = mapped.length > 0;
      if (openIfActive && mapped.some((j) => j.status === 'running' || j.status === 'queued')) {
        expanded = true;
      }
    } catch {
      // non-fatal
    }
  }

  function setJobs(next: TaskJobItem[], openPanel = true) {
    jobs = next;
    visible = next.length > 0;
    if (openPanel && next.length > 0) {
      expanded = true;
    }
  }

  function addJob(job: TaskJobItem) {
    jobs = [job, ...jobs];
    visible = true;
    expanded = true;
  }

  function cancelJob(id: string) {
    if (isTauriRuntime()) {
      void ipcCommands.cancelJob(id).then(() => hydrateFromBackend(false)).catch(() => {});
    }
    jobs = jobs.filter((j) => j.id !== id);
    if (jobs.length === 0) visible = false;
  }

  function cancelRemaining() {
    const toCancel = jobs.filter((j) => j.status === 'running' || j.status === 'queued');
    if (isTauriRuntime()) {
      void Promise.allSettled(toCancel.map((j) => ipcCommands.cancelJob(j.id))).then(() =>
        hydrateFromBackend(false),
      );
    }
    jobs = jobs.filter((j) => j.status === 'success' || j.status === 'partial');
    if (jobs.length === 0) visible = false;
  }

  function toggleExpanded() {
    expanded = !expanded;
  }

  function hidePanel() {
    // §5.3: hiding/collapsing panel does NOT cancel active jobs
    expanded = false;
  }

  function dismissCompleted() {
    const done = jobs.filter((j) => j.status !== 'running' && j.status !== 'queued');
    if (isTauriRuntime()) {
      void Promise.allSettled(done.map((j) => ipcCommands.hideTaskReceipt(j.id))).then(() =>
        hydrateFromBackend(false),
      );
    }
    jobs = jobs.filter((j) => j.status === 'running' || j.status === 'queued');
    if (jobs.length === 0) visible = false;
  }

  return {
    get jobs() {
      return jobs;
    },
    get expanded() {
      return expanded;
    },
    get visible() {
      return visible;
    },
    get activeCount() {
      return activeCount;
    },
    get completedCount() {
      return completedCount;
    },
    hydrateFromBackend,
    setJobs,
    addJob,
    cancelJob,
    cancelRemaining,
    toggleExpanded,
    hidePanel,
    dismissCompleted,
  };
}

export const tasksStore = createTasksStore();
