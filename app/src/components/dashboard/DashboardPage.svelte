<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import StateView from '../common/StateView.svelte';
  import type { LayoutMetrics } from '../../lib/stores/layout';
  import type { TopicItem } from '../../lib/types/domain';

  import type { DashboardSnapshot } from '../../lib/ipc/commands';

  export type DashboardVariant =
    | 'default'
    | 'resume-practice'
    | 'due-resume'
    | 'complete'
    | 'empty'
    | 'loading'
    | 'error';

  interface Props {
    topics: readonly TopicItem[];
    layout: LayoutMetrics;
    snapshot?: DashboardSnapshot | null;
    variant?: DashboardVariant;
    dueCount?: number;
    dueTopicCount?: number;
    onImport: () => void;
    onContinueStudy: (topicId: string) => void;
    onStartReview: () => void;
    onOpenTopic: (topicId: string) => void;
    onViewLibrary: () => void;
    onRetry?: () => void;
  }

  let {
    topics,
    layout,
    snapshot = null,
    variant = 'default',
    dueCount = 24,
    dueTopicCount = 3,
    onImport,
    onContinueStudy,
    onStartReview,
    onOpenTopic,
    onViewLibrary,
    onRetry,
  }: Props = $props();

  const recentTopics = $derived(topics.slice(0, 3));
  const totalValid = $derived(topics.reduce((acc, t) => acc + t.validLessons, 0));
  const totalCompleted = $derived(topics.reduce((acc, t) => acc + t.completedLessons, 0));
  const overallPercent = $derived.by(() => {
    if (snapshot) return snapshot.progress_percent;
    if (totalValid === 0) return null;
    if (totalCompleted >= totalValid) return 100;
    return Math.min(99, Math.round((100 * totalCompleted) / totalValid));
  });

  const targetStudyTopic = $derived.by(() => {
    const tid = snapshot?.resume?.topic_id;
    if (tid) return topics.find((t) => t.id === tid) ?? topics[0];
    return topics[0];
  });

  const studyCardData = $derived.by(() => {
    if (variant === 'resume-practice') {
      return {
        eyebrow: 'TIẾP TỤC ÔN LUYỆN',
        title: 'AI & Prompt',
        subtitle: 'Chương 1 · Q&A · Câu 3/10',
        progress: 30,
        ctaLabel: 'Tiếp tục ôn →',
        actionId: 'DSH-02',
      };
    }
    if (variant === 'complete') {
      return {
        eyebrow: 'ĐÃ HOÀN TẤT PHẦN ĐỌC',
        title: 'Quản lý thời gian',
        subtitle: '6/6 bài hoàn thành · Sẵn sàng tổng ôn',
        progress: 100,
        ctaLabel: 'Tổng ôn kiến thức →',
        actionId: 'DSH-02',
      };
    }
    if (snapshot) {
      const r = snapshot.resume;
      const t = targetStudyTopic;
      const pct =
        t && t.validLessons > 0 ? Math.round((100 * t.completedLessons) / t.validLessons) : 0;
      if (r.kind === 'TotalReview') {
        return {
          eyebrow: 'ĐÃ HOÀN TẤT PHẦN ĐỌC',
          title: t?.title ?? 'Tổng ôn kiến thức',
          subtitle: `${t?.completedLessons ?? 0}/${t?.validLessons ?? 0} bài hoàn thành · Sẵn sàng tổng ôn`,
          progress: 100,
          ctaLabel: 'Tổng ôn kiến thức →',
          actionId: 'DSH-02',
        };
      }
      if (r.kind === 'ResumeSession' || r.kind === 'StartPractice') {
        return {
          eyebrow: 'TIẾP TỤC ÔN LUYỆN',
          title: t?.title ?? 'Ôn luyện kiến thức',
          subtitle: `${t?.currentChapterLabel ?? 'Chương 1'} · ${(r.mode ?? 'flashcard').toUpperCase()}`,
          progress: pct,
          ctaLabel: 'Tiếp tục ôn →',
          actionId: 'DSH-02',
        };
      }
      if (r.kind === 'FinishSummary') {
        return {
          eyebrow: 'HOÀN THÀNH CHƯƠNG',
          title: t?.title ?? 'Tổng kết chương',
          subtitle: `${t?.currentChapterLabel ?? 'Chương 1'} · Đọc tổng kết để mở khóa ôn luyện`,
          progress: pct,
          ctaLabel: 'Xem tổng kết →',
          actionId: 'DSH-02',
        };
      }
      return {
        eyebrow: 'HỌC TIẾP',
        title: t?.title ?? 'Bắt đầu học',
        subtitle: t ? `${t.currentChapterLabel} · ${t.completedLessons}/${t.validLessons} bài` : 'Bắt đầu bài học',
        progress: pct,
        ctaLabel: 'Học tiếp →',
        actionId: 'DSH-02',
      };
    }
    const t0 = topics[0];
    return {
      eyebrow: 'HỌC TIẾP',
      title: t0?.title ?? 'AI & Prompt',
      subtitle: t0 ? `${t0.currentChapterLabel} · ${t0.completedLessons}/${t0.validLessons} bài` : 'Chương 1 · Bài 3 · Slide 2/5',
      progress: t0 && t0.validLessons > 0 ? Math.round((100 * t0.completedLessons) / t0.validLessons) : 22,
      ctaLabel: 'Học tiếp →',
      actionId: 'DSH-02',
    };
  });

  const dueCardData = $derived.by(() => {
    if (variant === 'due-resume') {
      return {
        eyebrow: 'ÔN TẬP HÔM NAY',
        bigNumber: '16 thẻ',
        subtitle: 'Đang dở · 8/24 thẻ đã đánh giá',
        ctaLabel: 'Tiếp tục ôn tập',
        actionId: 'DSH-05',
      };
    }
    if (variant === 'complete') {
      return {
        eyebrow: 'ÔN TẬP HÔM NAY',
        bigNumber: '0 thẻ',
        subtitle: 'Đã hết thẻ đến hạn hôm nay',
        ctaLabel: 'Học thẻ mới',
        actionId: 'DSH-08',
      };
    }
    if (snapshot) {
      const dr = snapshot.daily_review;
      const due = snapshot.due_count;
      const isResume = dr.kind === 'ResumeDue' || dr.kind === 'ResumeNew' || dr.kind === 'ResumeWaiting';
      const isLearnNew = dr.kind === 'StartNew' || dr.kind === 'ResumeNew';
      return {
        eyebrow: 'ÔN TẬP HÔM NAY',
        bigNumber: `${due} thẻ`,
        subtitle: isResume
          ? `Đang dở · còn ${dr.remaining ?? due} thẻ trong phiên`
          : due === 0
            ? 'Đã hết thẻ đến hạn hôm nay'
            : `${snapshot.due_topic_count ?? dueTopicCount} chủ đề đã học`,
        ctaLabel: isResume ? 'Tiếp tục ôn tập' : isLearnNew ? 'Học thẻ mới' : 'Bắt đầu ôn tập',
        actionId: isResume ? 'DSH-05' : isLearnNew ? 'DSH-08' : 'DSH-04',
      };
    }
    return {
      eyebrow: 'ÔN TẬP HÔM NAY',
      bigNumber: `${dueCount} thẻ`,
      subtitle: `${dueTopicCount} chủ đề đã học`,
      ctaLabel: 'Bắt đầu ôn tập',
      actionId: 'DSH-04',
    };
  });
