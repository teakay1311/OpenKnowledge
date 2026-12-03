<script lang="ts">
  import { translateUi as localText } from "../../lib/i18n";
  import { settingsStore as localeSettings } from "../../lib/stores/settings.svelte";
  import type { Snippet } from 'svelte';
  import Icon from '../primitives/Icon.svelte';
  import { getMessages } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';

  export type SettingsGroup = 'general' | 'ai' | 'data';

  interface Props {
    activeGroup: SettingsGroup;
    compact?: boolean;
    saveStatus?: 'idle' | 'saving' | 'saved' | 'error';
    saveStatusLabel?: string;
    onSelectGroup?: (group: SettingsGroup) => void;
    children?: Snippet;
  }

  let {
    activeGroup,
    compact = false,
    saveStatus = 'saved',
    saveStatusLabel,
    onSelectGroup,
    children,
  }: Props = $props();

  const m = $derived(getMessages(settingsStore.values['appearance.locale']));
  const isSaveError = $derived(saveStatus === 'error' || saveStatusLabel === m.common.saveError);
  const resolvedSaveLabel = $derived(
    saveStatus === 'error'
      ? m.common.saveError
      : saveStatus === 'saving'
        ? m.common.saving
        : (saveStatusLabel ?? m.common.savedSettings),
  );
  const navItems = $derived<{ id: SettingsGroup; label: string; icon: 'sliders' | 'sparkles' | 'database' }[]>([
    { id: 'general', label: m.settings.groups.general, icon: 'sliders' },
    { id: 'ai', label: m.settings.groups.ai, icon: 'sparkles' },
    { id: 'data', label: m.settings.groups.data, icon: 'database' },
  ]);
</script>

<div class="settings-shell" class:settings-shell--compact={compact} data-testid="settings-shell">
  {#if compact}
    <nav class="settings-shell__topnav" aria-label={m.settings.title}>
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
    <aside class="settings-shell__sidebar" aria-label={localText('Nhóm cài đặt', localeSettings.values['appearance.locale'])}>
      <div class="settings-shell__title">{m.settings.title}</div>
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

    <footer
      class="settings-shell__footer"
      class:settings-shell__footer--error={isSaveError}
      role="status"
      aria-live="polite"
    >
      <Icon name={isSaveError ? 'alert-circle' : 'check'} size={14} />
      <span>{resolvedSaveLabel}</span>
    </footer>
  </div>
</div>

<style>
  .settings-shell {
    display: flex;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    background: var(--bg);
    color: var(--text);
  }

  .settings-shell--compact {
    flex-direction: column;
  }

  .settings-shell__sidebar {
    width: var(--settings-sidebar-width);
    flex-shrink: 0;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
    padding: calc(var(--macos-titlebar-inset) + 20px) 12px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .settings-shell__title {
    padding: 0 10px;
    font-size: var(--text-section-title);
    font-weight: 600;
    color: var(--text);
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
    color: var(--muted);
    font-size: var(--text-body);
    font-weight: 500;
    text-align: left;
    cursor: pointer;
  }

  .settings-nav__item:hover {
    background: var(--hover);
    color: var(--text);
  }

  .settings-nav__item--active {
    background: var(--active);
    color: var(--accent);
    font-weight: 600;
  }

  .settings-shell__topnav {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 16px;
    background: var(--sidebar);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .settings-topnav__item {
    padding: 7px 14px;
    border-radius: var(--radius-sm);
    border: none;
    background: transparent;
    color: var(--muted);
    font-size: var(--text-body);
    font-weight: 500;
    cursor: pointer;
  }

  .settings-topnav__item--active {
    background: var(--active);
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

  .settings-shell__footer--error {
    color: var(--error);
  }
</style>
