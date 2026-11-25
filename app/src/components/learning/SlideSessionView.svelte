<script lang="ts">
  import type { SlideItem, SlidePayloadSummary } from '../../lib/types/domain';
  import SlideTemplateRenderer from '../templates/SlideTemplateRenderer.svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import SidePanel from '../primitives/SidePanel.svelte';

  interface Props {
    mode?: 'slide' | 'summary';
    slides: SlideItem[];
    summarySlide?: SlidePayloadSummary;
    currentIndex?: number;
    navOpen?: boolean;
    compact?: boolean;
    onIndexChange?: (index: number) => void;
    onToggleNav?: (open: boolean) => void;
    onComplete?: () => void;
    onOpenSource?: (sourceId: string) => void;
  }

  let {
    mode = 'slide',
    slides,
    summarySlide,
    currentIndex = 1,
    navOpen = false,
    compact = false,
    onIndexChange,
    onToggleNav,
    onComplete,
    onOpenSource,
  }: Props = $props();

  const safeIndex = $derived(Math.max(0, Math.min(slides.length - 1, currentIndex)));
  const activeSlide = $derived(slides[safeIndex]);
  const activePayload = $derived(mode === 'summary' && summarySlide ? summarySlide : activeSlide?.payload);
  const isLastSlide = $derived(mode === 'summary' || safeIndex >= slides.length - 1);

  function goPrev() {
    if (safeIndex > 0) onIndexChange?.(safeIndex - 1);
  }

  function goNext() {
    if (isLastSlide) {
      onComplete?.();
    } else {
      onIndexChange?.(safeIndex + 1);
    }
  }

  function slideStatusLabel(slide: SlideItem, idx: number): string {
    if (idx === safeIndex) return 'Đang xem';
    if (slide.seen || idx < safeIndex) return 'Đã xem';
    return 'Chưa xem';
  }
</script>

<div class="slide-session" class:slide-session--compact={compact} data-testid="slide-session-view">
  {#if activePayload}
    <SlideTemplateRenderer
      payload={activePayload}
      {compact}
      onOpenSource={() => onOpenSource?.(activePayload.source?.sourceId ?? '')}
    />
  {/if}

  <footer class="slide-session__footer">
    <Button variant="secondary" disabled={mode === 'slide' && safeIndex === 0} onclick={goPrev}>
      <Icon name="arrow-left" size={14} />
      Trước
    </Button>

    <button
      type="button"
      class="slide-session__counter k-tabular"
      onclick={() => onToggleNav?.(!navOpen)}
      aria-label="Mở danh sách slide"
    >
      {#if mode === 'summary'}
        Tổng kết · 1/1
      {:else}
        Slide {safeIndex + 1} / {slides.length}
      {/if}
    </button>

    <Button variant="primary" onclick={goNext}>
      {#if mode === 'summary'}
        Hoàn thành nội dung
      {:else if isLastSlide}
        Hoàn thành bài
      {:else}
        Tiếp theo
        <Icon name="arrow-right" size={14} />
      {/if}
    </Button>
  </footer>
</div>

{#if navOpen}
  <SidePanel title="Danh sách Slide" width={360} onClose={() => onToggleNav?.(false)}>
    <div class="slide-nav-list" data-testid="slide-nav-panel">
      {#each slides as slide, idx}
        {@const status = slideStatusLabel(slide, idx)}
        <button
          type="button"
          class="slide-nav-row"
          class:slide-nav-row--active={idx === safeIndex}
          onclick={() => {
            onIndexChange?.(idx);
            onToggleNav?.(false);
          }}
        >
          <span class="slide-nav-row__title">{idx + 1}. {slide.title}</span>
          <span
            class="k-caption"
            class:slide-nav-row__status--active={status === 'Đang xem'}
            class:k-text-muted={status !== 'Đang xem'}
          >
            {status}
          </span>
        </button>
      {/each}
    </div>
  </SidePanel>
{/if}

<style>
  .slide-session {
    width: 100%;
    max-width: var(--learning-slide-max);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .slide-session__footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-top: 6px;
  }

  .slide-session__counter {
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--text-secondary);
    padding: 6px 14px;
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }

  .slide-session__counter:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .slide-nav-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .slide-nav-row {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface);
    text-align: left;
    cursor: pointer;
  }

  .slide-nav-row:hover {
    background: var(--surface-hover);
  }

  .slide-nav-row--active {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .slide-nav-row__title {
    font-size: var(--font-body);
    font-weight: 500;
    color: var(--text-primary);
  }

  .slide-nav-row__status--active {
    color: var(--accent);
    font-weight: 600;
  }
</style>
