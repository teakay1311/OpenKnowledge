<script lang="ts">
  import type { Snippet } from 'svelte';
  import ActionRow from './ActionRow.svelte';

  interface Props {
    title: string;
    subtitle?: string;
    summary?: string;
    expanded?: boolean;
    actionId?: string;
    ontoggle?: () => void;
    children?: Snippet;
  }

  let {
    title,
    subtitle,
    summary,
    expanded = false,
    actionId,
    ontoggle,
    children,
  }: Props = $props();
</script>

<div class="k-accordion">
  <ActionRow
    {title}
    {subtitle}
    valueText={summary}
    clickable
    chevron
    {expanded}
    {actionId}
    onclick={ontoggle}
  />
  {#if expanded}
    <div class="k-accordion__body">
      {@render children?.()}
    </div>
  {/if}
</div>

<style>
  .k-accordion {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    overflow: hidden;
  }

  .k-accordion__body {
    border-top: 1px solid var(--border);
    padding: 14px 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
</style>
