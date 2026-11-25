<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  interface Props {
    title: string;
    subtitle?: string;
    valueText?: string;
    destructive?: boolean;
    chevron?: boolean;
    expanded?: boolean;
    clickable?: boolean;
    stacked?: boolean;
    disabled?: boolean;
    actionId?: string;
    onclick?: () => void;
    control?: Snippet;
  }

  let {
    title,
    subtitle,
    valueText,
    destructive = false,
    chevron = false,
    expanded = false,
    clickable = false,
    stacked = false,
    disabled = false,
    actionId,
    onclick,
    control,
  }: Props = $props();
</script>

{#if clickable}
  <button
    type="button"
    class="k-action-row k-action-row--clickable"
    class:k-action-row--stacked={stacked}
    class:k-action-row--destructive={destructive}
    aria-expanded={chevron ? expanded : undefined}
    {disabled}
    data-action-id={actionId}
    onclick={onclick}
  >
    <div class="k-action-row__left">
      <span class="k-action-row__title">{title}</span>
      {#if subtitle}
        <span class="k-action-row__sub">{subtitle}</span>
      {/if}
    </div>
    <div class="k-action-row__right">
      {#if valueText}
        <span class="k-action-row__val">{valueText}</span>
      {/if}
      {@render control?.()}
      {#if chevron}
        <Icon name={expanded ? 'chevron-down' : 'chevron-right'} size={16} />
      {/if}
    </div>
  </button>
{:else}
  <div
    class="k-action-row"
    class:k-action-row--stacked={stacked}
    class:k-action-row--destructive={destructive}
  >
    <div class="k-action-row__left">
      <span class="k-action-row__title">{title}</span>
      {#if subtitle}
        <span class="k-action-row__sub">{subtitle}</span>
      {/if}
    </div>
    <div class="k-action-row__right">
      {#if valueText}
        <span class="k-action-row__val">{valueText}</span>
      {/if}
      {@render control?.()}
    </div>
  </div>
{/if}

<style>
  .k-action-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    width: 100%;
    min-height: calc(48px * var(--ui-scale));
    padding: 10px 16px;
    text-align: left;
    transition: background-color var(--dur-hover) var(--ease-standard);
  }

  .k-action-row--stacked {
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  .k-action-row--clickable:hover:not(:disabled) {
    background: var(--hover);
  }

  .k-action-row__left {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .k-action-row__title {
    font-size: var(--text-body);
    font-weight: 500;
    color: var(--text);
  }

  .k-action-row--destructive .k-action-row__title {
    color: var(--error);
  }

  .k-action-row__sub {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .k-action-row__right {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    color: var(--muted);
    flex-shrink: 0;
  }

  .k-action-row__val {
    font-size: var(--text-body-sm);
    color: var(--muted);
  }
</style>
