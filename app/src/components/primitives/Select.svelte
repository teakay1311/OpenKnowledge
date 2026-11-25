<script lang="ts">
  import Icon from './Icon.svelte';

  export interface SelectOption {
    value: string;
    label: string;
    disabled?: boolean;
  }

  interface Props {
    value?: string;
    options: readonly SelectOption[];
    label?: string;
    ariaLabel?: string;
    disabled?: boolean;
    compact?: boolean;
    id?: string;
    actionId?: string;
    class?: string;
    onchange?: (value: string) => void;
  }

  let {
    value = $bindable(''),
    options,
    label,
    ariaLabel,
    disabled = false,
    compact = false,
    id,
    actionId,
    class: className = '',
    onchange,
  }: Props = $props();

  const fallbackId = `k-sel-${Math.random().toString(36).slice(2, 8)}`;
  const selectId = $derived(id ?? fallbackId);

  function handleChange(e: Event) {
    const next = (e.currentTarget as HTMLSelectElement).value;
    value = next;
    onchange?.(next);
  }
</script>

<div class="k-select-field {compact ? 'k-select-field--compact' : ''} {className}">
  {#if label}
    <label class="k-select-field__label" for={selectId}>{label}</label>
  {/if}
  <div class="k-select-wrap" class:k-select-wrap--disabled={disabled}>
    <select
      id={selectId}
      class="k-select"
      aria-label={ariaLabel}
      {value}
      {disabled}
      data-action-id={actionId}
      onchange={handleChange}
    >
      {#each options as opt (opt.value)}
        <option value={opt.value} disabled={opt.disabled}>{opt.label}</option>
      {/each}
    </select>
    <span class="k-select-wrap__chev">
      <Icon name="chevron-down" size={14} />
    </span>
  </div>
</div>

<style>
  .k-select-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .k-select-field--compact {
    display: inline-flex;
  }

  .k-select-field__label {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--text);
  }

  .k-select-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-width: 120px;
    min-height: calc(36px * var(--ui-scale));
    background: var(--surface);
    border: 1px solid var(--control-border);
    border-radius: var(--radius-button);
  }

  .k-select-wrap--disabled {
    background: var(--disabled-bg);
    border-color: var(--border);
    color: var(--disabled-text);
  }

  .k-select {
    appearance: none;
    -webkit-appearance: none;
    width: 100%;
    min-height: calc(34px * var(--ui-scale));
    padding: 6px 32px 6px 12px;
    background: transparent;
    border: none;
    color: var(--text);
    font-size: var(--text-body-sm);
    cursor: pointer;
    border-radius: var(--radius-button);
  }

  .k-select:disabled {
    color: var(--disabled-text);
    cursor: not-allowed;
  }

  .k-select-wrap__chev {
    position: absolute;
    right: 10px;
    pointer-events: none;
    display: inline-flex;
    color: var(--muted);
  }
</style>
