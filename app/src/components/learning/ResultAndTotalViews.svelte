<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import type { TopicItem } from '../../lib/types/domain';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import SidePanel from '../primitives/SidePanel.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';

  export type ResultSessionVariant = 'slide' | 'flash' | 'qa' | 'game' | 'partial';

  export interface RealSessionResultSummary {
    total: number;
    processedCount?: number;
    gradedCount?: number;
    correct: number;
    wrong: number;
    skipped: number;
    assisted: number;
    accuracyPercent?: number | null;
    canUndoLast?: boolean;
    practicedCount?: number;
    durationMinutes?: number;
    detailItems?: { id: string; text: string; correct: boolean | null; status?: string }[];
  }

  interface Props {
    view: 'result-session' | 'result-progress' | 'total-review';
    variant?: ResultSessionVariant;
    isPartial?: boolean;
    topic?: TopicItem;
    chapterIndex?: number;
    sessionSummary?: RealSessionResultSummary | null;
    detailOpen?: boolean;
    needsPracticeFilter?: boolean;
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
    needsPracticeFilter = false,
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
    detailFilter = needsPracticeFilter ? 'wrong' : 'all';
  });

  const activeChapter = $derived(topic?.chapters[chapterIndex]);
  const chTitle = $derived(activeChapter?.title ?? t('Chương 1'));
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
    const sub = [topic?.title ?? t('Chủ đề'), activeChapter?.title ?? (!topic ? chTitle : null)].filter(Boolean).join(' · ');
    if (variant === 'slide') {
      const slideDone = activeChapter?.lessons.reduce((s, l) => s + l.slideCount, 0) ?? 8;
      return {
        title: t('Đã hoàn thành bài học'),
        subtitle: sub,
        stats: [
          { value: `${slideDone}/${slideDone}`, label: t('Slide đã xem') },
          { value: t(`${sessionSummary?.durationMinutes ?? 6} phút`), label: t('Thời gian học') },
          { value: `${topic?.completedLessons ?? 3}/${topic?.validLessons ?? 9}`, label: t('Tiến độ chủ đề') },
        ],
        primary: t('Học bài tiếp theo'),
        secondary: t('Ôn lại kiến thức'),
      };
    }
    if (variant === 'partial' || isPartial) {
      const total = sessionSummary ? sessionSummary.total : 10;
      const processed = sessionSummary ? (sessionSummary.processedCount ?? (sessionSummary.correct + sessionSummary.wrong)) : 6;
      const ok = sessionSummary ? sessionSummary.correct : 4;
      const rem = Math.max(0, total - processed);
      return {
        title: t('Kết quả phần đã học'),
        subtitle: sub,
        stats: [
          { value: `${processed}/${total}`, label: t('Đã xử lý') },
          { value: processed > 0 ? `${ok}/${processed}` : '—', label: t('Đúng độc lập') },
          { value: String(rem), label: t('Chưa xử lý') },
        ],
        primary: variant === 'flash' ? t('Tiếp tục ôn tập') : variant === 'game' ? t('Chơi lại') : t('Làm lại câu sai'),
        secondary: t('Quay về Học tập'),
      };
    }
    if (variant === 'flash') {
      const processed = sessionSummary ? (sessionSummary.gradedCount ?? sessionSummary.processedCount ?? sessionSummary.total) : 12;
      const goodEasy = sessionSummary ? sessionSummary.correct : 9;
      const againHard = sessionSummary ? sessionSummary.wrong : 3;
      return {
        title: t('Hoàn thành phiên ghi nhớ'),
        subtitle: sub,
        stats: [
          { value: String(processed), label: t('Thẻ đã đánh giá') },
          ...(sessionSummary?.practicedCount ? [{ value: String(sessionSummary.practicedCount), label: t('Thẻ đã luyện') }] : []),
          { value: String(goodEasy), label: t('Tốt hoặc dễ') },
          { value: String(againHard), label: t('Quên hoặc khó') },
        ],
        primary: t('Tiếp tục ôn tập'),
        secondary: t('Xem thẻ cần luyện thêm'),
      };
    }
    if (variant === 'game') {
      const total = sessionSummary ? sessionSummary.total : 5;
      const processed = sessionSummary ? (sessionSummary.processedCount ?? total) : 5;
      const ok = sessionSummary ? sessionSummary.correct : 4;
      const retry = sessionSummary ? sessionSummary.wrong : 1;
      return {
        title: t('Hoàn thành trò chơi'),
        subtitle: sub,
        stats: [
          { value: `${processed}/${total}`, label: t('Vòng đã chơi') },
          { value: `${ok}/${total}`, label: t('Đúng lần đầu') },
          { value: String(retry), label: t('Cần luyện lại') },
        ],
        primary: t('Chơi lại'),
        secondary: t('Chọn trò chơi khác'),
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
      title: t('Hoàn thành kiểm tra kiến thức'),
      subtitle: sub,
      stats: [
        { value: `${ok}/${total}`, label: t('Trả lời đúng') },
        { value: pctLabel, label: t('Độ chính xác') },
        { value: String(wrong), label: t('Câu cần luyện lại') },
      ],
      primary: t('Làm lại câu sai'),
      secondary: t('Bắt đầu phiên mới'),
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
    if (view === 'result-progress') return chapterIndex + 1 < (topic?.chapters.length ?? 0) ? t('Sang chương tiếp theo') : t('Tổng ôn');
    if (variant === 'slide') return t('Học bài tiếp theo');
    if (variant === 'flash') return t('Tiếp tục ôn tập');
    if (variant === 'game') return t('Chơi lại');
    return t('Làm lại các câu sai');
  });

  const availableProgressPractice = $derived.by<{ kind: 'game' | 'qa' | 'flashcard'; label: string } | null>(() => {
    if (!topic) return { kind: 'game', label: t('Tiếp tục Mini Game') };
    if (eligibleGames.some(item => !activeChapter || item.chapterId === activeChapter.id)) return { kind: 'game', label: t('Tiếp tục Mini Game') };
    if (eligibleQuestions.some(item => !activeChapter || item.chapterId === activeChapter.id)) return { kind: 'qa', label: t('Tiếp tục Q&A') };
    if (eligibleFlashcards.some(item => !activeChapter || item.chapterId === activeChapter.id)) return { kind: 'flashcard', label: t('Tiếp tục Flashcard') };
    return null;
  });

  const emptyRetry = $derived(variant === 'qa' && sessionSummary?.wrong === 0);
  const wrongLabel = $derived(isReadingResult ? t('Chưa hoàn thành') : variant === 'flash' ? t('Quên hoặc khó') : t('Sai'));
  const correctLabel = $derived(isReadingResult ? t('Hoàn thành') : variant === 'flash' ? t('Tốt hoặc dễ') : t('Đúng'));
  const filteredDetails = $derived(
    detailItems.filter((item) => {
      if (detailFilter === 'correct') return item.correct;
      if (detailFilter === 'wrong') return item.correct === false;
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
          <div class="res-undo-banner__title">{t("Hoàn tác lượt cuối")}</div>
          <div class="t-caption t-text-muted">{t("Nếu còn hợp lệ")}</div>
        </div>
        <Button variant="secondary" size="sm" onclick={onUndoLastCard}>
          <Icon name="rotate-ccw" size={14} />
          {t("Hoàn tác")}
        </Button>
      </div>
    {/if}

    <div class="res-session__actions">
      <Button variant="primary" disabled={emptyRetry} title={emptyRetry ? t('Không còn nội dung phù hợp') : undefined} onclick={onPrimaryAction}>{sessionMeta.primary}</Button>
      <Button variant="secondary" onclick={onSecondaryAction}>{sessionMeta.secondary}</Button>
    </div>

    <div class="res-session__links">
      <Button variant="ghost" size="sm" onclick={() => onToggleDetail?.(true)}>{t("Xem chi tiết")}</Button>
      {#if sessionMeta.secondary !== t('Quay về Học tập')}
        <Button variant="ghost" size="sm" onclick={onBackToLearning}>{t("Quay về Học tập")}</Button>
      {/if}
    </div>
  </div>
{:else if view === 'result-progress'}
  <div class="res-progress" data-testid="result-progress-view">
    <header class="res-progress__head">
      <h1 class="t-page-title">{t("Kết quả")} {chTitle.toLowerCase()}</h1>
      <p class="t-body-sm t-text-muted">{topic?.title ?? t('Chủ đề')} · {chTitle}</p>
    </header>

    <div class="res-progress__cards">
      <div class="k-card res-progress__kpi">
        <div class="t-caption t-text-muted">{t("Tiếp nhận kiến thức")}</div>
        <div class="res-progress__kpi-val t-tabular">
          {topic?.completedLessons ?? 3}/{topic?.validLessons ?? 9} {t("bài ·")} {topicDoneChapters}/{topicTotalChapters} {t("chương")}
        </div>
      </div>
      <div class="k-card res-progress__kpi">
        <div class="t-caption t-text-muted">{t("Hình thức ôn luyện khả dụng")}</div>
        <div class="res-progress__kpi-val t-tabular">
          {(chFlashcardCount > 0 ? 1 : 0) + (chQaCount > 0 ? 1 : 0) + (chGameCount > 0 ? 1 : 0)}{t("/3 hình thức")}
        </div>
      </div>
    </div>

    <section class="k-card res-progress__table">
      <div class="res-progress__table-head">{t("Kết quả")}</div>
      <div class="res-progress__row">
        <span>{t("Bài học")}</span>
        <span class="t-body-sm t-text-muted">{chDoneLessons}/{chTotalLessons} {t("bài hoàn thành")}</span>
      </div>
      <div class="res-progress__row">
        <span>Flashcard</span>
        <span class="t-body-sm t-text-muted">
          {topic ? (chFlashcardCount > 0 ? t(`${chFlashcardCount} thẻ khả dụng`) : t('Chưa luyện')) : t('12 thẻ đã đánh giá')}
        </span>
      </div>
      <div class="res-progress__row">
        <span>Q&amp;A</span>
        <span class="t-body-sm t-text-muted">
          {topic ? (chQaCount > 0 ? t(`${chQaCount} câu hỏi khả dụng`) : t('Chưa luyện')) : t('8/10 câu đúng độc lập')}
        </span>
      </div>
      <div class="res-progress__row">
        <span>Mini Game</span>
        <span class="t-body-sm t-text-muted">
          {topic && chGameCount > 0 ? t(`${chGameCount} vòng khả dụng`) : t('Chưa luyện')}
        </span>
      </div>
    </section>

    <footer class="res-progress__footer">
      <div class="res-progress__footer-left">
        <Button variant="ghost" onclick={onSecondaryAction}>{t("Học lại")}</Button>
        <Button variant="ghost" onclick={() => onToggleDetail?.(true)}>{t("Xem chi tiết")}</Button>
      </div>
      <div class="res-progress__footer-right">
        <Button variant="secondary" onclick={onNextChapter ?? onBackToLearning}>{t("Sang chương tiếp theo")}</Button>
        <Button
          variant="primary"
          disabled={!availableProgressPractice}
          onclick={() => {
            if (availableProgressPractice) onStartPractice?.(availableProgressPractice.kind);
          }}
        >
          {availableProgressPractice?.label ?? t('Chưa có bài ôn luyện')}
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
            {t("Quay về Học tập")}
          </Button>
        </div>
      {/if}
      <h1 class="t-page-title">{t("Tổng ôn")} {topic?.title ?? t('Chủ đề')}</h1>
      <p class="t-body-sm t-text-muted">{t("Phạm vi:")} {topicDoneChapters}/{topicTotalChapters} {t("chương đã hoàn thành phần đọc")}</p>
    </header>

    <section class="total-review__section">
      <h2 class="t-section-title">{t("Phạm vi kiến thức")}</h2>
      <div class="k-card total-review__list">
        {#if topic}
          {#each topic.chapters as ch, idx}
            {@const eligible = ch.summaryCompleted && ch.lessons.every((l) => l.completed)}
            <div class="total-review__row" class:total-review__row--bordered={idx > 0}>
              <div class="total-review__ch" class:t-text-muted={!eligible}>
                <span class="total-review__mark" class:total-review__mark--done={eligible}>{eligible ? '✓' : '○'}</span>
                <span>{ch.title}</span>
              </div>
              {#if eligible}
                <StatusBadge tone="success" label={t("Được ôn")} />
              {:else}
                <span class="t-caption t-text-muted">{t("Chưa học xong")}</span>
              {/if}
            </div>
          {:else}
            <div class="total-review__row t-body-sm t-text-muted">{t('Chưa có chương')}</div>
          {/each}
        {:else}
          <div class="total-review__row">
            <div class="total-review__ch">
              <span class="total-review__mark total-review__mark--done">✓</span>
              <span>Chương 1. Kiến thức nền tảng</span>
            </div>
            <StatusBadge tone="success" label={t("Được ôn")} />
          </div>
          <div class="total-review__row total-review__row--bordered">
            <div class="total-review__ch t-text-muted">
              <span class="total-review__mark">○</span>
              <span>Chương 2. Kỹ thuật Prompt</span>
            </div>
            <span class="t-caption t-text-muted">{t("Chưa học xong")}</span>
          </div>
          <div class="total-review__row total-review__row--bordered">
            <div class="total-review__ch t-text-muted">
              <span class="total-review__mark">○</span>
              <span>Chương 3. Ứng dụng thực tế</span>
            </div>
            <span class="t-caption t-text-muted">{t("Chưa học xong")}</span>
          </div>
        {/if}
      </div>
    </section>

    <section class="total-review__section">
      <h2 class="t-section-title">{t("Ôn luyện")}</h2>
      <div class="k-card total-review__list">
        <button
          type="button"
          class="total-review__action"
          disabled={Boolean(topic && eligibleFlashcards.length === 0)}
          onclick={() => onStartPractice?.('flashcard')}
        >
          <span>{t("Ôn Flashcard")}</span>
          <span class="total-review__action-meta">
            {topic ? t(`${eligibleFlashcards.length} thẻ`) : t('12 thẻ')} <Icon name="chevron-right" size={14} />
          </span>
        </button>
        <button
          type="button"
          class="total-review__action total-review__row--bordered"
          disabled={Boolean(topic && eligibleQuestions.length === 0)}
          onclick={() => onStartPractice?.('qa')}
        >
          <span>{t("Kiểm tra tổng hợp")}</span>
          <span class="total-review__action-meta">
            {topic ? t(`${eligibleQuestions.length} câu`) : t('10 câu')} <Icon name="chevron-right" size={14} />
          </span>
        </button>
        <button
          type="button"
          class="total-review__action total-review__row--bordered"
          disabled={Boolean(topic && eligibleGames.length === 0)}
          onclick={() => onStartPractice?.('game')}
        >
          <span>{t("Mini Game tổng hợp")}</span>
          <span class="total-review__action-meta">
            {topic ? t(`${eligibleGames.length} vòng`) : t('3 loại game')} <Icon name="chevron-right" size={14} />
          </span>
        </button>
      </div>
    </section>
  </div>
{/if}

{#if detailOpen}
  <SidePanel title={t("Chi tiết kết quả phiên")} width={640} onClose={() => onToggleDetail?.(false)}>
    <div class="res-detail" data-testid="result-detail-panel">
      <div class="res-detail__bar">
        <span class="t-body-sm t-text-muted t-tabular">
          {t("Tất cả")} {detailItems.length} · {correctLabel} {detailItems.filter((i) => i.correct).length} · {wrongLabel} {detailItems.filter((i) => i.correct === false).length}
        </span>
        <div class="res-detail__filters" role="group" aria-label={t("Bộ lọc kết quả")}>
          <Button variant={detailFilter === 'all' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'all'; }}>{t("Tất cả")}</Button>
          <Button variant={detailFilter === 'correct' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'correct'; }}>{correctLabel}</Button>
          <Button variant={detailFilter === 'wrong' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'wrong'; }}>{wrongLabel}</Button>
        </div>
      </div>

      <div class="res-detail__list">
        {#each filteredDetails as item}
          <div class="res-detail__row">
            <div class="res-detail__q">
              <span class="res-detail__mark" class:res-detail__mark--ok={item.correct} class:res-detail__mark--err={item.correct === false}>
                {item.correct === null ? '○' : item.correct ? '✓' : '×'}
              </span>
              <span>{item.text}</span>
            </div>
            <span class="t-caption" class:res-detail__mark--ok={item.correct} class:res-detail__mark--err={item.correct === false}>
              {item.correct === null ? t(('status' in item ? item.status : null) ?? t('Chưa xử lý')) : item.correct ? correctLabel : wrongLabel}
            </span>
          </div>
        {/each}
      </div>

      <footer class="res-detail__footer">
        <Button variant="secondary" onclick={() => onToggleDetail?.(false)}>{t("Đóng")}</Button>
        <Button variant="primary" disabled={emptyRetry} title={emptyRetry ? t('Không còn nội dung phù hợp') : undefined} onclick={view === 'result-progress' ? onNextChapter : onPrimaryAction}>{detailPrimaryLabel}</Button>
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
