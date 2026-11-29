<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import { toastStore, type ToastItem } from '../../lib/stores/toast.svelte';
  import Icon, { type IconName } from './Icon.svelte';

  interface Props {
    previewItems?: readonly ToastItem[];
    avoidRegion?: HTMLElement;
  }

  let { previewItems, avoidRegion }: Props = $props();

  const items = $derived(previewItems ?? toastStore.items);
  let host = $state<HTMLDivElement>();

  $effect(() => {
    if (!host || previewItems) return;
    const liveHost: HTMLDivElement = host;
    const region = avoidRegion;

    let pointer: { x: number; y: number } | null = null;
    const paused = new Set<string>();
    const listeners = new AbortController();
    const options = { passive: true, signal: listeners.signal };

    function syncPause() {
      if (listeners.signal.aborted || !liveHost.isConnected) return;
      const next = new Set<string>();
      for (const toast of liveHost.querySelectorAll<HTMLElement>('[data-toast-id]')) {
        const id = toast.dataset.toastId!;
        const { left, right, top, bottom } = toast.getBoundingClientRect();
        const hovered = pointer && pointer.x >= left && pointer.x < right && pointer.y >= top && pointer.y < bottom;
        if (hovered || toast.contains(document.activeElement)) {
          next.add(id);
          if (!paused.has(id)) toastStore.pause(id);
        } else if (paused.has(id)) {
          toastStore.resume(id);
        }
      }
      paused.clear();
      for (const id of next) paused.add(id);
    }

    function syncLayout() {
      if (region?.isConnected) {
        const toolbar = region.getBoundingClientRect();
        const hostTop = liveHost.getBoundingClientRect().top;
        const defaultTop = parseFloat(getComputedStyle(liveHost).getPropertyValue('--toast-top'));
        const offset = hostTop - defaultTop;
        // Compare at the normal position so a moved stack can return when it clears the toolbar.
        const overlaps = [...liveHost.querySelectorAll('button')].some(button => {
          const rect = button.getBoundingClientRect();
          return rect.left < toolbar.right && rect.right > toolbar.left &&
            rect.top - offset < toolbar.bottom && rect.bottom - offset > toolbar.top;
        });
        liveHost.style.setProperty('--toast-avoid-top', overlaps ? `${toolbar.bottom + 8}px` : '');
      }
      syncPause();
    }

    function trackPointer(event: PointerEvent) {
      if (event.pointerType === 'touch') return;
      pointer = { x: event.clientX, y: event.clientY };
      syncPause();
    }
    function clearPointer() {
      pointer = null;
      syncPause();
    }
    function leaveWindow(event: PointerEvent) {
      if (!event.relatedTarget) clearPointer();
    }
    function syncAfterFocus() {
      queueMicrotask(syncPause);
    }

    // The toast body is transparent to hit-testing, so observe hover without taking the click.
    const children = new MutationObserver(syncLayout);
    children.observe(liveHost, { childList: true });
    const size = new ResizeObserver(syncLayout);
    size.observe(liveHost);
    if (region) size.observe(region);
    window.addEventListener('pointermove', trackPointer, options);
    window.addEventListener('pointerout', leaveWindow, options);
    window.addEventListener('blur', clearPointer, options);
    window.addEventListener('resize', syncLayout, options);
    liveHost.addEventListener('focusin', syncPause, options);
    liveHost.addEventListener('focusout', syncAfterFocus, options);
    syncLayout();

    return () => {
      listeners.abort();
      children.disconnect();
      size.disconnect();
      liveHost.style.removeProperty('--toast-avoid-top');
      for (const id of paused) toastStore.resume(id);
      paused.clear();
    };
  });

  function iconFor(variant: ToastItem['variant']): IconName {
    if (variant === 'success') return 'check-circle';
    if (variant === 'warning') return 'alert-triangle';
    if (variant === 'error') return 'alert-circle';
    return 'info';
  }
</script>

{#if items.length > 0}
  <div bind:this={host} class="k-toast-host" class:k-toast-host--inline={Boolean(previewItems)} aria-live="polite">
    {#each items as item (item.id)}
      <div
        class="k-toast k-toast--{item.variant}"
        data-toast-id={item.id}
        role={item.variant === 'error' ? 'alert' : 'status'}
      >
        <span class="k-toast__icon">
          <Icon name={iconFor(item.variant)} size={18} />
        </span>
        <div class="k-toast__content">
          <p class="k-toast__title">{item.title}</p>
          {#if item.description}
            <p class="k-toast__desc">{item.description}</p>
          {/if}
        </div>
        {#if item.actionLabel && item.onAction}
          <button type="button" class="k-toast__action" onclick={item.onAction}>
            {item.actionLabel}
          </button>
        {/if}
        <button
          type="button"
          class="k-toast__close"
          aria-label={t("Đóng thông báo")}
          onclick={() => !previewItems && toastStore.dismiss(item.id)}
        >
          <Icon name="x" size={14} />
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .k-toast-host {
    --toast-top: 64px;
    --toast-avoid-top: 0px;
    position: fixed;
    right: 20px;
    top: max(var(--toast-top), var(--toast-avoid-top));
    display: flex;
    flex-direction: column;
    gap: 10px;
    z-index: 120;
    pointer-events: none;
  }

  .k-toast-host--inline {
    position: static;
    pointer-events: auto;
  }

  .k-toast {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    width: min(320px, calc(100vw - 32px));
    min-height: 56px;
    padding: 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    box-shadow: var(--shadow-popover);
  }

  .k-toast--success .k-toast__icon {
    color: var(--success);
  }
  .k-toast--info .k-toast__icon {
    color: var(--info);
  }
  .k-toast--warning .k-toast__icon {
    color: var(--warning);
  }
  .k-toast--error {
    border-color: var(--error);
    background: var(--error-soft);
  }
  .k-toast--error .k-toast__icon {
    color: var(--error);
  }

  .k-toast__content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .k-toast__title {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--text);
  }

  .k-toast__desc {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .k-toast__action {
    pointer-events: auto;
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--accent);
    white-space: nowrap;
    padding: 4px 6px;
  }

  .k-toast__close {
    pointer-events: auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    color: var(--muted);
    border-radius: 4px;
  }

  .k-toast__close:hover {
    background: var(--hover);
    color: var(--text);
  }
</style>
