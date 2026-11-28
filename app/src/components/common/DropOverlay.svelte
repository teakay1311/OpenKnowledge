<script lang="ts">
  import { settingsStore } from '../../lib/stores/settings.svelte';

  interface Props {
    visible: boolean;
    contentInset?: boolean;
    sidebarCollapsed?: boolean;
  }

  let { visible, contentInset = false, sidebarCollapsed = false }: Props = $props();
  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
</script>

{#if visible}
  <div
    class="drop-overlay"
    class:drop-overlay--content={contentInset}
    class:drop-overlay--collapsed={contentInset && sidebarCollapsed}
    data-ui-id="UI-003"
    data-state="drop"
    role="region"
    aria-label={isEn ? 'Document drop zone' : 'Vùng thả tài liệu'}
  >
    <div class="drop-overlay__box">
      <h2 class="drop-overlay__title">{isEn ? 'Drop documents here' : 'Thả tài liệu tại đây'}</h2>
      <p class="drop-overlay__desc">PDF · DOCX · Markdown · JSON · TXT</p>
    </div>
  </div>
{/if}

<style>
  .drop-overlay {
    position: fixed;
    inset: 0;
    background: color-mix(in srgb, var(--bg) 92%, transparent);
    display: flex;
    align-items: stretch;
    justify-content: stretch;
    padding: 16px;
    z-index: 95;
  }

  .drop-overlay--content {
    left: var(--sidebar-width);
    top: var(--header-height);
  }

  .drop-overlay--collapsed {
    left: var(--sidebar-collapsed-width);
  }

  .drop-overlay__box {
    flex: 1;
    width: 100%;
    height: 100%;
    padding: 32px;
    background: var(--bg);
    border: 1.5px solid var(--accent);
    border-radius: var(--radius-dialog);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
  }

  .drop-overlay__title {
    margin: 0;
    font-size: var(--text-settings-title);
    font-weight: 600;
    color: var(--text);
  }

  .drop-overlay__desc {
    margin: 0;
    font-size: var(--text-body);
    color: var(--muted);
  }
</style>
