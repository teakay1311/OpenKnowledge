<script lang="ts">
  import { translateUi } from "../../lib/i18n";
  import { settingsStore } from "../../lib/stores/settings.svelte";
  export interface BarSegment {
    label: string;
    percent: number;
    colorVar: string;
  }

  interface Props {
    value?: number | null; // 0..100, null => indeterminate
    height?: 4 | 5 | 6 | 8;
    segments?: readonly BarSegment[];
    ariaLabel?: string;
  }

  let { value = 0, height = 5, segments, ariaLabel }: Props = $props();

  const clamped = $derived(value === null ? null : Math.min(100, Math.max(0, value)));
</script>

<div
  class="k-progress"
  role="progressbar"
  aria-label={ariaLabel ?? translateUi('Tiến độ', settingsStore.values['appearance.locale'])}
  aria-valuemin={0}
  aria-valuemax={100}
  aria-valuenow={clamped ?? undefined}
  style="height: {height}px"
>
  {#if segments && segments.length > 0}
    <div class="k-progress__segments">
      {#each segments as seg (seg.label)}
        <div
          class="k-progress__seg"
          style="width: {seg.percent}%; background: var({seg.colorVar})"
          title={seg.label}
        ></div>
      {/each}
    </div>
  {:else if clamped === null}
    <div class="k-progress__indeterminate"></div>
  {:else}
    <div class="k-progress__fill" style="width: {clamped}%"></div>
  {/if}
</div>

<style>
  .k-progress {
    position: relative;
    width: 100%;
    background: var(--track);
    border-radius: 999px;
    overflow: hidden;
  }

  .k-progress__fill {
    height: 100%;
    background: var(--accent);
    border-radius: 999px;
    transition: width var(--dur-progress) var(--ease-standard);
  }

  .k-progress__segments {
    display: flex;
    width: 100%;
    height: 100%;
    gap: 2px;
  }

  .k-progress__seg {
    height: 100%;
  }

  .k-progress__indeterminate {
    position: absolute;
    inset: 0 auto 0 0;
    width: 35%;
    background: var(--accent);
    border-radius: 999px;
    animation: k-indet 1.2s ease-in-out infinite;
  }

  @keyframes k-indet {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(350%);
    }
  }

  :global([data-reduce-motion='true']) .k-progress__indeterminate {
    animation: none;
    width: 45%;
  }
</style>
