<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '../primitives/Icon.svelte';

  export type SettingsGroup = 'general' | 'ai' | 'data';

  interface Props {
    activeGroup: SettingsGroup;
    compact?: boolean;
    saveStatusLabel?: string;
    onSelectGroup?: (group: SettingsGroup) => void;
    children?: Snippet;
  }

  let {
    activeGroup,
    compact = false,
    saveStatusLabel = 'Đã lưu cài đặt',
    onSelectGroup,
    children,
  }: Props = $props();

  const navItems: { id: SettingsGroup; label: string; icon: 'sliders' | 'sparkles' | 'database' }[] = [
    { id: 'general', label: 'Chung', icon: 'sliders' },
    { id: 'ai', label: 'AI Offline', icon: 'sparkles' },
    { id: 'data', label: 'Dữ liệu', icon: 'database' },
  ];
</script>

<div class="settings-shell" class:settings-shell--compact={compact} data-testid="settings-shell">
  {#if compact}
    <nav class="settings-shell__topnav" aria-label="Nhóm cài đặt">
      {#each navItems as item}
        <button
          type="button"
          class="settings-topnav__item"
          class:settings-topnav__item--active={activeGroup === item.id}
          aria-current={activeGroup === item.id ? 'page' : undefined}
          onclick={() => onSelectGroup?.(item.id)}
        >
          {item.label}
        </button>
      {/each}
    </nav>
  {:else}
    <aside class="settings-shell__sidebar" aria-label="Nhóm cài đặt">
      <div class="settings-shell__title">Cài đặt</div>
      <nav class="settings-shell__nav">
        {#each navItems as item}
          <button
            type="button"
            class="settings-nav__item"
            class:settings-nav__item--active={activeGroup === item.id}
            aria-current={activeGroup === item.id ? 'page' : undefined}
            onclick={() => onSelectGroup?.(item.id)}
          >
            <Icon name={item.icon} size={16} />
            <span>{item.label}</span>
          </button>
        {/each}
      </nav>
    </aside>
  {/if}

  <div class="settings-shell__main">
    <div class="settings-shell__scroll">
      <div class="settings-shell__content">
        {@render children?.()}
      </div>
    </div>

    <footer class="settings-shell__footer" role="status" aria-live="polite">
      <Icon name="check" size={14} />
      <span>{saveStatusLabel}</span>
    </footer>
  </div>
</div>

<style>
  .settings-shell {
    display: flex;
    width: 100%;
    height: 100%;
    min-height: 100vh;
    background: var(--bg-main);
    color: var(--text-primary);
  }

  .settings-shell--compact {
    flex-direction: column;
  }

  .settings-shell__sidebar {
    width: var(--settings-sidebar-width);
    flex-shrink: 0;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    padding: 20px 12px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .settings-shell__title {
    padding: 0 10px;
    font-size: var(--font-h2);
    font-weight: 600;
    color: var(--text-primary);
  }

  .settings-shell__nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .settings-nav__item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--font-body);
    font-weight: 500;
    text-align: left;
    cursor: pointer;
  }

  .settings-nav__item:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .settings-nav__item--active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .settings-shell__topnav {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 16px;
    background: var(--bg-sidebar);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .settings-topnav__item {
    padding: 7px 14px;
    border-radius: var(--radius-sm);
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--font-body);
    font-weight: 500;
    cursor: pointer;
  }

  .settings-topnav__item--active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .settings-shell__main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .settings-shell__scroll {
    flex: 1;
    overflow-y: auto;
    padding: 24px 28px 32px;
  }

  .settings-shell--compact .settings-shell__scroll {
    padding: 18px 16px 24px;
  }

  .settings-shell__content {
    max-width: 640px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .settings-shell__footer {
    height: 44px;
    flex-shrink: 0;
    border-top: 1px solid var(--border);
    background: var(--surface);
    padding: 0 24px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--success);
  }
</style>
