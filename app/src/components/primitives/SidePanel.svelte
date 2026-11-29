<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import { onMount, type Snippet } from 'svelte';
  import IconButton from './IconButton.svelte';

  interface Props {
    title: string;
    subtitle?: string;
    width?: number;
    uiId?: string;
    onClose: () => void;
    children?: Snippet;
    footer?: Snippet;
  }

  let { title, subtitle, width = 360, uiId, onClose, children, footer }: Props = $props();

  onMount(() => {
    const handleKeydown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !e.defaultPrevented) {
        if (document.querySelector('[role="dialog"]')) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeydown);
    return () => window.removeEventListener('keydown', handleKeydown);
  });
</script>

<aside
  class="k-panel"
  aria-label={title}
  data-ui-id={uiId}
  style="width: min({width}px, 100%)"
>
  <div class="k-panel__header">
    <div class="k-panel__titles">
      <h2 class="k-panel__title">{title}</h2>
      {#if subtitle}
        <p class="k-panel__sub">{subtitle}</p>
      {/if}
    </div>
    <IconButton
      icon="x"
      ariaLabel={t("Đóng")}
      actionId={uiId ? `${uiId}.close` : undefined}
      onclick={onClose}
    />
  </div>
  <div class="k-panel__body">
    {@render children?.()}
  </div>
  {#if footer}
    <div class="k-panel__footer">
      {@render footer()}
    </div>
  {/if}
</aside>

<style>
  .k-panel {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    box-shadow: var(--shadow-popover);
    display: flex;
    flex-direction: column;
    max-height: 100%;
    overflow: hidden;
  }

  .k-panel__header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 14px 16px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .k-panel__titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .k-panel__title {
    font-size: var(--text-card-title);
    font-weight: 600;
    color: var(--text);
  }

  .k-panel__sub {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .k-panel__body {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    min-height: 0;
  }

  .k-panel__footer {
    padding: 12px 16px;
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    flex-shrink: 0;
  }
</style>
