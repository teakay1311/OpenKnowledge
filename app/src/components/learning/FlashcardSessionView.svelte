<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import type { FlashcardItem } from '../../lib/types/domain';
  import FlashcardTemplateRenderer from '../templates/FlashcardTemplateRenderer.svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import SidePanel from '../primitives/SidePanel.svelte';

  interface Props {
    cards: FlashcardItem[];
    chapterLabel?: string;
    currentIndex?: number;
    totalCount?: number;
    flipped?: boolean;
    busy?: boolean;
    canUndo?: boolean;
    compact?: boolean;
    showIntervals?: boolean;
    progressOpen?: boolean;
    isRealSession?: boolean;
    reviewedCount?: number;
    againCount?: number;
    skippedCount?: number;
    waitingOnly?: boolean;
    waitingUntilLabel?: string;
    onFlip?: () => void;
    onRate?: (rating: 'again' | 'hard' | 'good' | 'easy') => void;
    onUndo?: () => void;
    onSkip?: () => void;
    onOpenSource?: () => void;
    onPause?: () => void;
    onFinish?: () => void;
    onToggleProgress?: (open: boolean) => void;
  }

  let {
    cards,
    chapterLabel = t('Chương 1'),
    currentIndex = 0,
    totalCount = 24,
    flipped = false,
    busy = false,
    canUndo = true,
    compact = false,
    showIntervals = true,
    progressOpen = false,
    isRealSession = false,
    reviewedCount = 8,
    againCount = 2,
    skippedCount = 1,
    waitingOnly = false,
    waitingUntilLabel = '',
    onFlip,
    onRate,
    onUndo,
    onSkip,
    onOpenSource,
    onPause,
    onFinish,
    onToggleProgress,
  }: Props = $props();

  const activeCard = $derived(cards[currentIndex % Math.max(1, cards.length)] ?? cards[0]);
  const displayPos = $derived(
    isRealSession ? Math.min(totalCount, currentIndex + 1) : Math.min(totalCount, currentIndex + 8),
  );
  const unreviewedCount = $derived(Math.max(0, totalCount - reviewedCount));
</script>

<div class="fc-session" class:fc-session--compact={compact} data-testid="flashcard-session-view">
  <header class="fc-session__head">
    <h1 class="t-section-title">Flashcard · {chapterLabel}</h1>
    <button
      type="button"
      class="fc-session__count t-tabular"
      onclick={() => onToggleProgress?.(!progressOpen)}
      aria-label={t("Mở thông tin phiên ôn")}
    >
      {displayPos} / {totalCount} {t("thẻ")}
    </button>
  </header>

  {#if waitingOnly}
    <div class="k-card fc-waiting" data-testid="flashcard-waiting-view">
      <div class="fc-waiting__title">{t("Đang chờ lặp lại thẻ ngắn hạn")}</div>
      <p class="t-body-sm t-text-muted">
        {waitingUntilLabel
          ? t(`Các thẻ vừa chọn “Quên” hoặc “Khó” sẽ mở lại vào khoảng ${waitingUntilLabel}.`)
          : t('Các thẻ còn lại trong phiên đang trong khoảng chờ ngắn hạn trước khi lặp lại.')}
      </p>
      <div class="fc-waiting__actions">
        <Button variant="secondary" onclick={onPause}>{t("Tạm dừng phiên")}</Button>
        <Button variant="primary" onclick={onFinish}>{t("Kết thúc phiên")}</Button>
      </div>
    </div>
  {:else if activeCard}
    <FlashcardTemplateRenderer
      card={activeCard}
      {flipped}
      {busy}
      {showIntervals}
      ratingColumns={compact ? 2 : 4}
      onFlip={() => onFlip?.()}
      {onRate}
    />
  {/if}

  <footer class="fc-session__footer">
    <div class="fc-session__footer-group">
      <Button variant="ghost" size="sm" disabled={!canUndo || busy} onclick={onUndo}>
        <Icon name="rotate-ccw" size={14} />
        {t("Hoàn tác")}
      </Button>
      <Button variant="ghost" size="sm" disabled={waitingOnly || !activeCard || busy} onclick={onSkip}>{t("Bỏ qua")}</Button>
    </div>
    <div class="fc-session__footer-group">
      <Button variant="ghost" size="sm" disabled={waitingOnly || !activeCard} onclick={onOpenSource}>{t("Xem nguồn")}</Button>
      <Button variant="ghost" size="sm" onclick={onPause}>{t("Tạm dừng")}</Button>
    </div>
  </footer>
</div>

{#if progressOpen}
  <SidePanel title={t("Thông tin phiên ôn")} width={360} onClose={() => onToggleProgress?.(false)}>
    <div class="fc-progress" data-testid="flashcard-progress-panel">
      <div class="fc-progress__summary">
        <div class="fc-progress__headline t-tabular">{reviewedCount} {t("đã đánh giá ·")} {unreviewedCount} {t("chưa đánh giá")}</div>
        <div class="t-caption t-text-muted">{againCount} {t("lượt đánh giá lại")}</div>
      </div>

      <dl class="fc-progress__meta">
        <div class="fc-progress__row">
          <dt class="t-body-sm t-text-muted">{t("Phạm vi")}</dt>
          <dd class="t-body-sm">{chapterLabel}</dd>
        </div>
        <div class="fc-progress__row">
          <dt class="t-body-sm t-text-muted">{t("Chế độ")}</dt>
          <dd class="t-body-sm">{t("Ghi nhớ theo FSRS")}</dd>
        </div>
        <div class="fc-progress__row">
          <dt class="t-body-sm t-text-muted">{t("Thẻ đã bỏ qua")}</dt>
          <dd class="t-body-sm t-tabular">{skippedCount}</dd>
        </div>
      </dl>

      <div class="fc-progress__actions">
        <Button variant="secondary" onclick={onPause}>{t("Tạm dừng")}</Button>
        <Button variant="primary" onclick={onFinish}>{t("Kết thúc")}</Button>
      </div>
    </div>
  </SidePanel>
{/if}

<style>
  .fc-session {
    width: 100%;
    max-width: var(--learning-flashcard-max);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .fc-session__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .fc-session__head h1 {
    margin: 0;
  }

  .fc-session__count {
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--muted);
    padding: 5px 12px;
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }

  .fc-session__count:hover {
    background: var(--hover);
    color: var(--text);
  }

  .fc-session__footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding-top: 4px;
    border-top: 1px solid var(--border);
  }

  .fc-session__footer-group {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .fc-progress {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .fc-progress__summary {
    padding: 14px;
    border-radius: var(--radius-button);
    background: var(--hover);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .fc-progress__headline {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
  }

  .fc-progress__meta {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .fc-progress__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border);
  }

  .fc-progress__row dt,
  .fc-progress__row dd {
    margin: 0;
  }

  .fc-progress__row dd {
    font-weight: 500;
    color: var(--text);
  }

  .fc-progress__actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 8px;
  }

  .fc-waiting {
    padding: 32px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 12px;
  }

  .fc-waiting__title {
    font-size: var(--text-section-title);
    font-weight: 600;
    color: var(--text);
  }

  .fc-waiting__actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 6px;
  }
</style>
