import type { TaskJobItem } from '../types/domain';
import { isTauriRuntime } from '../adapters/tauri-native';
import { IpcCallError } from '../ipc/client';
import { ipcCommands, mapTaskJobViewToTaskJobItem } from '../ipc/commands';
import { toastStore } from './toast.svelte';
import { settingsStore } from './settings.svelte';
import { translateUi } from '../i18n';

function createTasksStore() {
  let jobs = $state<TaskJobItem[]>([]);
  let expanded = $state(false);
  let visible = $state(false);
  let hydrateSeq = 0;

  const activeCount = $derived(
    jobs.filter((j) => j.status === 'running' || j.status === 'queued').length,
  );
  const completedCount = $derived(
    jobs.filter((j) => j.status === 'success' || j.status === 'partial').length,
  );

  function resetAfterGenerationChange() {
    hydrateSeq++;
    jobs = [];
    visible = false;
  }

  async function hydrateFromBackend(openIfActive = false): Promise<void> {
    if (!isTauriRuntime()) return;
    const seq = ++hydrateSeq;
    try {
      const views = await ipcCommands.getTaskSnapshot();
      if (seq !== hydrateSeq) return;
      const mapped = views.map(view => mapTaskJobViewToTaskJobItem(view,settingsStore.values['appearance.locale']));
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

  function reportTaskError(err: unknown, fallback: string) {
    const title = err instanceof IpcCallError ? err.message : translateUi(fallback,settingsStore.values['appearance.locale']);
    toastStore.push({ title, variant: 'error' });
  }

  function cancelJob(id: string) {
    if (isTauriRuntime()) {
      void ipcCommands
        .cancelJob(id)
        .then(() => hydrateFromBackend(false))
        .catch((err) => {
          reportTaskError(err, 'Không thể hủy tác vụ.');
          void hydrateFromBackend(false);
        });
      return;
    }
    jobs = jobs.filter((j) => j.id !== id);
    if (jobs.length === 0) visible = false;
  }

  function retryJob(id: string, expectedJobVersion?: number) {
    if (isTauriRuntime()) {
      const version = expectedJobVersion ?? jobs.find(job => job.id === id)?.jobVersion;
      if (!Number.isSafeInteger(version) || (version ?? 0) < 1) {
        reportTaskError(new IpcCallError({code:'STALE_STATE',message_key:'STALE_STATE',retryable:true}), 'Không thể thử lại tác vụ.');
        void hydrateFromBackend(false);
        return;
      }
      void ipcCommands
        .retryImportJob(id, version!)
        .then(() => hydrateFromBackend(true))
        .catch((err) => {
          reportTaskError(err, 'Không thể thử lại tác vụ.');
          void hydrateFromBackend(false);
        });
    }
  }

  function cancelRemaining() {
    const toCancel = jobs.filter(
      (j) =>
        j.status === 'running' ||
        j.status === 'queued' ||
        j.status === 'waiting_duplicate' ||
        j.status === 'waiting_password',
    );
    if (isTauriRuntime()) {
      void Promise.allSettled(toCancel.map((j) => ipcCommands.cancelJob(j.id))).then((results) => {
        const failed = results.find((r): r is PromiseRejectedResult => r.status === 'rejected');
        if (failed) reportTaskError(failed.reason, 'Không thể hủy một số tác vụ.');
        void hydrateFromBackend(false);
      });
    }
    jobs = jobs.filter((j) => j.status === 'success' || j.status === 'partial' || j.status === 'error');
    if (jobs.length === 0) visible = false;
  }

  function toggleExpanded() {
    expanded = !expanded;
  }

  function hidePanel() {
    // §5.3: hiding/collapsing panel does NOT cancel active jobs
    expanded = false;
  }

  function openPanel() {
    if (jobs.length > 0) {
      visible = true;
      expanded = true;
    }
  }

  function dismissCompleted() {
    const done = jobs.filter(
      (j) =>
        j.status !== 'running' &&
        j.status !== 'queued' &&
        j.status !== 'waiting_duplicate' &&
        j.status !== 'waiting_password',
    );
    if (isTauriRuntime()) {
      void Promise.allSettled(done.map((j) => ipcCommands.hideTaskReceipt(j.id))).then((results) => {
        const failed = results.find((r): r is PromiseRejectedResult => r.status === 'rejected');
        if (failed) reportTaskError(failed.reason, 'Không thể ẩn tác vụ đã xong.');
        void hydrateFromBackend(false);
      });
    }
    jobs = jobs.filter(
      (j) =>
        j.status === 'running' ||
        j.status === 'queued' ||
        j.status === 'waiting_duplicate' ||
        j.status === 'waiting_password',
    );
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
    resetAfterGenerationChange,
    setJobs,
    addJob,
    cancelJob,
    retryJob,
    cancelRemaining,
    toggleExpanded,
    openPanel,
    hidePanel,
    dismissCompleted,
  };
}

export const tasksStore = createTasksStore();
