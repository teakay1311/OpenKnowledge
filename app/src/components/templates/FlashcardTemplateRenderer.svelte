<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import type { FlashcardItem } from '../../lib/types/domain';

  interface Props {
    card: FlashcardItem;
    flipped?: boolean;
    busy?: boolean;
    ratingColumns?: 4 | 2 | 1;
    showIntervals?: boolean;
    previewOnly?: boolean;
    onFlip: () => void;
    onRate?: (rating: 'again' | 'hard' | 'good' | 'easy') => void;
  }

  let {
    card,
    flipped = false,
    busy = false,
    ratingColumns = 4,
    showIntervals = true,
    previewOnly = false,
    onFlip,
    onRate,
  }: Props = $props();

  const frontBadge = $derived.by(() => {
    if (card.templateId === 'F-T02') return 'MẶT TRƯỚC · THUẬT NGỮ';
    if (card.templateId === 'F-T03') return 'MẶT TRƯỚC · ĐIỀN KHUYẾT';
    return 'MẶT TRƯỚC · CÂU HỎI';
  });

  const ratings: {
    key: 'again' | 'hard' | 'good' | 'easy';
    label: string;
    shortcut: string;
    tone: 'error' | 'warning' | 'success' | 'info';
    actionId: string;
  }[] = [
    { key: 'again', label: 'Quên', shortcut: '1', tone: 'error', actionId: 'FC-03' },
    { key: 'hard', label: 'Khó', shortcut: '2', tone: 'warning', actionId: 'FC-04' },
    { key: 'good', label: 'Tốt', shortcut: '3', tone: 'success', actionId: 'FC-05' },
    { key: 'easy', label: 'Dễ', shortcut: '4', tone: 'info', actionId: 'FC-06' },
  ];
</script>

<div class="fc-wrap learning-canvas" data-template-id={card.templateId}>
  <button
    type="button"
    class="fc-card"
    disabled={busy}
    aria-label={flipped ? 'Xem câu hỏi mặt trước' : 'Hiện đáp án mặt sau'}
    data-action-id={flipped ? 'FC-02' : 'FC-01'}
    onclick={onFlip}
  >
    {#if !flipped}
      <!-- §8.8 & §11.2: Strictly render ONLY visible face in DOM/ARIA tree -->
      <span class="fc-face-label">{frontBadge}</span>
      <p class="r-flashcard fc-prompt">{card.frontPrompt}</p>
      <span class="fc-hint">Nhấn để lật</span>
    {:else}
      <span class="fc-face-label fc-face-label--back">MẶT SAU · ĐÁP ÁN</span>
      <p class="r-flashcard fc-answer">{card.backAnswer}</p>
      {#if card.fullSentence}
        <p class="r-answer fc-extra">{card.fullSentence}</p>
      {/if}
      {#if card.distinction}
        <p class="r-answer fc-extra">{card.distinction}</p>
      {/if}
      {#if card.explanation}
        <p class="r-answer fc-extra">{card.explanation}</p>
      {/if}
      {#if card.source}
        <span class="r-source">Nguồn: {card.source.filename} · {card.source.locationLabel}</span>
      {/if}
    {/if}
  </button>

  {#if !flipped}
    <Button variant="primary" size="learning" fullWidth disabled={busy} actionId="FC-01" onclick={onFlip}>
      Hiện đáp án
    </Button>
  {:else if !previewOnly}
    <div
      class="fc-ratings"
      style="grid-template-columns: repeat({ratingColumns}, minmax(0, 1fr))"
    >
      {#each ratings as r (r.key)}
        <button
          type="button"
          class="fc-rate-btn fc-rate-btn--{r.tone}"
          disabled={busy}
          data-action-id={r.actionId}
          onclick={() => onRate?.(r.key)}
        >
          <span class="fc-rate-btn__top">
            <span>{r.label}</span>
            <span class="fc-rate-btn__key">{r.shortcut}</span>
          </span>
          {#if showIntervals && card.sampleIntervals}
            <span class="fc-rate-btn__int">{card.sampleIntervals[r.key]}</span>
          {/if}
        </button>
      {/each}
    </div>
  {:else}
    <Button variant="secondary" fullWidth actionId="FC-02" onclick={onFlip}>
      Xem mặt trước (Chế độ xem trước — không ghi FSRS)
    </Button>
  {/if}
</div>

<style>
  .fc-wrap {
    width: 100%;
    max-width: 720px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .fc-card {
    width: 100%;
    min-height: 240px;
    padding: 32px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 16px;
    transition: border-color var(--dur-card-hover) var(--ease-standard);
  }

  .fc-card:hover {
    border-color: var(--control-border);
  }

  .fc-face-label {
    font-size: calc(12px * var(--reading-scale));
    font-weight: 600;
    letter-spacing: 0.05em;
    color: var(--muted);
  }

  .fc-face-label--back {
    color: var(--accent);
  }

  .fc-prompt,
  .fc-answer {
    max-width: 100%;
    word-break: break-word;
  }

  .fc-extra {
    color: var(--muted);
    max-width: 580px;
  }

  .fc-hint {
    font-size: var(--text-body-sm);
    color: var(--muted);
    margin-top: 8px;
  }

  .fc-ratings {
    display: grid;
    gap: 10px;
  }

  .fc-rate-btn {
    min-height: 52px;
    padding: 8px 12px;
    border-radius: var(--radius-button);
    border: 1px solid var(--border);
    background: var(--surface);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    transition: background-color var(--dur-hover) var(--ease-standard);
  }

  .fc-rate-btn__top {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-body);
    font-weight: 600;
  }

  .fc-rate-btn__key {
    font-size: var(--text-micro);
    opacity: 0.7;
  }

  .fc-rate-btn__int {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .fc-rate-btn--error {
    background: var(--error-soft);
    border-color: var(--error);
    color: var(--error);
  }
  .fc-rate-btn--warning {
    background: var(--warning-soft);
    border-color: var(--warning);
    color: var(--warning);
  }
  .fc-rate-btn--success {
    background: var(--success-soft);
    border-color: var(--success);
    color: var(--success);
  }
  .fc-rate-btn--info {
    background: var(--info-soft);
    border-color: var(--info);
    color: var(--info);
  }
</style>
