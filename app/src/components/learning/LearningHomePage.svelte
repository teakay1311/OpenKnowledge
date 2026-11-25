<script lang="ts">
  import type { TopicItem } from '../../lib/types/domain';
  import Icon from '../primitives/Icon.svelte';
  import Button from '../primitives/Button.svelte';

  interface Props {
    topic: TopicItem;
    compact?: boolean;
    dueCount?: number;
    dueTopicCount?: number;
    onChangeTopic?: () => void;
    onContinueLearning?: () => void;
    onStartDueReview?: () => void;
    onOpenChapter?: (chapterId: string) => void;
    onOpenProgress?: () => void;
    onOpenTotalReview?: () => void;
  }

  let {
    topic,
    compact = false,
    dueCount = 24,
    dueTopicCount = 3,
    onChangeTopic,
    onContinueLearning,
    onStartDueReview,
    onOpenChapter,
    onOpenProgress,
    onOpenTotalReview,
  }: Props = $props();

  const totalLessons = $derived(topic.chapters.reduce((acc, ch) => acc + ch.lessons.length, 0) || topic.validLessons);
  const doneLessons = $derived(
    topic.chapters.reduce((acc, ch) => acc + ch.lessons.filter((l) => l.completed).length, 0) || topic.completedLessons,
  );
  const activeChapter = $derived(topic.chapters[0]);
  const activeLesson = $derived(activeChapter?.lessons.find((l) => !l.completed) ?? activeChapter?.lessons[0]);

  function chapterStatusLabel(ch: TopicItem['chapters'][number]): string {
    const done = ch.lessons.filter((l) => l.completed).length;
    if (done === ch.lessons.length && ch.summaryCompleted) return 'Hoàn thành';
    if (done > 0) return 'Đang học';
    return 'Chưa học';
  }

  function chapterMeta(ch: TopicItem['chapters'][number]): string {
    const done = ch.lessons.filter((l) => l.completed).length;
    if (done > 0) return `${ch.lessons.length} bài học · ${done} bài hoàn thành`;
    return `${ch.lessons.length} bài học`;
  }
</script>

