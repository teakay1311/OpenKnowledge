<script lang="ts">
  import type { TopicItem } from '../../lib/types/domain';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import SidePanel from '../primitives/SidePanel.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';

  export type ResultSessionVariant = 'slide' | 'flash' | 'qa' | 'game' | 'partial';

  export interface RealSessionResultSummary {
    total: number;
    processedCount?: number;
    correct: number;
    wrong: number;
    skipped: number;
    assisted: number;
    accuracyPercent?: number | null;
    canUndoLast?: boolean;
    durationMinutes?: number;
    detailItems?: { id: string; text: string; correct: boolean }[];
  }

  interface Props {
    view: 'result-session' | 'result-progress' | 'total-review';
    variant?: ResultSessionVariant;
    isPartial?: boolean;
    topic?: TopicItem;
    chapterIndex?: number;
    sessionSummary?: RealSessionResultSummary | null;
    detailOpen?: boolean;
    onPrimaryAction?: () => void;
    onSecondaryAction?: () => void;
    onUndoLastCard?: () => void;
    onToggleDetail?: (open: boolean) => void;
    onBackToLearning?: () => void;
    onNextChapter?: () => void;
    onStartPractice?: (kind: 'flashcard' | 'qa' | 'game') => void;
  }

  let {
    view,
    variant = 'qa',
    isPartial = false,
    topic,
    chapterIndex = 0,
    sessionSummary = null,
    detailOpen = false,
    onPrimaryAction,
    onSecondaryAction,
    onUndoLastCard,
    onToggleDetail,
    onBackToLearning,
    onNextChapter,
    onStartPractice,
  }: Props = $props();

  let detailFilter = $state<'all' | 'correct' | 'wrong'>('all');

  $effect(() => {
    void view;
    void sessionSummary;
    void detailOpen;
    detailFilter = 'all';
  });

  const activeChapter = $derived(topic?.chapters[chapterIndex] ?? topic?.chapters[0]);
  const chTitle = $derived(activeChapter?.title ?? 'Chương 1');
  const chDoneLessons = $derived(
    topic ? (activeChapter?.lessons.filter((l) => l.completed).length ?? 0) : 3,
  );
  const chTotalLessons = $derived(topic ? (activeChapter?.lessons.length ?? 0) : 3);
  const topicDoneChapters = $derived(
    topic?.chapters.filter((c) => c.summaryCompleted && c.lessons.every((l) => l.completed)).length ?? 1,
  );
  const eligibleFlashcards = $derived(topic?.flashcards.filter(item => item.practiceEligible === true) ?? []);
  const eligibleQuestions = $derived(topic?.questions.filter(item => item.practiceEligible === true) ?? []);
  const eligibleGames = $derived(topic?.games?.filter(item => item.practiceEligible === true) ?? []);
  const topicTotalChapters = $derived(topic?.chapters.length ?? 3);
  const chFlashcardCount = $derived(
    activeChapter
      ? (activeChapter.flashcardCount ??
        (topic?.flashcards.filter((f) => !f.chapterId || f.chapterId === activeChapter.id).length ?? 0))
      : (topic?.flashcards.length ?? 0),
  );
  const chQaCount = $derived(
    activeChapter
      ? (activeChapter.qaCount ??
        (topic?.questions.filter((q) => !q.chapterId || q.chapterId === activeChapter.id).length ?? 0))
      : (topic?.questions.length ?? 0),
  );
  const chGameCount = $derived(
    activeChapter
      ? (activeChapter.gameCount ??
        ((topic?.games ?? []).filter((g) => !g.chapterId || g.chapterId === activeChapter.id).length ?? 0))
      : ((topic?.games ?? []).length ?? 0),
  );

  const sessionMeta = $derived.by(() => {
    const sub = `${topic?.title ?? 'Chủ đề'} · ${chTitle}`;
    if (variant === 'slide') {
      const slideDone = activeChapter?.lessons.reduce((s, l) => s + l.slideCount, 0) ?? 8;
      return {
        title: 'Đã hoàn thành bài học',
        subtitle: sub,
        stats: [
          { value: `${slideDone}/${slideDone}`, label: 'Slide đã xem' },
          { value: `${sessionSummary?.durationMinutes ?? 6} phút`, label: 'Thời gian học' },
          { value: `${topic?.completedLessons ?? 3}/${topic?.validLessons ?? 9}`, label: 'Tiến độ chủ đề' },
        ],
        primary: 'Học bài tiếp theo',
        secondary: 'Ôn lại kiến thức',
      };
    }
    if (variant === 'partial' || isPartial) {
      const total = sessionSummary ? sessionSummary.total : 10;
      const processed = sessionSummary ? (sessionSummary.processedCount ?? (sessionSummary.correct + sessionSummary.wrong)) : 6;
      const ok = sessionSummary ? sessionSummary.correct : 4;
      const rem = Math.max(0, total - processed);
      return {
        title: 'Kết quả phần đã học',
        subtitle: sub,
        stats: [
          { value: `${processed}/${total}`, label: 'Đã xử lý' },
          { value: processed > 0 ? `${ok}/${processed}` : '—', label: 'Đúng độc lập' },
          { value: String(rem), label: 'Chưa xử lý' },
        ],
        primary: variant === 'flash' ? 'Tiếp tục ôn tập' : variant === 'game' ? 'Chơi lại' : 'Làm lại câu sai',
        secondary: 'Quay về Học tập',
      };
    }
    if (variant === 'flash') {
      const processed = sessionSummary ? (sessionSummary.processedCount ?? sessionSummary.total) : 12;
      const goodEasy = sessionSummary ? sessionSummary.correct : 9;
      const againHard = sessionSummary ? sessionSummary.wrong : 3;
      return {
        title: 'Hoàn thành phiên ghi nhớ',
        subtitle: sub,
        stats: [
          { value: String(processed), label: 'Thẻ đã đánh giá' },
          { value: String(goodEasy), label: 'Tốt hoặc dễ' },
          { value: String(againHard), label: 'Quên hoặc khó' },
        ],
        primary: 'Tiếp tục ôn tập',
        secondary: 'Xem thẻ cần luyện thêm',
      };
    }
    if (variant === 'game') {
      const total = sessionSummary ? sessionSummary.total : 5;
      const processed = sessionSummary ? (sessionSummary.processedCount ?? total) : 5;
      const ok = sessionSummary ? sessionSummary.correct : 4;
      const retry = sessionSummary ? sessionSummary.wrong : 1;
      return {
        title: 'Hoàn thành trò chơi',
        subtitle: sub,
        stats: [
          { value: `${processed}/${total}`, label: 'Vòng đã chơi' },
          { value: `${ok}/${total}`, label: 'Đúng lần đầu' },
          { value: String(retry), label: 'Cần luyện lại' },
        ],
        primary: 'Chơi lại',
        secondary: 'Chọn trò chơi khác',
      };
    }
    const total = sessionSummary ? sessionSummary.total : 10;
    const ok = sessionSummary ? sessionSummary.correct : 8;
    const wrong = sessionSummary ? sessionSummary.wrong : 2;
    const pctLabel =
      sessionSummary && sessionSummary.accuracyPercent !== undefined
        ? (sessionSummary.accuracyPercent === null ? '—' : `${sessionSummary.accuracyPercent}%`)
        : `${total > 0 ? Math.round((ok / total) * 100) : 0}%`;
    return {
      title: 'Hoàn thành kiểm tra kiến thức',
      subtitle: sub,
      stats: [
        { value: `${ok}/${total}`, label: 'Trả lời đúng' },
        { value: pctLabel, label: 'Độ chính xác' },
        { value: String(wrong), label: 'Câu cần luyện lại' },
      ],
      primary: 'Làm lại câu sai',
      secondary: 'Bắt đầu phiên mới',
    };
  });

  const defaultDetailItems = [
    { id: 'q1', text: 'Prompt có chức năng gì?', correct: true },
    { id: 'q2', text: 'Few-shot Prompting là gì?', correct: false },
    { id: 'q3', text: 'Context là gì?', correct: true },
    { id: 'q4', text: 'Zero-shot sử dụng bao nhiêu ví dụ?', correct: false },
  ];

  const isReadingResult = $derived(variant === 'slide' || view === 'result-progress');
  const detailItems = $derived.by(() => {
    if (sessionSummary?.detailItems && sessionSummary.detailItems.length > 0) {
      return sessionSummary.detailItems;
    }
    if (variant === 'slide' && activeChapter?.lessons.length) {
      return activeChapter.lessons.map((les) => ({
        id: les.id,
        text: `${les.title} (${les.slideCount} Slide)`,
        correct: les.completed,
      }));
    }
    if (view === 'result-progress' && topic) {
      return topic.chapters.flatMap((ch) =>
        ch.lessons.map((les) => ({
          id: les.id,
          text: `${ch.title} · ${les.title}`,
          correct: les.completed,
        })),
      );
    }
    return topic ? [] : defaultDetailItems;
  });

  const detailPrimaryLabel = $derived.by(() => {
    if (view === 'result-progress') return chapterIndex + 1 < (topic?.chapters.length ?? 0) ? 'Sang chương tiếp theo' : 'Tổng ôn';
    if (variant === 'slide') return 'Học bài tiếp theo';
    if (variant === 'flash') return 'Tiếp tục ôn tập';
    if (variant === 'game') return 'Chơi lại';
    return 'Làm lại các câu sai';
  });

  const availableProgressPractice = $derived.by<{ kind: 'game' | 'qa' | 'flashcard'; label: string } | null>(() => {
    if (!topic) return { kind: 'game', label: 'Tiếp tục Mini Game' };
    if (eligibleGames.some(item => !activeChapter || item.chapterId === activeChapter.id)) return { kind: 'game', label: 'Tiếp tục Mini Game' };
    if (eligibleQuestions.some(item => !activeChapter || item.chapterId === activeChapter.id)) return { kind: 'qa', label: 'Tiếp tục Q&A' };
    if (eligibleFlashcards.some(item => !activeChapter || item.chapterId === activeChapter.id)) return { kind: 'flashcard', label: 'Tiếp tục Flashcard' };
    return null;
  });

  const filteredDetails = $derived(
    detailItems.filter((item) => {
      if (detailFilter === 'correct') return item.correct;
      if (detailFilter === 'wrong') return !item.correct;
      return true;
    }),
  );
