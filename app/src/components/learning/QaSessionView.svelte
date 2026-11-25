<script lang="ts">
  import type { QaItem } from '../../lib/types/domain';
  import QaTemplateRenderer, { type QaPhaseState } from '../templates/QaTemplateRenderer.svelte';
  import StateView from '../common/StateView.svelte';
  import SidePanel from '../primitives/SidePanel.svelte';

  export type QaNavCellStatus = 'correct' | 'wrong' | 'current' | 'skipped' | 'todo';

  interface Props {
    questions: QaItem[];
    chapterLabel?: string;
    currentIndex?: number;
    totalCount?: number;
    phase?: QaPhaseState;
    noData?: boolean;
    compact?: boolean;
    navOpen?: boolean;
    navStatuses?: QaNavCellStatus[];
    selectedOptionId?: string | null;
    selectedBoolean?: boolean | null;
    freeText?: string;
    clozeAnswer?: string;
    selfRating?: 'correct' | 'partial' | 'wrong' | null;
    onSelectOption?: (id: string) => void;
    onSelectBoolean?: (val: boolean) => void;
    onFreeTextChange?: (val: string) => void;
    onClozeChange?: (val: string) => void;
    onCheck?: () => void;
    onSelfRate?: (level: 'correct' | 'partial' | 'wrong') => void;
    onPrev?: () => void;
    onSkip?: () => void;
    onNext?: () => void;
    onJumpTo?: (index: number) => void;
    onToggleNav?: (open: boolean) => void;
    onOpenSource?: () => void;
    onBackToRoadmap?: () => void;
  }

  let {
    questions,
    chapterLabel = 'Chương 1',
    currentIndex = 2,
    totalCount = 10,
    phase = 'before',
    noData = false,
    compact = false,
    navOpen = false,
    navStatuses: propNavStatuses,
    selectedOptionId = 'a',
    selectedBoolean = null,
    freeText = '',
    clozeAnswer = '',
    selfRating = null,
    onSelectOption,
    onSelectBoolean,
    onFreeTextChange,
    onClozeChange,
    onCheck,
    onSelfRate,
    onPrev,
    onSkip,
    onNext,
    onJumpTo,
    onToggleNav,
    onOpenSource,
    onBackToRoadmap,
  }: Props = $props();

  const activeQuestion = $derived(questions[currentIndex % Math.max(1, questions.length)] ?? questions[0]);

  const defaultNavStatuses: QaNavCellStatus[] = [
    'correct',
    'wrong',
    'correct',
    'current',
    'todo',
    'skipped',
    'todo',
    'todo',
    'todo',
    'todo',
  ];
  const navStatuses = $derived(propNavStatuses && propNavStatuses.length > 0 ? propNavStatuses : defaultNavStatuses);

  function statusSymbol(status: QaNavCellStatus): string {
    if (status === 'correct') return '✓';
    if (status === 'wrong') return '×';
    if (status === 'current') return '●';
    if (status === 'skipped') return '−';
    return '○';
  }
</script>

<div class="qa-session" class:qa-session--compact={compact} data-testid="qa-session-view">
  {#if noData}
    <StateView
      variant="empty"
      title="Không còn câu hỏi phù hợp"
      description="Tất cả câu hỏi trong phạm vi này đã được xử lý hoặc chưa đủ điều kiện luyện tập."
      primaryLabel="Về lộ trình"
      onPrimary={onBackToRoadmap}
    />
  {:else}
    <header class="qa-session__head">
      <h1 class="t-section-title">Q&amp;A · {chapterLabel}</h1>
      <button
        type="button"
        class="qa-session__count t-tabular"
        onclick={() => onToggleNav?.(!navOpen)}
        aria-label="Mở danh sách câu hỏi"
      >
        Câu {Math.min(totalCount, currentIndex + 1)} / {totalCount}
      </button>
    </header>

    {#if activeQuestion}
      <QaTemplateRenderer
        item={activeQuestion}
        {phase}
        {selectedOptionId}
        {selectedBoolean}
        {freeText}
        {clozeAnswer}
        {selfRating}
        {onSelectOption}
        {onSelectBoolean}
        {onFreeTextChange}
        {onClozeChange}
        {onCheck}
        {onSelfRate}
        {onPrev}
        {onSkip}
        {onNext}
        {onOpenSource}
      />
    {/if}
  {/if}
</div>

{#if navOpen}
  <SidePanel title="Danh sách câu" width={320} onClose={() => onToggleNav?.(false)}>
    <div class="qa-nav" data-testid="qa-nav-panel">
      <div class="qa-nav__grid">
        {#each navStatuses as st, idx}
          <button
            type="button"
            class="qa-nav__cell qa-nav__cell--{st}"
            onclick={() => {
              onJumpTo?.(idx);
              onToggleNav?.(false);
            }}
          >
            <span class="qa-nav__num t-tabular">{idx + 1}</span>
            <span class="qa-nav__sym">{statusSymbol(st)}</span>
          </button>
        {/each}
      </div>

      <div class="qa-nav__legend t-caption t-text-muted">
        <div>✓ Đúng · × Sai · ● Đang làm</div>
        <div>− Bỏ qua · ○ Chưa làm</div>
      </div>
    </div>
  </SidePanel>
{/if}

<style>
  .qa-session {
    width: 100%;
    max-width: var(--learning-qa-max);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .qa-session__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .qa-session__head h1 {
    margin: 0;
  }

  .qa-session__count {
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--muted);
    padding: 5px 12px;
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }

  .qa-session__count:hover {
    background: var(--hover);
    color: var(--text);
  }

  .qa-nav {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .qa-nav__grid {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 8px;
  }

  .qa-nav__cell {
    height: 46px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    cursor: pointer;
    color: var(--text);
  }

  .qa-nav__cell:hover {
    background: var(--hover);
  }

  .qa-nav__cell--correct {
    border-color: var(--success);
    background: var(--success-soft);
    color: var(--success);
  }

  .qa-nav__cell--wrong {
    border-color: var(--error);
    background: var(--error-soft);
    color: var(--error);
  }

  .qa-nav__cell--current {
    border-color: var(--accent);
    background: var(--active);
    color: var(--accent);
  }

  .qa-nav__cell--skipped {
    background: var(--hover);
    color: var(--muted);
  }

  .qa-nav__num {
    font-size: 12px;
    font-weight: 600;
    line-height: 1;
  }

  .qa-nav__sym {
    font-size: 11px;
    line-height: 1;
  }

  .qa-nav__legend {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
</style>
