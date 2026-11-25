<script lang="ts">
  import { toastStore, type ToastItem } from '../../lib/stores/toast.svelte';
  import Icon, { type IconName } from './Icon.svelte';

  interface Props {
    previewItems?: readonly ToastItem[];
  }

  let { previewItems }: Props = $props();

  const items = $derived(previewItems ?? toastStore.items);

  function iconFor(variant: ToastItem['variant']): IconName {
    if (variant === 'success') return 'check-circle';
    if (variant === 'warning') return 'alert-triangle';
    if (variant === 'error') return 'alert-circle';
    return 'info';
  }
</script>

{#if items.length > 0}
  <div class="k-toast-host" class:k-toast-host--inline={Boolean(previewItems)} aria-live="polite">
    {#each items as item (item.id)}
      <div
        class="k-toast k-toast--{item.variant}"
        role={item.variant === 'error' ? 'alert' : 'status'}
        onmouseenter={() => !previewItems && toastStore.pause(item.id)}
        onmouseleave={() => !previewItems && toastStore.resume(item.id)}
        onfocusin={() => !previewItems && toastStore.pause(item.id)}
        onfocusout={() => !previewItems && toastStore.resume(item.id)}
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
          aria-label="Đóng thông báo"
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
    position: fixed;
    right: 20px;
    bottom: 20px;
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
    pointer-events: auto;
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
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--accent);
    white-space: nowrap;
    padding: 4px 6px;
  }

  .k-toast__close {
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
