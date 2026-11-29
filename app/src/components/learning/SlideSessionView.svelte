<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import type { SlideItem, SlidePayloadSummary } from '../../lib/types/domain';
  import SlideTemplateRenderer from '../templates/SlideTemplateRenderer.svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import SidePanel from '../primitives/SidePanel.svelte';

  interface Props {
    mode?: 'slide' | 'summary';
    lessonKey?: string;
    stage?: HTMLElement;
    slides: SlideItem[];
    summarySlide?: SlidePayloadSummary;
    currentIndex?: number;
    navOpen?: boolean;
    compact?: boolean;
    onIndexChange?: (index: number) => void;
    onToggleNav?: (open: boolean) => void;
    onComplete?: (seenSlides: SlideItem[]) => void | Promise<void>;
    onOpenSource?: (sourceId: string) => void;
  }

  let {
    mode = 'slide',
    lessonKey = '',
    stage,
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

  let completing = $state(false);
  let showReadHint = $state(false);
  let visitedMap = $state<Record<string, boolean>>({});
  let lastLessonKey: string | undefined;
  let checkVisibleSlide: (() => void) | undefined;
  let lastLayoutKey: string | undefined;
  let lastViewport: HTMLElement | undefined;
  let contentHost: HTMLDivElement | undefined = $state();

  $effect(() => {
    const key = lessonKey;
    if (key !== lastLessonKey) {
      lastLessonKey = key;
      visitedMap = {};
    }
  });

  const hasSlides = $derived(slides.length > 0);
  const safeIndex = $derived(hasSlides ? Math.max(0, Math.min(slides.length - 1, currentIndex)) : 0);
  const activeSlide = $derived(hasSlides ? slides[safeIndex] : undefined);
  const activePayload = $derived(mode === 'summary' && summarySlide ? summarySlide : activeSlide?.payload);
  const isLastSlide = $derived(mode === 'summary' || !hasSlides || safeIndex >= slides.length - 1);

  function readKey(slide: SlideItem): string {
    return JSON.stringify([lessonKey, slide.id, slide.revisionId]);
  }

  function wasSeen(slide: SlideItem): boolean {
    return slide.seen || visitedMap[readKey(slide)] === true;
  }

  $effect(() => {
    const slide = activeSlide;
    const content = contentHost;
    const viewport = stage ?? content;
    if (!content || !viewport) return;
    const key = mode === 'slide' && slide ? readKey(slide) : undefined;
    if (lastLayoutKey !== key || lastViewport !== viewport) {
      lastLayoutKey = key;
      lastViewport = viewport;
      viewport.scrollTop = 0;
    }
    if (!key) return;
    const check = () => {
      if (mode !== 'slide' || !activeSlide || readKey(activeSlide) !== key) return;
      if (visitedMap[key] || viewport.clientHeight === 0 || content.clientHeight === 0) return;
      const bottom = viewport.getBoundingClientRect().top + viewport.clientTop + viewport.clientHeight;
      if (content.getBoundingClientRect().bottom <= bottom + 2) {
        visitedMap = { ...visitedMap, [key]: true };
      }
    };
    checkVisibleSlide = check;
    const frame = requestAnimationFrame(check);
    const observer = new ResizeObserver(check);
    observer.observe(viewport);
    if (content !== viewport) observer.observe(content);
    viewport.addEventListener('scroll', check, { passive: true });
    return () => {
      checkVisibleSlide = undefined;
      cancelAnimationFrame(frame);
      observer.disconnect();
      viewport.removeEventListener('scroll', check);
    };
  });

  export function captureVisibleSlide() {
    checkVisibleSlide?.();
  }

  $effect(() => {
    if (mode !== 'slide' || !activeSlide || wasSeen(activeSlide)) showReadHint = false;
  });

  function goPrev() {
    captureVisibleSlide();
    if (mode === 'summary') {
      if (hasSlides) onIndexChange?.(slides.length - 1);
      return;
    }
    if (hasSlides && safeIndex > 0) onIndexChange?.(safeIndex - 1);
  }

  export function goToFirstUnread(): boolean {
    const firstMissing = slides.findIndex((slide) => slide.required !== false && !wasSeen(slide));
    if (firstMissing < 0) return false;
    onIndexChange?.(firstMissing);
    return true;
  }

  async function goNext() {
    if (mode === 'slide' && !hasSlides) return;
    captureVisibleSlide();
    if (isLastSlide) {
      if (mode === 'slide') {
        if (goToFirstUnread()) {
          showReadHint = Boolean(activeSlide && !wasSeen(activeSlide));
          return;
        }
      }
      if (completing) return;
      completing = true;
      try {
        await onComplete?.(slides.filter((slide) => slide.required !== false && wasSeen(slide)));
      } finally {
        completing = false;
      }
    } else {
      onIndexChange?.(safeIndex + 1);
    }
  }

  function slideStatusLabel(slide: SlideItem, idx: number): string {
    if (idx === safeIndex) return t('Đang xem');
    if (wasSeen(slide)) return t('Đã xem');
    return t('Chưa xem');
  }
</script>

<div class="slide-session" class:slide-session--compact={compact} data-testid="slide-session-view">
  {#if activePayload}
    <div bind:this={contentHost} class="slide-session__body">
      <SlideTemplateRenderer
        payload={activePayload}
        {compact}
        onOpenSource={() => onOpenSource?.(activePayload.source?.sourceId ?? '')}
      />
    </div>
  {:else if mode === 'slide' && !hasSlides}
    <div class="k-card slide-session__empty">
      <p class="t-body-sm t-text-muted">{t("Bài học này chưa có slide để hiển thị.")}</p>
    </div>
  {/if}

  {#if showReadHint}
    <p class="t-caption t-text-muted" role="status">{t('Cuộn đến cuối Slide để đánh dấu đã xem.')}</p>
  {/if}
  <footer class="slide-session__footer">
    <Button variant="secondary" disabled={!hasSlides || (mode === 'slide' && safeIndex === 0)} onclick={goPrev}>
      <Icon name="arrow-left" size={14} />
      {t("Trước")}
    </Button>

    <button
      type="button"
      class="slide-session__counter t-tabular"
      disabled={mode !== 'slide' || !hasSlides}
      onclick={() => onToggleNav?.(!navOpen)}
      aria-label={t("Mở danh sách slide")}
    >
      {#if mode === 'summary'}
        {t("Tổng kết · 1/1")}
      {:else if !hasSlides}
        Slide 0 / 0
      {:else}
        Slide {safeIndex + 1} / {slides.length}
      {/if}
    </button>

    <Button variant="primary" disabled={completing || (mode === 'slide' && !hasSlides)} onclick={() => void goNext()}>
      {#if mode === 'summary'}
        {t("Hoàn thành nội dung")}
      {:else if isLastSlide}
        {t("Hoàn thành bài")}
      {:else}
        {t("Tiếp theo")}
        <Icon name="arrow-right" size={14} />
      {/if}
    </Button>
  </footer>
</div>

{#if navOpen}
  <SidePanel title={t("Danh sách Slide")} width={360} onClose={() => onToggleNav?.(false)}>
    <div class="slide-nav-list" data-testid="slide-nav-panel">
      {#each slides as slide, idx}
        {@const status = slideStatusLabel(slide, idx)}
        <button
          type="button"
          class="slide-nav-row"
          class:slide-nav-row--active={idx === safeIndex}
          onclick={() => {
            captureVisibleSlide();
            onIndexChange?.(idx);
            onToggleNav?.(false);
          }}
        >
          <span class="slide-nav-row__title">{idx + 1}. {slide.title}</span>
          <span
            class="t-caption"
            class:slide-nav-row__status--active={status === t('Đang xem')}
            class:t-text-muted={status !== t('Đang xem')}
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

  .slide-session__empty {
    padding: 36px 24px;
    text-align: center;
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
    color: var(--muted);
    padding: 6px 14px;
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }

  .slide-session__counter:hover {
    background: var(--hover);
    color: var(--text);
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
    background: var(--hover);
  }

  .slide-nav-row--active {
    border-color: var(--accent);
    background: var(--active);
  }

  .slide-nav-row__title {
    font-size: var(--text-body);
    font-weight: 500;
    color: var(--text);
  }

  .slide-nav-row__status--active {
    color: var(--accent);
    font-weight: 600;
  }
</style>
