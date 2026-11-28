<script lang="ts" module>
  const openBackdrops: HTMLElement[] = [];
  const inertElements = new Set<HTMLElement>();

  function syncBackgroundInert() {
    if (typeof document === 'undefined') return;
    for (const el of inertElements) {
      el.inert = false;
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
          sibling.inert = true;
          inertElements.add(sibling);
        }
      }
      current = parent;
    }
  }
</script>

<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import IconButton from './IconButton.svelte';

  interface Props {
    title: string;
    width?: number;
    popId?: string;
    inlinePreview?: boolean;
    closeDisabled?: boolean;
    onClose: () => void;
    children?: Snippet;
    footer?: Snippet;
  }

  let {
    title,
    width = 480,
    popId,
    inlinePreview = false,
    closeDisabled = false,
    onClose,
    children,
    footer,
  }: Props = $props();

  let backdropEl: HTMLDivElement | undefined = $state();
  let dialogEl: HTMLDivElement | undefined = $state();

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !closeDisabled) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
      return;
    }
    if (e.key === 'Tab' && dialogEl) {
      const focusables = dialogEl.querySelectorAll<HTMLElement>(
        'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
      );
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (e.shiftKey && (document.activeElement === first || document.activeElement === dialogEl)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }

  onMount(() => {
    if (inlinePreview) return;
    const onWindowEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing || event.defaultPrevented || openBackdrops[openBackdrops.length - 1] !== backdropEl) return;
      event.preventDefault(); event.stopImmediatePropagation();
      if (!closeDisabled) onClose();
    };
    window.addEventListener('keydown', onWindowEscape, true);
    const previousFocused =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (backdropEl) {
      openBackdrops.push(backdropEl);
      syncBackgroundInert();
    }
    const firstInput = dialogEl?.querySelector<HTMLElement>(
      'input:not([disabled]), textarea:not([disabled])',
    );
    if (firstInput) {
      firstInput.focus();
    } else {
      dialogEl?.focus();
    }
    return () => {
      window.removeEventListener('keydown', onWindowEscape, true);
      if (backdropEl) {
        const idx = openBackdrops.lastIndexOf(backdropEl);
        if (idx >= 0) openBackdrops.splice(idx, 1);
        syncBackgroundInert();
      }
      if (previousFocused?.isConnected) {
        previousFocused.focus();
      }
    };
  });
</script>

{#if inlinePreview}
  <div
    bind:this={dialogEl}
    class="k-dialog k-dialog--inline"
    role="dialog"
    aria-modal="true"
    aria-label={title}
    tabindex="-1"
    data-pop-id={popId}
    style="width: min({width}px, 100%)"
  >
    <div class="k-dialog__header">
      <h2 class="k-dialog__title">{title}</h2>
      <IconButton
        icon="x"
        ariaLabel="Đóng"
        disabled={closeDisabled}
        actionId={popId ? `${popId}.close` : undefined}
        onclick={onClose}
      />
    </div>
    <div class="k-dialog__body">
      {@render children?.()}
    </div>
    {#if footer}
      <div class="k-dialog__footer">
        {@render footer()}
      </div>
    {/if}
  </div>
{:else}
  <div
    bind:this={backdropEl}
    class="k-dialog-backdrop"
    role="presentation"
    onmousedown={(e) => {
      if (e.target === e.currentTarget && !closeDisabled) onClose();
    }}
  >
    <div
      bind:this={dialogEl}
      class="k-dialog"
      role="dialog"
      aria-modal="true"
      aria-label={title}
      tabindex="-1"
      data-pop-id={popId}
      data-close-disabled={closeDisabled}
      style="width: min({width}px, calc(100vw - 32px))"
      onkeydown={handleKeydown}
    >
      <div class="k-dialog__header">
        <h2 class="k-dialog__title">{title}</h2>
        <IconButton
          icon="x"
          ariaLabel="Đóng"
          disabled={closeDisabled}
          actionId={popId ? `${popId}.close` : undefined}
          onclick={onClose}
        />
      </div>
      <div class="k-dialog__body">
        {@render children?.()}
      </div>
      {#if footer}
        <div class="k-dialog__footer">
          {@render footer()}
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .k-dialog-backdrop {
    position: fixed;
    inset: 0;
    background: var(--overlay);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    z-index: 100;
  }

  .k-dialog {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-dialog);
    box-shadow: var(--shadow-modal);
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 24px);
    overflow: hidden;
  }

  .k-dialog:focus {
    outline: none;
  }

  .k-dialog--inline {
    box-shadow: none;
    max-height: 100vh;
  }

  .k-dialog__header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 46px;
    padding: 12px 16px 10px 20px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .k-dialog__title {
    font-size: var(--text-section-title);
    font-weight: 600;
    line-height: 1.3;
    color: var(--text);
  }

  .k-dialog__body {
    padding: 12px 20px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    min-height: 0;
  }

  .k-dialog__footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 8px;
    min-height: 48px;
    padding: 10px 20px 12px;
    border-top: 1px solid var(--border);
    flex-shrink: 0;
  }

  .k-dialog__footer :global(button) {
    white-space: nowrap;
  }
</style>