<div class="learn-home" class:learn-home--compact={compact} data-testid="learning-home-page">
  <header class="learn-home__intro">
    <div>
      <h1 class="k-page-title">Không gian học tập</h1>
      <p class="k-body-sm k-text-muted">Học từng bước, ghi nhớ và củng cố kiến thức.</p>
    </div>
    <div class="learn-home__intro-actions">
      <Button variant="ghost" size="sm" onclick={onOpenProgress}>
        <Icon name="layers" size={14} />
        Xem tiến độ
      </Button>
    </div>
  </header>

  <div class="learn-home__topic-bar">
    <div class="learn-home__topic-meta">
      <span class="k-overline">CHỦ ĐỀ ĐANG HỌC</span>
      <span class="learn-home__topic-name">{topic.title}</span>
    </div>
    <Button variant="secondary" size="sm" onclick={onChangeTopic}>
      Đổi chủ đề
      <Icon name="chevron-down" size={14} />
    </Button>
  </div>

  <section class="learn-home__hero-grid" aria-label="Tiếp tục và ôn tập đến hạn">
    <div class="k-card learn-home__continue-card">
      <span class="k-overline">TIẾP TỤC HỌC</span>
      <h2 class="learn-home__continue-title">
        {activeChapter ? `Chương ${activeChapter.order}. ${activeChapter.title}` : topic.currentChapterLabel}
      </h2>
      <p class="k-body-sm k-text-secondary">
        {activeLesson
          ? `Bài ${activeLesson.order} · ${activeLesson.title} · Slide ${activeLesson.currentSlideIndex ?? 2}/${activeLesson.slideCount}`
          : 'Bắt đầu bài học đầu tiên'}
      </p>
      <div class="learn-home__card-actions">
        <Button variant="primary" onclick={onContinueLearning}>
          Học tiếp
          <Icon name="arrow-right" size={16} />
        </Button>
      </div>
    </div>

    <div class="k-card learn-home__due-card">
      <span class="k-overline">ÔN TẬP ĐẾN HẠN</span>
      <div class="learn-home__due-num">{dueCount} thẻ</div>
      <p class="k-body-sm k-text-muted">{dueTopicCount} chủ đề đã học</p>
      <div class="learn-home__card-actions">
        <Button variant="secondary" onclick={onStartDueReview}>Ôn tập ngay</Button>
      </div>
    </div>
  </section>

  <section class="learn-home__roadmap" aria-label="Lộ trình học tập">
    <div class="learn-home__roadmap-head">
      <h2 class="k-section-title">Lộ trình học tập</h2>
      <span class="k-caption k-text-muted k-tabular">{doneLessons} / {totalLessons} bài hoàn thành</span>
    </div>

    <div class="k-card learn-home__chapter-list">
      {#each topic.chapters as chapter, idx}
        {@const status = chapterStatusLabel(chapter)}
        <button
          type="button"
          class="learn-home__chapter-row"
          class:learn-home__chapter-row--bordered={idx > 0}
          onclick={() => onOpenChapter?.(chapter.id)}
        >
          <span class="learn-home__chapter-num k-tabular">{String(chapter.order).padStart(2, '0')}</span>
          <span class="learn-home__chapter-info">
            <span class="learn-home__chapter-title">Chương {chapter.order}. {chapter.title}</span>
            <span class="k-caption k-text-muted">{chapterMeta(chapter)}</span>
          </span>
          <span
            class="learn-home__chapter-status"
            class:learn-home__chapter-status--active={status === 'Đang học'}
            class:learn-home__chapter-status--done={status === 'Hoàn thành'}
          >
            {status}
            <Icon name="chevron-right" size={16} />
          </span>
        </button>
      {/each}
    </div>

    <button type="button" class="k-card learn-home__total-row" onclick={onOpenTotalReview}>
      <span class="learn-home__total-label">Tổng ôn kiến thức đã học</span>
      <Icon name="chevron-right" size={16} />
    </button>
  </section>
</div>

<style>
  .learn-home {
    max-width: var(--main-content-max);
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .learn-home__intro {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  .learn-home__intro h1 {
    margin: 0 0 4px;
  }

  .learn-home__intro p {
    margin: 0;
  }

  .learn-home__topic-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 12px 16px;
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    flex-wrap: wrap;
  }

  .learn-home__topic-meta {
    display: flex;
    align-items: baseline;
    gap: 12px;
    flex-wrap: wrap;
  }

  .learn-home__topic-name {
    font-size: var(--font-h3);
    font-weight: 600;
    color: var(--text-primary);
  }

  .learn-home__hero-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.85fr) minmax(0, 1fr);
    gap: var(--space-4);
  }

  .learn-home--compact .learn-home__hero-grid {
    grid-template-columns: 1fr;
  }

  .learn-home__continue-card,
  .learn-home__due-card {
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .learn-home__continue-title {
    margin: 0;
    font-size: var(--font-h2);
    font-weight: 600;
    color: var(--text-primary);
  }

  .learn-home__continue-card p,
  .learn-home__due-card p {
    margin: 0;
  }

  .learn-home__due-num {
    font-size: 28px;
    font-weight: 600;
    color: var(--text-primary);
    line-height: 1.15;
    font-variant-numeric: tabular-nums;
  }

  .learn-home__card-actions {
    margin-top: auto;
    padding-top: 10px;
  }

  .learn-home__roadmap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .learn-home__roadmap-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .learn-home__roadmap-head h2 {
    margin: 0;
  }

  .learn-home__chapter-list {
    padding: 0;
    overflow: hidden;
  }

  .learn-home__chapter-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 15px 18px;
    background: transparent;
    border: none;
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-fast) var(--ease-standard);
  }

  .learn-home__chapter-row--bordered {
    border-top: 1px solid var(--border);
  }

  .learn-home__chapter-row:hover {
    background: var(--surface-hover);
  }

  .learn-home__chapter-num {
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .learn-home__chapter-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .learn-home__chapter-title {
    font-size: var(--font-body);
    font-weight: 600;
    color: var(--text-primary);
  }

  .learn-home__chapter-status {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .learn-home__chapter-status--active {
    color: var(--accent);
    font-weight: 500;
  }

  .learn-home__chapter-status--done {
    color: var(--success);
    font-weight: 500;
  }

  .learn-home__total-row {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    cursor: pointer;
    color: var(--text-primary);
    font-size: var(--font-body);
    font-weight: 500;
    text-align: left;
    transition: background var(--dur-fast) var(--ease-standard);
  }

  .learn-home__total-row:hover {
    background: var(--surface-hover);
  }
</style>
