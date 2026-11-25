<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte';

  export type BadgeTone = 'neutral' | 'success' | 'warning' | 'error' | 'info' | 'accent';

  interface Props {
    label: string;
    tone?: BadgeTone;
    icon?: IconName;
    subtle?: boolean;
  }

  let { label, tone = 'neutral', icon, subtle = false }: Props = $props();
</script>

<span class="k-badge k-badge--{tone}" class:k-badge--subtle={subtle}>
  {#if icon}
    <Icon name={icon} size={14} />
  {/if}
  <span>{label}</span>
</span>

<style>
  .k-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-caption);
    font-weight: 600;
    line-height: 1.3;
    padding: 3px 8px;
    border-radius: var(--radius-sm);
    white-space: nowrap;
  }

  .k-badge--subtle {
    padding: 0;
    background: transparent !important;
  }

  .k-badge--neutral {
    background: var(--track);
    color: var(--muted);
  }
  .k-badge--success {
    background: var(--success-soft);
    color: var(--success);
  }
  .k-badge--warning {
    background: var(--warning-soft);
    color: var(--warning);
  }
  .k-badge--error {
    background: var(--error-soft);
    color: var(--error);
  }
  .k-badge--info {
    background: var(--info-soft);
    color: var(--info);
  }
  .k-badge--accent {
    background: var(--active);
    color: var(--accent);
  }
</style>
