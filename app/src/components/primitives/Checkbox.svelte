<script lang="ts">
  import Icon from './Icon.svelte';

  interface Props {
    checked?: boolean;
    indeterminate?: boolean;
    label?: string;
    ariaLabel?: string;
    disabled?: boolean;
    actionId?: string;
    entityId?: string;
    onchange?: (checked: boolean) => void;
  }

  let {
    checked = $bindable(false),
    indeterminate = false,
    label,
    ariaLabel,
    disabled = false,
    actionId,
    entityId,
    onchange,
  }: Props = $props();

  function handleToggle(e: MouseEvent) {
    e.stopPropagation();
    if (disabled) return;
    checked = !checked;
    onchange?.(checked);
  }
</script>

<label class="k-check-row" class:k-check-row--disabled={disabled}>
  <button
    type="button"
    role="checkbox"
    class="k-check"
    class:k-check--checked={checked || indeterminate}
    aria-checked={indeterminate ? 'mixed' : checked}
    aria-label={ariaLabel ?? label}
    {disabled}
    data-action-id={actionId}
    data-entity-id={entityId}
    onclick={handleToggle}
  >
    {#if indeterminate}
      <span class="k-check__dash"></span>
    {:else if checked}
      <Icon name="check" size={14} strokeWidth={2.4} />
    {/if}
  </button>
  {#if label}
    <span class="k-check-row__label">{label}</span>
  {/if}
</label>

<style>
  .k-check-row {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    cursor: pointer;
    user-select: none;
  }

  .k-check-row--disabled {
    cursor: not-allowed;
    color: var(--disabled-text);
  }

  .k-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    border: 1.5px solid var(--control-border);
    background: var(--surface);
    color: var(--on-accent);
    flex-shrink: 0;
    transition:
      background-color var(--dur-hover) var(--ease-standard),
      border-color var(--dur-hover) var(--ease-standard);
  }

  .k-check--checked {
    background: var(--accent);
    border-color: var(--accent);
  }

  .k-check:disabled {
    background: var(--disabled-bg);
    border-color: var(--border);
    color: var(--disabled-text);
  }

  .k-check__dash {
    width: 10px;
    height: 2px;
    background: currentColor;
    border-radius: 1px;
  }

  .k-check-row__label {
    font-size: var(--text-body);
    line-height: 1.4;
  }
</style>
