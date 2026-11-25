<script lang="ts">
  export interface SegmentOption {
    value: string;
    label: string;
  }

  interface Props {
    value?: string;
    options: readonly SegmentOption[];
    ariaLabel: string;
    actionId?: string;
    disabled?: boolean;
    onchange?: (value: string) => void;
  }

  let {
    value = $bindable(''),
    options,
    ariaLabel,
    actionId,
    disabled = false,
    onchange,
  }: Props = $props();

  function select(next: string) {
    if (disabled || next === value) return;
    value = next;
    onchange?.(next);
  }
</script>

<div class="k-seg" role="radiogroup" aria-label={ariaLabel} data-action-id={actionId}>
  {#each options as opt (opt.value)}
    <button
      type="button"
      role="radio"
      class="k-seg__item"
      class:k-seg__item--active={value === opt.value}
      aria-checked={value === opt.value}
      {disabled}
      onclick={() => select(opt.value)}
    >
      {opt.label}
    </button>
  {/each}
</div>

<style>
  .k-seg {
    display: inline-flex;
    align-items: center;
    padding: 3px;
    min-height: calc(36px * var(--ui-scale));
    background: var(--track);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    gap: 2px;
  }

  .k-seg__item {
    min-width: 64px;
    min-height: calc(28px * var(--ui-scale));
    padding: 4px 12px;
    border-radius: var(--radius-sm);
    font-size: var(--text-body-sm);
    font-weight: 500;
    color: var(--muted);
    transition:
      background-color var(--dur-tab) var(--ease-standard),
      color var(--dur-tab) var(--ease-standard);
  }

  .k-seg__item:hover:not(:disabled):not(.k-seg__item--active) {
    color: var(--text);
  }

  .k-seg__item--active {
    background: var(--surface);
    color: var(--accent);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
  }
</style>
