<script lang="ts">
  import { translateUi as localText } from "../../lib/i18n";
  import { settingsStore as localeSettings } from "../../lib/stores/settings.svelte";
  import Icon, { type IconName } from '../primitives/Icon.svelte';
  import Tooltip from '../primitives/Tooltip.svelte';
  import { getMessages } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import type { MainTab } from '../../lib/stores/layout';

  interface Props {
    activeTab: MainTab;
    collapsed?: boolean;
    overlay?: boolean;
    onSelectTab: (tab: MainTab) => void;
    onOpenSearch: () => void;
    onOpenSettings: () => void;
    onCloseOverlay?: () => void;
  }

  let {
    activeTab,
    collapsed = false,
    overlay = false,
    onSelectTab,
    onOpenSearch,
    onOpenSettings,
    onCloseOverlay,
  }: Props = $props();

  const m = $derived(getMessages(settingsStore.values['appearance.locale']));
  const NAV_ITEMS = $derived<{ id: MainTab; label: string; icon: IconName; shortcut: string; actionId: string }[]>([
    { id: 'dashboard', label: m.nav.dashboard, icon: 'home', shortcut: '⌘1', actionId: 'UI-001.nav-dashboard' },
    { id: 'library', label: m.nav.library, icon: 'folder', shortcut: '⌘2', actionId: 'UI-001.nav-library' },
    { id: 'learning', label: m.nav.learning, icon: 'book-open', shortcut: '⌘3', actionId: 'UI-001.nav-learning' },
  ]);
</script>

<aside
  class="k-sidebar"
  class:k-sidebar--collapsed={collapsed && !overlay}
  class:k-sidebar--overlay={overlay}
  aria-label={localText('Điều hướng chính', localeSettings.values['appearance.locale'])}
  data-ui-id="UI-001"
