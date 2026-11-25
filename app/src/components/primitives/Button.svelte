<script lang="ts">
  import type { Snippet } from 'svelte';

  export type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'destructive';
  export type ButtonSize = 'default' | 'learning' | 'sm';
  export type ButtonVisualState =
    | 'default'
    | 'hover'
    | 'pressed'
    | 'focus'
    | 'selected'
    | 'error'
    | 'success';

  interface Props {
    variant?: ButtonVariant;
    size?: ButtonSize;
    visualState?: ButtonVisualState;
    type?: 'button' | 'submit' | 'reset';
    disabled?: boolean;
    loading?: boolean;
    fullWidth?: boolean;
    actionId?: string;
    entityId?: string;
    ariaLabel?: string;
    title?: string;
    class?: string;
    onclick?: (e: MouseEvent) => void;
    children?: Snippet;
  }

  let {
    variant = 'secondary',
    size = 'default',
    visualState = 'default',
    type = 'button',
    disabled = false,
    loading = false,
    fullWidth = false,
    actionId,
    entityId,
    ariaLabel,
    title,
    class: className = '',
    onclick,
    children,
  }: Props = $props();

  const isDisabled = $derived(disabled || loading);
</script>

<button
  {type}
  class="k-btn k-btn--{variant} k-btn--{size} k-btn--state-{visualState} {fullWidth ? 'k-btn--full' : ''} {className}"
  disabled={isDisabled}
  aria-label={ariaLabel}
  aria-busy={loading || undefined}
  aria-pressed={visualState === 'selected' ? true : undefined}
  {title}
  data-action-id={actionId}
  data-entity-id={entityId}
  onclick={onclick}
>
  {#if loading}
    <span class="k-spinner" aria-hidden="true"></span>
  {/if}
  {@render children?.()}
</button>

<style>
  .k-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: calc(36px * var(--ui-scale));
    min-width: 80px;
    padding: 6px 14px;
    border-radius: var(--radius-button);
    border: 1px solid transparent;
    font-size: var(--text-body-sm);
    font-weight: 600;
    line-height: 1.3;
    text-align: center;
    transition:
      background-color var(--dur-hover) var(--ease-standard),
      border-color var(--dur-hover) var(--ease-standard),
      color var(--dur-hover) var(--ease-standard),
      transform var(--dur-press) var(--ease-standard);
  }

  .k-btn--learning {
    min-height: calc(40px * var(--ui-scale));
    padding: 8px 18px;
  }

  .k-btn--sm {
    min-height: calc(30px * var(--ui-scale));
    min-width: 64px;
    padding: 4px 10px;
    font-size: var(--text-caption);
  }

  .k-btn--full {
    width: 100%;
  }

  /* Primary */
  .k-btn--primary {
    background: var(--accent);
    color: var(--on-accent);
    border-color: var(--accent);
  }
  .k-btn--primary:hover:not(:disabled),
  .k-btn--primary.k-btn--state-hover {
    background: var(--accent-hover);
    border-color: var(--accent-hover);
  }
  .k-btn--primary:active:not(:disabled),
  .k-btn--primary.k-btn--state-pressed {
    background: var(--accent-pressed);
    border-color: var(--accent-pressed);
    transform: scale(0.98);
  }

  /* Secondary */
  .k-btn--secondary {
    background: var(--surface);
    color: var(--text);
    border-color: var(--control-border);
  }
  .k-btn--secondary:hover:not(:disabled),
  .k-btn--secondary.k-btn--state-hover {
    background: var(--hover);
  }
  .k-btn--secondary:active:not(:disabled),
  .k-btn--secondary.k-btn--state-pressed {
    background: var(--pressed);
    transform: scale(0.98);
  }

  /* Ghost */
  .k-btn--ghost {
    background: transparent;
    color: var(--muted);
    border-color: transparent;
    min-width: auto;
    font-weight: 500;
  }
  .k-btn--ghost:hover:not(:disabled),
  .k-btn--ghost.k-btn--state-hover {
    background: var(--hover);
    color: var(--text);
  }
  .k-btn--ghost:active:not(:disabled),
  .k-btn--ghost.k-btn--state-pressed {
    background: var(--pressed);
    color: var(--text);
  }

  /* Destructive */
  .k-btn--destructive {
    background: var(--error);
    color: var(--on-error);
    border-color: var(--error);
  }
  .k-btn--destructive:hover:not(:disabled) {
    filter: brightness(0.94);
  }
  .k-btn--destructive:active:not(:disabled) {
    transform: scale(0.98);
  }

  /* Explicit visual states matching ui-001-component-states.svg */
  .k-btn--state-focus {
    outline: var(--focus-width) solid var(--focus);
    outline-offset: var(--focus-offset);
  }
  .k-btn--state-selected {
    background: var(--active);
    color: var(--accent);
    border-color: var(--accent);
  }
  .k-btn--state-error {
    background: var(--error-soft);
    color: var(--error);
    border-color: var(--error);
  }
  .k-btn--state-success {
    background: var(--success-soft);
    color: var(--success);
    border-color: var(--success);
  }

  .k-btn:disabled {
    background: var(--disabled-bg);
    color: var(--disabled-text);
    border-color: var(--border);
    transform: none;
  }

  .k-btn--primary[aria-busy='true'] {
    background: var(--accent);
    color: var(--on-accent);
    border-color: var(--accent);
  }
</style>
