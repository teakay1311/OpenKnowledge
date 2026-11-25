<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    maxWidth?: number;
    compact?: boolean;
    templateId?: string;
    children?: Snippet;
  }

  let { maxWidth = 1120, compact = false, templateId, children }: Props = $props();
</script>

<article
  class="learning-canvas"
  class:learning-canvas--compact={compact}
  style="max-width: {maxWidth}px"
  data-template-id={templateId}
>
  {@render children?.()}
</article>

<style>
  .learning-canvas {
    width: 100%;
    margin: 0 auto;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    padding: 32px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }

  .learning-canvas--compact {
    padding: 18px 16px;
  }
</style>
