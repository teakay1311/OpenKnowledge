<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte';

  interface Props {
    icon: IconName;
    ariaLabel: string;
    title?: string;
    size?: 16 | 18 | 20;
    disabled?: boolean;
    active?: boolean;
    ariaHaspopup?: 'menu' | 'listbox' | 'dialog' | boolean;
    ariaExpanded?: boolean;
    actionId?: string;
    entityId?: string;
    class?: string;
    onclick?: (e: MouseEvent) => void;
  }

  let {
    icon,
    ariaLabel,
    title,
    size = 18,
    disabled = false,
    active = false,
    ariaHaspopup,
    ariaExpanded,
    actionId,
    entityId,
    class: className = '',
    onclick,
  }: Props = $props();
</script>

<button
  type="button"
  class="k-icon-btn {active ? 'k-icon-btn--active' : ''} {className}"
  aria-label={ariaLabel}
  aria-pressed={active || undefined}
  aria-haspopup={ariaHaspopup}
  aria-expanded={ariaExpanded}
  title={title ?? ariaLabel}
  {disabled}
  data-action-id={actionId}
  data-entity-id={entityId}
  onclick={onclick}
>
  <Icon name={icon} {size} />
</button>

<style>
  .k-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: calc(36px * var(--ui-scale));
    height: calc(36px * var(--ui-scale));
    border-radius: var(--radius-button);
    border: 1px solid transparent;
    color: var(--muted);
    background: transparent;
    flex-shrink: 0;
    transition:
      background-color var(--dur-hover) var(--ease-standard),
      color var(--dur-hover) var(--ease-standard);
  }

  .k-icon-btn:hover:not(:disabled) {
    background: var(--hover);
    color: var(--text);
  }

  .k-icon-btn:active:not(:disabled) {
    background: var(--pressed);
  }

  .k-icon-btn--active {
    background: var(--active);
    color: var(--accent);
  }

  .k-icon-btn:disabled {
    color: var(--disabled-text);
    background: transparent;
  }
</style>
