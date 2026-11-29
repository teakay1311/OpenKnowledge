<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import type { GameRoundData, GameTemplateId } from '../../lib/types/domain';
  import GameTemplateRenderer, { type GameVisualMode } from '../templates/GameTemplateRenderer.svelte';
  import Icon from '../primitives/Icon.svelte';

  interface Props {
    view: 'select' | 'play';
    showFourGames?: boolean;
    chapterLabel?: string;
    roundData?: GameRoundData;
    roundKey?: string;
    visualMode?: GameVisualMode;
    compact?: boolean;
    gameCounts?: Partial<Record<GameTemplateId, number>>;
    roundIndex?: number;
    totalRounds?: number;
    onSelectGame?: (templateId: GameTemplateId) => void;
    onSubmitAction?: (action: Record<string, unknown>) => boolean | null | void | Promise<boolean | null | void>;
    onAssist?: () => void | Promise<void>;
    onSkip?: () => void;
    onPause?: () => void;
    onFinish?: () => void;
    onNextRound?: () => void;
  }

  let {
    view,
    showFourGames = false,
    chapterLabel = t('Chương 1'),
    roundData,
    roundKey,
    visualMode = 'before',
    compact = false,
    gameCounts,
    roundIndex,
    totalRounds,
    onSelectGame,
    onSubmitAction,
    onAssist,
    onSkip,
    onPause,
    onFinish,
    onNextRound,
  }: Props = $props();

  const allGames = $derived<{
    id: GameTemplateId;
    title: string;
    meta: string;
    badge: string;
  }[]>([
    {
      id: 'G-T01',
      title: t('Ghép cặp'),
      meta: gameCounts?.['G-T01'] !== undefined ? t(`${gameCounts['G-T01']} bộ ghép cặp`) : t('12 cặp khả dụng'),
      badge: '1 · 2',
    },
    {
      id: 'G-T02',
      title: t('Sắp xếp'),
      meta: gameCounts?.['G-T02'] !== undefined ? t(`${gameCounts['G-T02']} bộ trình tự`) : t('4 bộ trình tự khả dụng'),
      badge: '1 2 3',
    },
    {
      id: 'G-T03',
      title: t('Tìm đáp án'),
      meta: gameCounts?.['G-T03'] !== undefined ? t(`${gameCounts['G-T03']} câu hỏi`) : t('20 câu hỏi khả dụng'),
      badge: 'A B C',
    },
    {
      id: 'G-T04',
      title: t('Hoàn thiện kiến thức'),
      meta: gameCounts?.['G-T04'] !== undefined ? t(`${gameCounts['G-T04']} câu hoàn thiện`) : t('8 câu hoàn thiện khả dụng'),
      badge: 'Prompt',
    },
  ]);

  const visibleGames = $derived(showFourGames ? allGames : allGames.slice(0, 3));
</script>

{#if view === 'select'}
  <div class="game-select" class:game-select--compact={compact} data-testid="game-selector-view">
    <header class="game-select__head">
      <h1 class="t-page-title">{t("Chọn trò chơi")}</h1>
      <p class="t-body-sm t-text-muted">{chapterLabel} {t("· Kiến thức đã học")}</p>
    </header>

    <div class="game-select__grid" class:game-select__grid--four={showFourGames}>
      {#each visibleGames as g}
        {@const count = gameCounts?.[g.id]}
        {@const unavailable = typeof count === 'number' && count <= 0}
        <button
          type="button"
          class="k-card game-card"
          disabled={unavailable}
          onclick={() => !unavailable && onSelectGame?.(g.id)}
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
          <div class="t-caption t-text-muted">{g.meta}</div>
          <div class="game-card__cta">
            {t("Bắt đầu chơi")}
            <Icon name="arrow-right" size={14} />
          </div>
        </button>
      {/each}
    </div>
  </div>
{:else if roundData}
  <div class="game-play" data-testid="game-play-view">
    {#if totalRounds && totalRounds > 1}
      <div class="t-caption t-text-muted" style="text-align: right; max-width: 880px; width: 100%; margin: 0 auto 8px;">
        {t("Vòng")} {Math.min(totalRounds, (roundIndex ?? 0) + 1)} / {totalRounds}
      </div>
    {/if}
    <GameTemplateRenderer
      data={roundData}
      {roundKey}
      mode={visualMode}
      {compact}
      {onSubmitAction}
      {onAssist}
      {onSkip}
      {onPause}
      {onFinish}
      {onNextRound}
    />
  </div>
{:else}
  <div class="game-select" data-testid="game-empty-view">
    <p class="t-body-sm t-text-muted">{t("Chưa có vòng chơi khả dụng cho trò chơi này.")}</p>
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
    transition: border-color var(--dur-hover) var(--ease-standard), background var(--dur-hover) var(--ease-standard);
  }

  .game-card:hover {
    border-color: var(--accent);
    background: var(--hover);
  }

  .game-card__preview {
    height: 64px;
    border-radius: var(--radius-sm);
    background: var(--hover);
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
    color: var(--muted);
  }

  .game-card__title {
    font-size: var(--text-card-title);
    font-weight: 600;
    color: var(--text);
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