>
  <div class="k-sidebar__top" data-tauri-drag-region>
    <div class="k-brand">
      <span class="k-brand__logo" aria-hidden="true">
        <Icon name="book-open" size={18} />
      </span>
      {#if !collapsed || overlay}
        <span class="k-brand__name">Knowledge</span>
      {/if}
    </div>
    {#if overlay && onCloseOverlay}
      <button type="button" class="k-overlay-close" aria-label={localText('Đóng thanh bên', localeSettings.values['appearance.locale'])} onclick={onCloseOverlay}>
        <Icon name="x" size={16} />
      </button>
    {/if}
  </div>

  <div class="k-sidebar__search-wrap">
    {#if collapsed && !overlay}
      <Tooltip text={m.nav.search} shortcut="⌘K">
        <button
          type="button"
          class="k-search-trigger k-search-trigger--icon"
          aria-label={localText('Tìm kiếm toàn ứng dụng', localeSettings.values['appearance.locale'])}
          data-action-id="UI-001.search"
          onclick={onOpenSearch}
        >
          <Icon name="search" size={16} />
        </button>
      </Tooltip>
    {:else}
      <button
        type="button"
        class="k-search-trigger"
        data-action-id="UI-001.search"
        onclick={onOpenSearch}
      >
        <Icon name="search" size={16} />
        <span class="k-search-trigger__label">{m.nav.search}</span>
        <span class="k-search-trigger__key">⌘ K</span>
      </button>
    {/if}
  </div>

  <nav class="k-sidebar__nav" aria-label={localText('Mục chính', localeSettings.values['appearance.locale'])}>
    {#each NAV_ITEMS as item (item.id)}
      {#if collapsed && !overlay}
        <Tooltip text={item.label} shortcut={item.shortcut}>
          <button
            type="button"
            class="k-nav-item k-nav-item--icon"
            class:k-nav-item--active={activeTab === item.id}
            aria-label={item.label}
            aria-current={activeTab === item.id ? 'page' : undefined}
            data-action-id={item.actionId}
            onclick={() => onSelectTab(item.id)}
          >
            <Icon name={item.icon} size={18} />
          </button>
        </Tooltip>
      {:else}
        <button
          type="button"
          class="k-nav-item"
          class:k-nav-item--active={activeTab === item.id}
          aria-current={activeTab === item.id ? 'page' : undefined}
          data-action-id={item.actionId}
          onclick={() => onSelectTab(item.id)}
        >
          <Icon name={item.icon} size={18} />
          <span class="k-nav-item__label">{item.label}</span>
        </button>
      {/if}
    {/each}
  </nav>

  <div class="k-sidebar__bottom">
    <hr class="k-divider" />
    {#if collapsed && !overlay}
      <Tooltip text={m.nav.settings} shortcut="⌘,">
        <button
          type="button"
          class="k-nav-item k-nav-item--icon"
          aria-label={m.nav.settings}
          data-action-id="UI-035.open"
          onclick={onOpenSettings}
        >
          <Icon name="settings" size={18} />
        </button>
      </Tooltip>
    {:else}
      <button
        type="button"
        class="k-nav-item"
        data-action-id="UI-035.open"
        onclick={onOpenSettings}
      >
        <Icon name="settings" size={18} />
        <span class="k-nav-item__label">{m.nav.settings}</span>
      </button>
    {/if}
  </div>
</aside>

<style>
  .k-sidebar {
    width: var(--sidebar-width);
    height: 100%;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    padding: calc(var(--macos-titlebar-inset) + 18px) 12px 14px;
    gap: 14px;
    flex-shrink: 0;
    transition: width var(--dur-sidebar) var(--ease-standard);
  }

  .k-sidebar--collapsed {
    width: var(--sidebar-collapsed-width);
    padding-left: 10px;
    padding-right: 10px;
    align-items: center;
  }

  .k-sidebar--overlay {
    position: fixed;
    inset: 0 auto 0 0;
    z-index: 80;
    box-shadow: var(--shadow-modal);
  }

  .k-sidebar__top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 8px;
    min-height: 36px;
  }

  .k-sidebar--collapsed .k-sidebar__top {
    padding: 0;
    justify-content: center;
  }

  .k-brand {
    display: inline-flex;
    align-items: center;
    gap: 12px;
  }

  .k-brand__logo {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--on-accent);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .k-brand__name {
    font-size: calc(18px * var(--ui-scale));
    font-weight: 600;
    color: var(--text);
    letter-spacing: -0.01em;
  }

  .k-overlay-close {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
  }

  .k-sidebar__search-wrap {
    width: 100%;
  }

  .k-search-trigger {
    width: 100%;
    height: calc(36px * var(--ui-scale));
    padding: 0 12px;
    border-radius: var(--radius-button);
    background: var(--track);
    color: var(--muted);
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-body-sm);
    transition: background-color var(--dur-hover) var(--ease-standard);
  }

  .k-search-trigger:hover {
    background: var(--pressed);
    color: var(--text);
  }

  .k-search-trigger--icon {
    width: 40px;
    padding: 0;
    justify-content: center;
  }

  .k-search-trigger__label {
    flex: 1;
    text-align: left;
  }

  .k-search-trigger__key {
    font-size: var(--text-micro);
    color: var(--muted);
  }

  .k-sidebar__nav {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    flex: 1;
  }

  .k-nav-item {
    width: 100%;
    height: calc(36px * var(--ui-scale));
    padding: 0 12px;
    border-radius: var(--radius-button);
    display: flex;
    align-items: center;
    gap: 11px;
    color: var(--text);
    font-size: var(--text-body);
    font-weight: 400;
    transition:
      background-color var(--dur-hover) var(--ease-standard),
      color var(--dur-hover) var(--ease-standard);
  }

  .k-nav-item :global(svg) {
    color: var(--muted);
    flex-shrink: 0;
  }

  .k-nav-item:hover:not(.k-nav-item--active) {
    background: var(--hover);
  }

  .k-nav-item--active {
    background: var(--active);
    color: var(--accent);
    font-weight: 600;
  }

  .k-nav-item--active :global(svg) {
    color: var(--accent);
  }

  .k-nav-item--icon {
    width: 40px;
    padding: 0;
    justify-content: center;
  }

  .k-sidebar__bottom {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 100%;
    margin-top: auto;
  }
</style>
