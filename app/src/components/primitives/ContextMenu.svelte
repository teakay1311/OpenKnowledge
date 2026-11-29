<script lang="ts">
  import { onMount } from 'svelte';

  export interface MenuOption {
    id: string;
    label: string;
    shortcut?: string;
    destructive?: boolean;
    disabled?: boolean;
    disabledReason?: string;
    separatorBefore?: boolean;
    actionId?: string;
    onSelect: () => void;
  }

  interface Props {
    items: readonly MenuOption[];
    width?: number;
    popId?: string;
    onClose: () => void;
  }

  let { items, width = 240, popId = 'POP-07', onClose }: Props = $props();
  let menuEl: HTMLDivElement | undefined = $state();
  let itemEls: Array<HTMLButtonElement | undefined> = [];
  let focusedIndex = $state(0);
  let flipUp = $state(false);

  function focusItem(idx: number) {
    focusedIndex = idx;
    itemEls[idx]?.focus();
  }

  function moveFocus(step: 1 | -1) {
    if (items.length === 0) return;
    for (let tried = 0; tried < items.length; tried++) {
      const next = (focusedIndex + step * (tried + 1) + items.length * 2) % items.length;
      if (!items[next]?.disabled) {
        focusItem(next);
        return;
      }
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
      return;
    }
    if (e.key === 'Tab') {
      e.preventDefault();
      moveFocus(e.shiftKey ? -1 : 1);
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      moveFocus(1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      moveFocus(-1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const target = items[focusedIndex];
      if (target && !target.disabled) {
        target.onSelect();
        onClose();
      }
    }
  }

  onMount(() => {
    const previousFocused =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const firstEnabled = items.findIndex((it) => !it.disabled);
    if (firstEnabled >= 0) focusedIndex = firstEnabled;
    if (menuEl) {
      const rect = menuEl.getBoundingClientRect();
      if (rect.bottom > window.innerHeight - 8) {
        flipUp = true;
      }
    }
    const handleOutside = (e: MouseEvent) => {
      const target = e.target;
      if (target instanceof Element && target.closest('[aria-haspopup="menu"]')) {
        return;
      }
      if (menuEl && !menuEl.contains(target as Node)) {
        onClose();
      }
    };
    const handleUnfocusedEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented && menuEl && !menuEl.closest('[inert]') &&
          event.target instanceof Node && !menuEl.contains(event.target)) handleKeydown(event);
    };
    window.addEventListener('keydown', handleUnfocusedEscape);
    const raf = requestAnimationFrame(() => {
      window.addEventListener('click', handleOutside);
    });
    if (firstEnabled >= 0 && itemEls[firstEnabled]) {
      itemEls[firstEnabled]?.focus();
    } else {
      menuEl?.focus();
    }
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener('keydown', handleUnfocusedEscape);
      window.removeEventListener('click', handleOutside);
      const active = document.activeElement;
      if (
        previousFocused &&
        document.contains(previousFocused) &&
        (!active || active === document.body || menuEl?.contains(active))
      ) {
        previousFocused.focus();
      }
    };
  });
</script>

<div
  bind:this={menuEl}
  class="k-menu"
  role="menu"
  tabindex="-1"
  data-pop-id={popId}
  style="width: {width}px;{flipUp ? ' transform: translateY(calc(-100% - 40px));' : ''}"
  onkeydown={handleKeydown}
>
  {#each items as item, idx (item.id)}
    {#if item.separatorBefore}
      <div class="k-menu__sep" role="separator"></div>
    {/if}
    <button
      bind:this={itemEls[idx]}
      type="button"
      role="menuitem"
      class="k-menu__item"
      class:k-menu__item--destructive={item.destructive}
      class:k-menu__item--focused={idx === focusedIndex}
      disabled={item.disabled}
      title={item.disabledReason}
      data-action-id={item.actionId}
      onfocus={() => {
        if (!item.disabled) focusedIndex = idx;
      }}
      onclick={() => {
        if (item.disabled) return;
        item.onSelect();
        onClose();
      }}
    >
      <span class="k-menu__label">{item.label}</span>
      {#if item.shortcut}
        <span class="k-menu__shortcut">{item.shortcut}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .k-menu {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    padding: 4px;
    box-shadow: var(--shadow-popover);
    display: flex;
    flex-direction: column;
    outline: none;
    z-index: 60;
  }

  .k-menu__sep {
    height: 1px;
    background: var(--border);
    margin: 4px 6px;
  }

  .k-menu__item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 32px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    font-size: var(--text-body-sm);
    color: var(--text);
    text-align: left;
  }

  .k-menu__item:hover:not(:disabled),
  .k-menu__item--focused:not(:disabled) {
    background: var(--hover);
  }

  .k-menu__item--destructive {
    color: var(--error);
  }

  .k-menu__item:disabled {
    color: var(--disabled-text);
  }

  .k-menu__shortcut {
    font-size: var(--text-micro);
    color: var(--muted);
  }
</style>
