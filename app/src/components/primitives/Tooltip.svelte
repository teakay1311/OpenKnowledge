<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';

  interface Props {
    text: string;
    shortcut?: string;
    forceOpen?: boolean;
    children?: Snippet;
  }

  let { text, shortcut, forceOpen = false, children }: Props = $props();
  let visible = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;

  function show() {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      visible = true;
    }, 500); // §4.3: 500ms delay
  }

  function hide() {
    if (timer) clearTimeout(timer);
    timer = null;
    visible = false;
  }

  onDestroy(() => {
    if (timer) clearTimeout(timer);
  });
</script>

<span
  class="k-tip-anchor"
  role="presentation"
  onmouseenter={show}
  onmouseleave={hide}
  onfocusin={show}
  onfocusout={hide}
>
  {@render children?.()}
  {#if visible || forceOpen}
    <span class="k-tip" role="tooltip">
      <span>{text}</span>
      {#if shortcut}
        <span class="k-tip__key">{shortcut}</span>
      {/if}
    </span>
  {/if}
</span>

<style>
  .k-tip-anchor {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .k-tip {
    position: absolute;
    bottom: calc(100% + 6px);
    left: 50%;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    max-width: 240px;
    background: var(--text);
    color: var(--bg);
    font-size: var(--text-caption);
    line-height: 1.35;
    border-radius: var(--radius-sm);
    white-space: nowrap;
    z-index: 140;
    pointer-events: none;
  }

  .k-tip__key {
    opacity: 0.78;
    font-size: var(--text-micro);
  }
</style>