</script>

{#if view === 'result-session'}
  <div class="res-session" data-testid="result-session-view">
    <div class="res-session__icon" aria-hidden="true">
      <Icon name="check" size={24} />
    </div>
    <h1 class="t-page-title">{sessionMeta.title}</h1>
    <p class="t-body-sm t-text-muted">{sessionMeta.subtitle}</p>

    <div class="res-session__stats">
      {#each sessionMeta.stats as stat}
        <div class="k-card res-stat">
          <div class="res-stat__val t-tabular">{stat.value}</div>
          <div class="t-caption t-text-muted">{stat.label}</div>
        </div>
      {/each}
    </div>

    {#if variant === 'flash' && sessionSummary?.canUndoLast !== false}
      <div class="k-card res-undo-banner">
        <div>
          <div class="res-undo-banner__title">Hoàn tác lượt cuối</div>
          <div class="t-caption t-text-muted">Nếu còn hợp lệ</div>
        </div>
        <Button variant="secondary" size="sm" onclick={onUndoLastCard}>
          <Icon name="rotate-ccw" size={14} />
          Hoàn tác
        </Button>
      </div>
    {/if}

    <div class="res-session__actions">
      <Button variant="primary" onclick={onPrimaryAction}>{sessionMeta.primary}</Button>
      <Button variant="secondary" onclick={onSecondaryAction}>{sessionMeta.secondary}</Button>
    </div>

    <div class="res-session__links">
      <Button variant="ghost" size="sm" onclick={() => onToggleDetail?.(true)}>Xem chi tiết</Button>
      {#if sessionMeta.secondary !== 'Quay về Học tập'}
        <Button variant="ghost" size="sm" onclick={onBackToLearning}>Quay về Học tập</Button>
      {/if}
    </div>
  </div>
{:else if view === 'result-progress'}
  <div class="res-progress" data-testid="result-progress-view">
    <header class="res-progress__head">
      <h1 class="t-page-title">Kết quả {chTitle.toLowerCase()}</h1>
      <p class="t-body-sm t-text-muted">{topic?.title ?? 'Chủ đề'} · {chTitle}</p>
    </header>

    <div class="res-progress__cards">
      <div class="k-card res-progress__kpi">
        <div class="t-caption t-text-muted">Tiếp nhận kiến thức</div>
        <div class="res-progress__kpi-val t-tabular">
          {topic?.completedLessons ?? 3}/{topic?.validLessons ?? 9} bài · {topicDoneChapters}/{topicTotalChapters} chương
        </div>
      </div>
      <div class="k-card res-progress__kpi">
        <div class="t-caption t-text-muted">Hình thức ôn luyện khả dụng</div>
        <div class="res-progress__kpi-val t-tabular">
          {(chFlashcardCount > 0 ? 1 : 0) + (chQaCount > 0 ? 1 : 0) + (chGameCount > 0 ? 1 : 0)}/3 hình thức
        </div>
      </div>
    </div>

    <section class="k-card res-progress__table">
      <div class="res-progress__table-head">Kết quả</div>
      <div class="res-progress__row">
        <span>Bài học</span>
        <span class="t-body-sm t-text-muted">{chDoneLessons}/{chTotalLessons} bài hoàn thành</span>
      </div>
      <div class="res-progress__row">
        <span>Flashcard</span>
        <span class="t-body-sm t-text-muted">
          {topic ? (chFlashcardCount > 0 ? `${chFlashcardCount} thẻ khả dụng` : 'Chưa luyện') : '12 thẻ đã đánh giá'}
        </span>
      </div>
      <div class="res-progress__row">
        <span>Q&amp;A</span>
        <span class="t-body-sm t-text-muted">
          {topic ? (chQaCount > 0 ? `${chQaCount} câu hỏi khả dụng` : 'Chưa luyện') : '8/10 câu đúng độc lập'}
        </span>
      </div>
      <div class="res-progress__row">
        <span>Mini Game</span>
        <span class="t-body-sm t-text-muted">
          {topic && chGameCount > 0 ? `${chGameCount} vòng khả dụng` : 'Chưa luyện'}
        </span>
      </div>
    </section>

    <footer class="res-progress__footer">
      <div class="res-progress__footer-left">
        <Button variant="ghost" onclick={onSecondaryAction}>Học lại</Button>
        <Button variant="ghost" onclick={() => onToggleDetail?.(true)}>Xem chi tiết</Button>
      </div>
      <div class="res-progress__footer-right">
        <Button variant="secondary" onclick={onNextChapter ?? onBackToLearning}>Sang chương tiếp theo</Button>
        <Button
          variant="primary"
          disabled={!availableProgressPractice}
          onclick={() => {
            if (availableProgressPractice) onStartPractice?.(availableProgressPractice.kind);
          }}
        >
          {availableProgressPractice?.label ?? 'Chưa có bài ôn luyện'}
        </Button>
      </div>
    </footer>
  </div>
{:else}
  <div class="total-review" data-testid="total-review-view">
    <header class="total-review__head">
      {#if onBackToLearning}
        <div>
          <Button variant="ghost" size="sm" onclick={onBackToLearning}>
            <Icon name="arrow-left" size={14} />
            Quay về Học tập
          </Button>
        </div>
      {/if}
      <h1 class="t-page-title">Tổng ôn {topic?.title ?? 'Chủ đề'}</h1>
      <p class="t-body-sm t-text-muted">Phạm vi: {topicDoneChapters}/{topicTotalChapters} chương đã hoàn thành phần đọc</p>
    </header>

    <section class="total-review__section">
      <h2 class="t-section-title">Phạm vi kiến thức</h2>
      <div class="k-card total-review__list">
        {#if topic && topic.chapters.length > 0}
          {#each topic.chapters as ch, idx}
            {@const eligible = ch.summaryCompleted && ch.lessons.every((l) => l.completed)}
            <div class="total-review__row" class:total-review__row--bordered={idx > 0}>
              <div class="total-review__ch" class:t-text-muted={!eligible}>
                <span class="total-review__mark" class:total-review__mark--done={eligible}>{eligible ? '✓' : '○'}</span>
                <span>{ch.title}</span>
              </div>
              {#if eligible}
                <StatusBadge tone="success" label="Được ôn" />
              {:else}
                <span class="t-caption t-text-muted">Chưa học xong</span>
              {/if}
            </div>
          {/each}
        {:else}
          <div class="total-review__row">
            <div class="total-review__ch">
              <span class="total-review__mark total-review__mark--done">✓</span>
              <span>Chương 1. Kiến thức nền tảng</span>
            </div>
            <StatusBadge tone="success" label="Được ôn" />
          </div>
          <div class="total-review__row total-review__row--bordered">
            <div class="total-review__ch t-text-muted">
              <span class="total-review__mark">○</span>
              <span>Chương 2. Kỹ thuật Prompt</span>
            </div>
            <span class="t-caption t-text-muted">Chưa học xong</span>
          </div>
          <div class="total-review__row total-review__row--bordered">
            <div class="total-review__ch t-text-muted">
              <span class="total-review__mark">○</span>
              <span>Chương 3. Ứng dụng thực tế</span>
            </div>
            <span class="t-caption t-text-muted">Chưa học xong</span>
          </div>
        {/if}
      </div>
    </section>

    <section class="total-review__section">
      <h2 class="t-section-title">Ôn luyện</h2>
      <div class="k-card total-review__list">
        <button
          type="button"
          class="total-review__action"
          disabled={Boolean(topic && eligibleFlashcards.length === 0)}
          onclick={() => onStartPractice?.('flashcard')}
        >
          <span>Ôn Flashcard</span>
          <span class="total-review__action-meta">
            {topic ? `${eligibleFlashcards.length} thẻ` : '12 thẻ'} <Icon name="chevron-right" size={14} />
          </span>
        </button>
        <button
          type="button"
          class="total-review__action total-review__row--bordered"
          disabled={Boolean(topic && eligibleQuestions.length === 0)}
          onclick={() => onStartPractice?.('qa')}
        >
          <span>Kiểm tra tổng hợp</span>
          <span class="total-review__action-meta">
            {topic ? `${eligibleQuestions.length} câu` : '10 câu'} <Icon name="chevron-right" size={14} />
          </span>
        </button>
        <button
          type="button"
          class="total-review__action total-review__row--bordered"
          disabled={Boolean(topic && eligibleGames.length === 0)}
          onclick={() => onStartPractice?.('game')}
        >
          <span>Mini Game tổng hợp</span>
          <span class="total-review__action-meta">
            {topic ? `${eligibleGames.length} vòng` : '3 loại game'} <Icon name="chevron-right" size={14} />
          </span>
        </button>
      </div>
    </section>
  </div>
{/if}

{#if detailOpen}
  <SidePanel title="Chi tiết kết quả phiên" width={640} onClose={() => onToggleDetail?.(false)}>
    <div class="res-detail" data-testid="result-detail-panel">
      <div class="res-detail__bar">
        <span class="t-body-sm t-text-muted t-tabular">
          Tất cả {detailItems.length} · {isReadingResult ? 'Hoàn thành' : 'Đúng'} {detailItems.filter((i) => i.correct).length} · {isReadingResult ? 'Chưa hoàn thành' : 'Sai'} {detailItems.filter((i) => !i.correct).length}
        </span>
        <div class="res-detail__filters" role="group" aria-label="Bộ lọc kết quả">
          <Button variant={detailFilter === 'all' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'all'; }}>Tất cả</Button>
          <Button variant={detailFilter === 'correct' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'correct'; }}>{isReadingResult ? 'Hoàn thành' : 'Đúng'}</Button>
          <Button variant={detailFilter === 'wrong' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'wrong'; }}>{isReadingResult ? 'Chưa hoàn thành' : 'Sai'}</Button>
        </div>
      </div>

      <div class="res-detail__list">
        {#each filteredDetails as item}
          <div class="res-detail__row">
            <div class="res-detail__q">
              <span class="res-detail__mark" class:res-detail__mark--ok={item.correct} class:res-detail__mark--err={!item.correct}>
                {item.correct ? '✓' : '×'}
              </span>
              <span>{item.text}</span>
            </div>
            <span class="t-caption" class:res-detail__mark--ok={item.correct} class:res-detail__mark--err={!item.correct}>
              {isReadingResult ? (item.correct ? 'Hoàn thành' : 'Chưa hoàn thành') : (item.correct ? 'Đúng' : 'Sai')}
            </span>
          </div>
        {/each}
      </div>

      <footer class="res-detail__footer">
        <Button variant="secondary" onclick={() => onToggleDetail?.(false)}>Đóng</Button>
        <Button variant="primary" onclick={view === 'result-progress' ? onNextChapter : onPrimaryAction}>{detailPrimaryLabel}</Button>
      </footer>
    </div>
  </SidePanel>
{/if}

<style>
  .res-session {
    width: 100%;
    max-width: 680px;
    padding-top: 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 14px;
  }

  .res-session__icon {
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--success-soft);
    color: var(--success);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .res-session h1,
  .res-session p {
    margin: 0;
  }

  .res-session__stats {
    width: 100%;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
    margin: 8px 0;
  }

  .res-stat {
    padding: 18px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .res-stat__val {
    font-size: 26px;
    font-weight: 600;
    color: var(--text);
  }

  .res-undo-banner {
    width: 100%;
    padding: 12px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    text-align: left;
  }

  .res-undo-banner__title {
    font-size: var(--text-body);
    font-weight: 500;
    color: var(--text);
  }

  .res-session__actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 4px;
  }

  .res-session__links {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .res-progress,
  .total-review {
    width: 100%;
    max-width: 760px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .res-progress__head h1,
  .res-progress__head p,
  .total-review__head h1,
  .total-review__head p {
    margin: 0 0 4px;
  }

  .res-progress__cards {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }

  .res-progress__kpi {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .res-progress__kpi-val {
    font-size: var(--text-section-title);
    font-weight: 600;
    color: var(--text);
  }

  .res-progress__table {
    padding: 0;
    overflow: hidden;
  }

  .res-progress__table-head {
    padding: 12px 18px;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
    background: var(--hover);
    border-bottom: 1px solid var(--border);
  }

  .res-progress__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 13px 18px;
    border-top: 1px solid var(--border);
    font-size: var(--text-body);
    color: var(--text);
  }

  .res-progress__footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .res-progress__footer-left,
  .res-progress__footer-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .total-review__section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .total-review__section h2 {
    margin: 0;
  }

  .total-review__list {
    padding: 0;
    overflow: hidden;
  }

  .total-review__row,
  .total-review__action {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    font-size: var(--text-body);
    color: var(--text);
  }

  .total-review__action {
    border: none;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-weight: 500;
  }

  .total-review__action:hover {
    background: var(--hover);
  }

  .total-review__row--bordered {
    border-top: 1px solid var(--border);
  }

  .total-review__ch {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 500;
  }

  .total-review__mark {
    width: 16px;
    text-align: center;
  }

  .total-review__mark--done {
    color: var(--success);
  }

  .total-review__action-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 13px;
  }

  .res-detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .res-detail__bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .res-detail__filters {
    display: flex;
    gap: 4px;
  }

  .res-detail__list {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    overflow: hidden;
  }

  .res-detail__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    background: var(--surface);
    border-top: 1px solid var(--border);
  }

  .res-detail__row:first-child {
    border-top: none;
  }

  .res-detail__q {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-body);
    color: var(--text);
  }

  .res-detail__mark--ok {
    color: var(--success);
    font-weight: 600;
  }

  .res-detail__mark--err {
    color: var(--error);
    font-weight: 600;
  }

  .res-detail__footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 8px;
  }
</style>
