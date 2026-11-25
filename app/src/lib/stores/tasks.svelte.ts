import type { TaskJobItem } from '../types/domain';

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
    jobs = jobs.filter((j) => j.id !== id);
    if (jobs.length === 0) visible = false;
  }

  function cancelRemaining() {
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
