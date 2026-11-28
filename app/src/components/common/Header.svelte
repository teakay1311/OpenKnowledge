<script lang="ts">
  import type { Snippet } from 'svelte';
  import IconButton from '../primitives/IconButton.svelte';
  import { getMessages } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';

  interface Props {
    title: string;
    onToggleSidebar: () => void;
    actions?: Snippet;
  }

  let { title, onToggleSidebar, actions }: Props = $props();
  const m = $derived(getMessages(settingsStore.values['appearance.locale']));
</script>

<header class="k-header" data-tauri-drag-region>
  <div class="k-header__left">
    <IconButton
      icon="panel-left"
      ariaLabel={m.nav.toggleSidebar}
      title={`${m.nav.toggleSidebar} (⌘B)`}
      actionId="UI-001.toggle-sidebar"
      onclick={onToggleSidebar}
    />
    <span class="k-header__title">{title}</span>
  </div>
  <div class="k-header__right">
    {@render actions?.()}
  </div>
</header>

<style>
  .k-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: var(--header-height);
    padding: 8px 24px 8px 16px;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
    flex-shrink: 0;
  }

  .k-header__left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .k-header__title {
    font-size: var(--text-body-sm);
    font-weight: 400;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .k-header__right {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }
</style>
