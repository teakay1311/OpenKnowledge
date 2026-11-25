/** Single-modal coordinator with focus return (§4.2, §12.5) */

export type ModalId =
  | 'POP-01'
  | 'POP-02'
  | 'POP-03'
  | 'POP-04'
  | 'POP-05'
  | 'POP-06'
  | 'POP-07'
  | 'POP-08'
  | 'POP-09'
  | 'POP-10'
  | 'POP-11'
  | 'POP-12'
  | 'POP-13'
  | 'POP-14'
  | 'POP-15'
  | 'POP-16'
  | 'POP-17'
  | 'POP-18'
  | 'POP-19'
  | 'POP-20'
  | 'POP-22'
  | 'POP-23'
  | 'POP-24'
  | 'POP-25'
  | 'POP-26'
  | 'POP-27'
  | 'POP-28'
  | 'POP-29'
  | 'POP-30'
  | 'POP-31'
  | 'POP-32'
  | 'POP-35'
  | 'POP-36'
  | 'POP-37'
  | 'POP-41'
  | 'POP-42'
  | 'POP-43';

export interface ActiveModal {
  id: ModalId;
  props?: Record<string, unknown>;
}

function createModalStore() {
  let active = $state<ActiveModal | null>(null);
  let returnFocusEl: HTMLElement | null = null;

  function open(id: ModalId, props?: Record<string, unknown>) {
    if (typeof document !== 'undefined' && document.activeElement instanceof HTMLElement) {
      returnFocusEl = document.activeElement;
    }
    // §4.2: strictly one custom modal at a time
    active = { id, props };
  }

  function close() {
    active = null;
    const target = returnFocusEl;
    returnFocusEl = null;
    if (target && typeof target.focus === 'function') {
      queueMicrotask(() => target.focus());
    }
  }

  return {
    get active() {
      return active;
    },
    open,
    close,
  };
}

export const modalStore = createModalStore();