</script>

{#if variant === 'empty' || (topics.length === 0 && variant === 'default')}
  <StateView variant="empty" primaryActionId="DSH-01" onPrimary={onImport} />
{:else if variant === 'loading'}
  <StateView variant="loading" />
{:else if variant === 'error'}
  <StateView variant="error" primaryActionId="DSH-09" onPrimary={onRetry} />
{:else}
  <div class="dsh" data-ui-id="UI-005" data-state={variant}>
    <div class="dsh__hero">
      <h1 class="t-page-title">Không gian học tập</h1>
      <p class="t-muted">Tiếp tục học và củng cố kiến thức.</p>
    </div>

    <section class="dsh__section" aria-label="Học tập hôm nay">
      <h2 class="t-section-title">Học tập hôm nay</h2>
      <div class="dsh__today" class:dsh__today--stack={!layout.dashboardTwoCol}>
        <div class="k-card dsh__study-card">
          <span class="t-eyebrow">{studyCardData.eyebrow}</span>
          <h3 class="dsh__study-title">{studyCardData.title}</h3>
          <p class="dsh__study-sub">{studyCardData.subtitle}</p>
          <div class="dsh__study-bar">
            <ProgressBar value={studyCardData.progress} height={5} ariaLabel="Tiến độ chủ đề" />
          </div>
          <div class="dsh__card-cta">
            <Button
              variant="primary"
              actionId={studyCardData.actionId}
              onclick={() => onContinueStudy(targetStudyTopic?.id ?? 'topic-ai-prompt')}
            >
              {studyCardData.ctaLabel}
            </Button>
          </div>
        </div>

        <div class="k-card k-card--warm dsh__due-card">
          <span class="t-eyebrow">{dueCardData.eyebrow}</span>
          <div class="dsh__due-num">{dueCardData.bigNumber}</div>
          <p class="dsh__due-sub">{dueCardData.subtitle}</p>
          <div class="dsh__card-cta">
            <Button variant="secondary" actionId={dueCardData.actionId} onclick={onStartReview}>
              {dueCardData.ctaLabel}
            </Button>
          </div>
        </div>
      </div>
    </section>

    <section class="dsh__section" aria-label="Chủ đề gần đây">
      <div class="dsh__section-head">
        <h2 class="t-section-title">Chủ đề gần đây</h2>
        <button type="button" class="dsh__view-lib" data-action-id="DSH-07" onclick={onViewLibrary}>
          Xem thư viện ›
        </button>
      </div>
      <div
        class="dsh__recent"
        style="grid-template-columns: repeat({layout.recentColumns}, minmax(0, 1fr))"
      >
        {#each recentTopics as topic (topic.id)}
          {@const pct = topic.validLessons > 0 ? Math.round((100 * topic.completedLessons) / topic.validLessons) : 0}
          <button
            type="button"
            class="k-card k-card--compact k-card--interactive dsh__recent-card"
            data-action-id="DSH-06"
            data-entity-id={topic.id}
            onclick={() => onOpenTopic(topic.id)}
          >
            <span class="dsh__recent-title">{topic.title}</span>
            <span class="dsh__recent-meta">{topic.currentChapterLabel}</span>
            <span class="dsh__recent-count">
              {topic.validLessons > 0 ? `${topic.completedLessons}/${topic.validLessons} bài` : '—'}
            </span>
            <ProgressBar value={pct} height={5} ariaLabel={topic.title} />
          </button>
        {/each}
      </div>
    </section>

    <section class="dsh__section" aria-label="Tiến độ tổng thể">
      <h2 class="t-section-title">Tiến độ tổng thể</h2>
      <div class="k-card dsh__strip" class:dsh__strip--wrap={!layout.dashboardTwoCol}>
        <div class="dsh__strip-topics">
          <span class="dsh__strip-num">{topics.length} chủ đề</span>
          <span class="t-caption">Thư viện kiến thức</span>
        </div>
        <div class="dsh__strip-lessons">
          <div class="dsh__strip-row">
            <span class="dsh__strip-lesson-text">
              {totalValid > 0 ? `${totalCompleted}/${totalValid} bài hoàn thành` : 'Chưa có bài học'}
            </span>
            <span class="dsh__strip-pct">
              {overallPercent === null ? '—' : `${overallPercent}%`}
            </span>
          </div>
          <ProgressBar value={overallPercent ?? 0} height={5} ariaLabel="Tiến độ bài hoàn thành" />
        </div>
      </div>
    </section>
  </div>
{/if}

<style>
  .dsh {
    display: flex;
    flex-direction: column;
    gap: 24px;
    max-width: 1120px;
  }

  .dsh__hero {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dsh__section {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .dsh__section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .dsh__view-lib {
    font-size: var(--text-body-sm);
    font-weight: 500;
    color: var(--accent);
  }

  .dsh__today {
    display: grid;
    grid-template-columns: 3fr 2fr;
    gap: 16px;
  }

  .dsh__today--stack {
    grid-template-columns: 1fr;
  }

  .dsh__study-card,
  .dsh__due-card {
    min-height: 168px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dsh__study-title {
    font-size: calc(20px * var(--ui-scale));
    font-weight: 600;
    color: var(--text);
    margin-top: 2px;
  }

  .dsh__study-sub,
  .dsh__due-sub {
    font-size: var(--text-body-sm);
    color: var(--muted);
  }

  .dsh__study-bar {
    margin: 6px 0 4px;
  }

  .dsh__due-num {
    font-size: calc(30px * var(--ui-scale));
    font-weight: 600;
    line-height: 1.15;
    color: var(--text);
    margin-top: 4px;
  }

  .dsh__card-cta {
    margin-top: auto;
    padding-top: 10px;
  }

  .dsh__recent {
    display: grid;
    gap: 16px;
  }

  .dsh__recent-card {
    min-height: 112px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    text-align: left;
    gap: 6px;
    width: 100%;
  }

  .dsh__recent-title {
    font-size: calc(15px * var(--ui-scale));
    font-weight: 600;
    color: var(--text);
  }

  .dsh__recent-meta,
  .dsh__recent-count {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .dsh__strip {
    min-height: 72px;
    display: flex;
    align-items: center;
    gap: 32px;
    padding: 16px 20px;
  }

  .dsh__strip--wrap {
    flex-direction: column;
    align-items: stretch;
    gap: 14px;
  }

  .dsh__strip-topics {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 180px;
  }

  .dsh__strip-num {
    font-size: calc(20px * var(--ui-scale));
    font-weight: 600;
    color: var(--text);
  }

  .dsh__strip-lessons {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .dsh__strip-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  .dsh__strip-lesson-text {
    font-size: calc(18px * var(--ui-scale));
    font-weight: 600;
    color: var(--text);
  }

  .dsh__strip-pct {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--accent);
  }
</style>
