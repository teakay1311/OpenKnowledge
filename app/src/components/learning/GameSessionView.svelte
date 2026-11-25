<script lang="ts">
  import type { GameRoundData, GameTemplateId } from '../../lib/types/domain';
  import GameTemplateRenderer, { type GameVisualMode } from '../templates/GameTemplateRenderer.svelte';
  import Icon from '../primitives/Icon.svelte';

  interface Props {
    view: 'select' | 'play';
    showFourGames?: boolean;
    chapterLabel?: string;
    roundData?: GameRoundData;
    visualMode?: GameVisualMode;
    compact?: boolean;
    onSelectGame?: (templateId: GameTemplateId) => void;
    onPause?: () => void;
    onFinish?: () => void;
    onNextRound?: () => void;
  }

  let {
    view,
    showFourGames = false,
    chapterLabel = 'Chương 1',
    roundData,
    visualMode = 'before',
    compact = false,
    onSelectGame,
    onPause,
    onFinish,
    onNextRound,
  }: Props = $props();

  const allGames: {
    id: GameTemplateId;
    title: string;
    meta: string;
    badge: string;
  }[] = [
    { id: 'G-T01', title: 'Ghép cặp', meta: '12 cặp khả dụng', badge: '1 · 2' },
    { id: 'G-T02', title: 'Sắp xếp', meta: '4 bộ trình tự khả dụng', badge: '1 2 3' },
    { id: 'G-T03', title: 'Tìm đáp án', meta: '20 câu hỏi khả dụng', badge: 'A B C' },
    { id: 'G-T04', title: 'Hoàn thiện kiến thức', meta: '8 câu hoàn thiện khả dụng', badge: 'Prompt' },
  ];

  const visibleGames = $derived(showFourGames ? allGames : allGames.slice(0, 3));
</script>

{#if view === 'select'}
  <div class="game-select" class:game-select--compact={compact} data-testid="game-selector-view">
    <header class="game-select__head">
      <h1 class="k-page-title">Chọn trò chơi</h1>
      <p class="k-body-sm k-text-muted">{chapterLabel} · Kiến thức đã học</p>
    </header>

    <div class="game-select__grid" class:game-select__grid--four={showFourGames}>
      {#each visibleGames as g}
        <button
          type="button"
          class="k-card game-card"
          onclick={() => onSelectGame?.(g.id)}
        >
          <div class="game-card__preview" aria-hidden="true">
            {#if g.id === 'G-T01'}
              <div class="game-mini-pairs">
                <span></span><span></span>
                <span></span><span></span>
              </div>
            {:else if g.id === 'G-T02'}
              <div class="game-mini-order">
                <span>1</span><span>2</span><span>3</span>
              </div>
            {:else if g.id === 'G-T03'}
              <div class="game-mini-choices">
                <span>A</span><span>B</span><span>C</span>
              </div>
            {:else}
              <div class="game-mini-tokens">
                <span>Prompt</span><span>Context</span><span>Output</span>
              </div>
            {/if}
          </div>

          <div class="game-card__title">{g.title}</div>
          <div class="k-caption k-text-muted">{g.meta}</div>
          <div class="game-card__cta">
            Bắt đầu chơi
            <Icon name="arrow-right" size={14} />
          </div>
        </button>
      {/each}
    </div>
  </div>
{:else if roundData}
  <div class="game-play" data-testid="game-play-view">
    <GameTemplateRenderer
      data={roundData}
      mode={visualMode}
      {compact}
      {onPause}
      {onFinish}
      {onNextRound}
    />
  </div>
{/if}

<style>
  .game-select {
    width: 100%;
    max-width: 820px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding-top: 8px;
  }

  .game-select__head h1 {
    margin: 0 0 4px;
  }

  .game-select__head p {
    margin: 0;
  }

  .game-select__grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 16px;
  }

  .game-select__grid--four {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .game-select--compact .game-select__grid {
    grid-template-columns: 1fr;
  }

  .game-card {
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: left;
    cursor: pointer;
    transition: border-color var(--dur-fast) var(--ease-standard), background var(--dur-fast) var(--ease-standard);
  }

  .game-card:hover {
    border-color: var(--accent);
    background: var(--surface-hover);
  }

  .game-card__preview {
    height: 64px;
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 6px;
  }

  .game-mini-pairs {
    display: grid;
    grid-template-columns: 36px 36px;
    gap: 6px 14px;
  }

  .game-mini-pairs span {
    height: 12px;
    border-radius: 3px;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .game-mini-order,
  .game-mini-choices,
  .game-mini-tokens {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .game-mini-order span,
  .game-mini-choices span,
  .game-mini-tokens span {
    padding: 3px 8px;
    border-radius: 4px;
    background: var(--surface);
    border: 1px solid var(--border);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .game-card__title {
    font-size: var(--font-h3);
    font-weight: 600;
    color: var(--text-primary);
  }

  .game-card__cta {
    margin-top: auto;
    padding-top: 8px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    font-weight: 500;
    color: var(--accent);
  }

  .game-play {
    width: 100%;
    max-width: var(--learning-slide-max);
  }
</style>
