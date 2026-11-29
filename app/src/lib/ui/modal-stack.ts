
const openBackdrops: HTMLElement[] = [];
  const inertElements = new Map<HTMLElement, boolean>();

  function syncBackgroundInert() {
    if (typeof document === 'undefined') return;
    for (const [el, original] of inertElements) {
      el.inert = original;
    }
    inertElements.clear();

    const activeBackdrop = openBackdrops[openBackdrops.length - 1];
    if (!activeBackdrop) return;

    let current: HTMLElement | null = activeBackdrop;
    while (current && current !== document.body) {
      const parent: HTMLElement | null = current.parentElement;
      if (!parent) break;
      for (const sibling of parent.children) {
        if (
          sibling instanceof HTMLElement &&
          sibling !== current &&
          !sibling.classList.contains('k-toast-host')
        ) {
          inertElements.set(sibling, sibling.inert);
          sibling.inert = true;
        }
      }
      current = parent;
    }
  }

export function isTopModal(backdrop: HTMLElement | undefined): boolean {
  return Boolean(backdrop) && openBackdrops.at(-1) === backdrop;
}

export function registerModal(backdrop: HTMLElement): () => void {
  openBackdrops.push(backdrop);
  syncBackgroundInert();
  return () => {
    const index = openBackdrops.lastIndexOf(backdrop);
    if (index >= 0) openBackdrops.splice(index, 1);
    syncBackgroundInert();
  };
}
