<script lang="ts">
  interface Props {
    checked?: boolean;
    label?: string;
    ariaLabel?: string;
    disabled?: boolean;
    actionId?: string;
    onchange?: (checked: boolean) => void;
  }

  let {
    checked = $bindable(false),
    label,
    ariaLabel,
    disabled = false,
    actionId,
    onchange,
  }: Props = $props();

  function toggle() {
    if (disabled) return;
    const next = !checked;
    if (onchange) {
      onchange(next);
    } else {
      checked = next;
    }
  }
</script>

<button
  type="button"
  role="switch"
  class="k-toggle-wrap"
  aria-checked={checked}
  aria-label={ariaLabel ?? label}
  {disabled}
  data-action-id={actionId}
  onclick={toggle}
>
  <span class="k-toggle" class:k-toggle--on={checked} class:k-toggle--disabled={disabled}>
    <span class="k-toggle__thumb"></span>
  </span>
  {#if label}
    <span class="k-toggle__label">{label}</span>
  {/if}
</button>

<style>
  .k-toggle-wrap {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: calc(36px * var(--ui-scale));
    padding: 4px 0;
  }

  .k-toggle {
    position: relative;
    display: inline-flex;
    align-items: center;
    width: 40px;
    height: 24px;
    padding: 3px;
    border-radius: 999px;
    background: var(--track);
    border: 1px solid var(--control-border);
    transition:
      background-color var(--dur-toggle) var(--ease-standard),
      border-color var(--dur-toggle) var(--ease-standard);
    flex-shrink: 0;
  }

  .k-toggle--on {
    background: var(--accent);
    border-color: var(--accent);
  }

  .k-toggle--disabled {
    background: var(--disabled-bg);
    border-color: var(--border);
  }

  .k-toggle__thumb {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--surface);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.16);
    transform: translateX(0);
    transition: transform var(--dur-toggle) var(--ease-standard);
  }

  .k-toggle--on .k-toggle__thumb {
    transform: translateX(16px);
    background: var(--on-accent);
  }

  .k-toggle__label {
    font-size: var(--text-body);
    color: var(--text);
  }
</style>
