
type ModalLayer = { backdrop: HTMLElement; owner?: string };
const openLayers: ModalLayer[] = [];
  const inertElements = new Map<HTMLElement, boolean>();

  function syncBackgroundInert() {
    if (typeof document === 'undefined') return;
    for (const [el, original] of inertElements) {
      el.inert = original;
    }
    inertElements.clear();

    const activeBackdrop = openLayers[openLayers.length - 1]?.backdrop;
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
  return Boolean(backdrop) && openLayers.at(-1)?.backdrop === backdrop;
}

/** Popup ID of the modal layer that currently receives Escape, when one is registered. */
export function topModalOwner(): string | undefined {
  return openLayers.at(-1)?.owner;
}

export function hasOpenModalLayer(): boolean {
  return openLayers.length > 0;
}

/** A dialog stacked above the app-owned overlay closes first; the app keeps its own layer. */
export function resolveEscapeOwner(
  topLayerOwner: string | undefined,
  appOverlayOwner: string | null,
  modalLayerOpen: boolean,
): 'app' | 'modal' {
  if (!modalLayerOpen) return 'app';
  return topLayerOwner !== undefined && topLayerOwner === appOverlayOwner ? 'app' : 'modal';
}

export function registerModal(backdrop: HTMLElement, owner?: string): () => void {
  const layer: ModalLayer = { backdrop, owner };
  openLayers.push(layer);
  syncBackgroundInert();
  return () => {
    const index = openLayers.lastIndexOf(layer);
    if (index >= 0) openLayers.splice(index, 1);
    syncBackgroundInert();
  };
}
