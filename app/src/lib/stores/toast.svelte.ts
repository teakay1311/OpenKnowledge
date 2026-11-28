export type ToastVariant = 'success' | 'info' | 'warning' | 'error';

export interface ToastItem {
  id: string;
  variant: ToastVariant;
  title: string;
  description?: string;
  actionLabel?: string;
  onAction?: () => void;
  paused?: boolean;
}

const TOAST_DURATION_MS: Record<ToastVariant, number | null> = {
  success: 3000,
  info: 4000,
  warning: 6000,
  error: null, // persistent until dismissed/resolved (§4.3)
};

function createToastStore() {
  let items = $state<ToastItem[]>([]);
  const timers = new Map<string, ReturnType<typeof setTimeout>>();

  function scheduleDismiss(item: ToastItem) {
    const existing = timers.get(item.id);
    if (existing) {
      clearTimeout(existing);
      timers.delete(item.id);
    }
    const duration = TOAST_DURATION_MS[item.variant];
    if (duration === null) return;
    const handle = setTimeout(() => {
      dismiss(item.id);
    }, duration);
    timers.set(item.id, handle);
  }

  function push(toast: Omit<ToastItem, 'id'>): string {
    const id = `toast-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const next: ToastItem = { ...toast, id };
    // §4.3: max 2 simultaneous toasts
    if (items.length >= 2) {
      const oldest = items[0];
      if (oldest) dismiss(oldest.id);
    }
    items = [...items, next];
    scheduleDismiss(next);
    return id;
  }

  function dismiss(id: string) {
    const handle = timers.get(id);
    if (handle) {
      clearTimeout(handle);
      timers.delete(id);
    }
    items = items.filter((item) => item.id !== id);
  }

  function pause(id: string) {
    const handle = timers.get(id);
    if (handle) {
      clearTimeout(handle);
      timers.delete(id);
    }
  }

  function resume(id: string) {
    const found = items.find((item) => item.id === id);
    if (found) scheduleDismiss(found);
  }

  function clearAll() {
    for (const handle of timers.values()) clearTimeout(handle);
    timers.clear();
    items = [];
  }

  return {
    get items() {
      return items;
    },
    push,
    dismiss,
    pause,
    resume,
    clearAll,
  };
}

export const toastStore = createToastStore();
