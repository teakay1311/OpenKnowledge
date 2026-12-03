<script lang="ts">
  import { translateUi as localText } from "../../lib/i18n";
  import { settingsStore as localeSettings } from "../../lib/stores/settings.svelte";
  import { isTauriRuntime } from "../../lib/adapters/tauri-native";
  import Button from '../primitives/Button.svelte';
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import StateView from '../common/StateView.svelte';
  import { getMessages } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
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
    onContinueStudy: (topicId: string, kind: string) => void;
    onStartReview: (actionId: string) => void;
    onOpenTopic: (topicId: string) => void;
    onViewLibrary: () => void;
    errorDescription?: string;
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
    errorDescription,
    onRetry,
  }: Props = $props();

  const m = $derived(getMessages(settingsStore.values['appearance.locale']));
  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
  const showNewTopics = $derived(snapshot !== null && snapshot.recent_topics.length === 0);
  const topicsHeading = $derived(showNewTopics ? m.dashboard.newTopics : m.dashboard.recentTopics);
  const recentTopics = $derived.by(() => {
    if (!snapshot) return isTauriRuntime() ? [] : topics.slice(0, 3);
    const projections = showNewTopics ? (snapshot.new_topics ?? []) : snapshot.recent_topics;
    return projections.map(({ id }) => topics.find((topic) => topic.id === id))
      .filter((topic): topic is TopicItem => Boolean(topic));
  });
  const totalValid = $derived(topics.reduce((acc, t) => acc + t.validLessons, 0));
  const totalCompleted = $derived(topics.reduce((acc, t) => acc + t.completedLessons, 0));
  const overallPercent = $derived.by(() => {
    if (snapshot) return snapshot.progress_percent ?? null;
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
        kind: 'StartPractice',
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
        kind: 'TotalReview',
      };
    }
    if (snapshot) {
      const r = snapshot.resume;
      const t = targetStudyTopic;
      const pct =
        t && t.validLessons > 0 ? Math.round((100 * t.completedLessons) / t.validLessons) : 0;
      if (r.action === 'open_total_review') {
        return {
          eyebrow: isEn ? 'READING COMPLETE' : 'ĐÃ HOÀN TẤT PHẦN ĐỌC',
          title: t?.title ?? (isEn ? 'Total review' : 'Tổng ôn kiến thức'),
          subtitle: isEn
            ? `${t?.completedLessons ?? 0}/${t?.validLessons ?? 0} lessons completed · Ready for total review`
            : `${t?.completedLessons ?? 0}/${t?.validLessons ?? 0} bài hoàn thành · Sẵn sàng tổng ôn`,
          progress: 100,
          ctaLabel: isEn ? 'Total review →' : 'Tổng ôn kiến thức →',
          actionId: 'DSH-02',
          kind: 'TotalReview',
        };
      }
      if (r.action === 'resume_session' || r.action === 'start_practice') {
        return {
          eyebrow: isEn ? 'CONTINUE PRACTICE' : 'TIẾP TỤC ÔN LUYỆN',
          title: t?.title ?? (isEn ? 'Practice session' : 'Ôn luyện kiến thức'),
          subtitle: `${t?.currentChapterLabel ?? (isEn ? 'Chapter 1' : 'Chương 1')} · ${(r.mode ?? 'flashcard').toUpperCase()}`,
          progress: pct,
          ctaLabel: isEn ? 'Continue practice →' : 'Tiếp tục ôn →',
          actionId: 'DSH-02',
          kind: 'StartPractice',
        };
      }
      if (r.action === 'start_summary') {
        return {
          eyebrow: isEn ? 'FINISH CHAPTER' : 'HOÀN THÀNH CHƯƠNG',
          title: t?.title ?? (isEn ? 'Chapter summary' : 'Tổng kết chương'),
          subtitle: isEn
            ? `${t?.currentChapterLabel ?? 'Chapter 1'} · Read summary to unlock practice`
            : `${t?.currentChapterLabel ?? 'Chương 1'} · Đọc tổng kết để mở khóa ôn luyện`,
          progress: pct,
          ctaLabel: isEn ? 'View summary →' : 'Xem tổng kết →',
          actionId: 'DSH-02',
          kind: 'FinishSummary',
        };
      }
      if (r.action === 'open_library_or_tasks') {
        return {
          eyebrow: isEn ? 'KNOWLEDGE LIBRARY' : 'THƯ VIỆN KIẾN THỨC',
          title: t?.title ?? (isEn ? 'Preparing topic' : 'Chủ đề đang chuẩn bị'),
          subtitle: isEn
            ? 'Open Library to check processing progress or add lessons'
            : 'Mở Thư viện để xem tiến trình xử lý hoặc thêm bài học',
          progress: pct,
          ctaLabel: isEn ? 'Open Library →' : 'Mở Thư viện →',
          actionId: 'DSH-02',
          kind: 'OpenLibrary',
        };
      }
      if (r.action === 'pick_topic') {
        return {
          eyebrow: isEn ? 'SELECT TOPIC' : 'CHỌN CHỦ ĐỀ',
          title: isEn ? 'Choose a topic to start learning' : 'Chọn chủ đề để bắt đầu học',
          subtitle: isEn ? `${topics.length} topics available in library` : `${topics.length} chủ đề hiện có trong thư viện`,
          progress: pct,
          ctaLabel: isEn ? 'Choose topic →' : 'Chọn chủ đề →',
          actionId: 'DSH-02',
          kind: 'PickTopic',
        };
      }
      if (r.action === 'import_first') {
        return {
          eyebrow: isEn ? 'GET STARTED' : 'BẮT ĐẦU',
          title: isEn ? 'Import your first document' : 'Nhập tài liệu đầu tiên',
          subtitle: isEn ? 'Add PDF, DOCX, or Markdown to create a study path' : 'Thêm PDF, DOCX hoặc Markdown để tạo lộ trình học',
          progress: 0,
          ctaLabel: isEn ? 'Import document →' : 'Nhập tài liệu →',
          actionId: 'DSH-02',
          kind: 'ImportFirst',
        };
      }
      return {
        eyebrow: m.dashboard.continueEyebrow,
        title: t?.title ?? (settingsStore.values['appearance.locale'] === 'en' ? 'Start learning' : 'Bắt đầu học'),
        subtitle: t
          ? `${t.currentChapterLabel} · ${t.completedLessons}/${t.validLessons} ${settingsStore.values['appearance.locale'] === 'en' ? 'lessons' : 'bài'}`
          : settingsStore.values['appearance.locale'] === 'en'
            ? 'Start lesson'
            : 'Bắt đầu bài học',
        progress: pct,
        ctaLabel: m.dashboard.continueBtn,
        actionId: 'DSH-02',
        kind: 'StartReading',
      };
    }
    const t0 = topics[0];
    return {
      eyebrow: m.dashboard.continueEyebrow,
      title: t0?.title ?? (settingsStore.values['appearance.locale'] === 'en' ? 'Start learning' : 'Bắt đầu học'),
      subtitle: t0
        ? `${t0.currentChapterLabel} · ${t0.completedLessons}/${t0.validLessons} ${settingsStore.values['appearance.locale'] === 'en' ? 'lessons' : 'bài'}`
        : settingsStore.values['appearance.locale'] === 'en'
          ? 'No learning data yet'
          : 'Chưa có dữ liệu học tập',
      progress: t0 && t0.validLessons > 0 ? Math.round((100 * t0.completedLessons) / t0.validLessons) : 0,
      ctaLabel: m.dashboard.continueBtn,
      actionId: 'DSH-02',
      kind: 'StartReading',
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
        disabled: false,
      };
    }
    if (variant === 'complete') {
      return {
        eyebrow: 'ÔN TẬP HÔM NAY',
        bigNumber: '0 thẻ',
        subtitle: 'Đã hết thẻ đến hạn hôm nay',
        ctaLabel: 'Học thẻ mới',
        actionId: 'DSH-08',
        disabled: false,
      };
    }
    if (snapshot) {
      const dr = snapshot.daily_review;
      const due = snapshot.due_count;
      const isNone = dr.action === 'none';
      const isResume =
        dr.action === 'resume_due' || dr.action === 'resume_new' || dr.action === 'resume_extra';
      const isLearnNew = dr.action === 'start_new' || dr.action === 'resume_new';
      const isExtra = dr.action === 'start_extra' || dr.action === 'resume_extra';
      const blocked = dr.reason === 'session_temporarily_blocked';
      const subtitle = blocked ? (isEn ? 'This session is temporarily blocked. Keep it or finish the completed portion.' : 'Phiên đang tạm khóa. Có thể giữ lại hoặc kết thúc phần đã làm.') : isNone
        ? (isEn ? 'Complete lessons and chapter summary to unlock review cards' : 'Hoàn thành bài học và tổng kết chương để mở khóa thẻ ôn')
        : isResume
          ? dr.waiting_only
            ? (isEn ? 'Waiting for short-interval cards in session' : 'Đang chờ thẻ lặp ngắn hạn trong phiên')
            : (isEn ? 'Unfinished review session today' : 'Phiên ôn tập đang dở hôm nay')
          : due === 0
            ? isExtra
              ? (isEn ? 'No due cards · extra study available' : 'Đã hết thẻ đến hạn · có thể ôn thêm')
              : (isEn ? 'No cards due today' : 'Đã hết thẻ đến hạn hôm nay')
            : (isEn ? `${snapshot.due_topic_count ?? dueTopicCount} topics studied` : `${snapshot.due_topic_count ?? dueTopicCount} chủ đề đã học`);
      return {
        eyebrow: m.dashboard.reviewTodayEyebrow,
        bigNumber: isEn ? `${due} cards` : `${due} thẻ`,
        subtitle,
        ctaLabel: blocked ? (isEn ? 'View blocked session' : 'Xem phiên tạm khóa') : isNone
          ? (isEn ? 'No cards ready' : 'Chưa có thẻ sẵn sàng')
          : isResume
            ? m.dashboard.resumeReviewBtn
            : isLearnNew
              ? m.dashboard.newCardsBtn
              : isExtra
                ? (isEn ? 'Study extra' : 'Ôn thêm')
                : m.dashboard.startReviewBtn,
        actionId: isResume ? 'DSH-05' : isLearnNew ? 'DSH-08' : 'DSH-04',
        disabled: isNone,
      };
    }
    return {
      eyebrow: m.dashboard.reviewTodayEyebrow,
      bigNumber: isEn ? `${dueCount} cards` : `${dueCount} thẻ`,
      subtitle: isEn ? `${dueTopicCount} topics studied` : `${dueTopicCount} chủ đề đã học`,
      ctaLabel: m.dashboard.startReviewBtn,
      actionId: 'DSH-04',
      disabled: false,
    };
  });
</script>

{#if variant === 'empty' || (topics.length === 0 && variant === 'default')}
  <StateView variant="empty" primaryActionId="DSH-01" onPrimary={onImport} />
{:else if variant === 'loading'}
  <StateView variant="loading" />
{:else if variant === 'error'}
  <StateView variant="error" description={errorDescription} primaryActionId="DSH-09" onPrimary={onRetry} />
{:else}
  <div class="dsh" data-ui-id="UI-005" data-state={variant}>
    <div class="dsh__hero">
      <h1 class="t-page-title">{m.dashboard.heading}</h1>
      <p class="t-muted">{m.dashboard.subtitle}</p>
    </div>

    <section class="dsh__section" aria-label={m.dashboard.studyToday}>
      <h2 class="t-section-title">{m.dashboard.studyToday}</h2>
      <div class="dsh__today" class:dsh__today--stack={!layout.dashboardTwoCol}>
        <div class="k-card dsh__study-card">
          <span class="t-eyebrow">{studyCardData.eyebrow}</span>
          <h3 class="dsh__study-title">{studyCardData.title}</h3>
          <p class="dsh__study-sub">{studyCardData.subtitle}</p>
          <div class="dsh__study-bar">
            <ProgressBar value={studyCardData.progress} height={5} ariaLabel={localText('Tiến độ chủ đề', localeSettings.values['appearance.locale'])} />
          </div>
          <div class="dsh__card-cta">
            <Button
              variant="primary"
              actionId={studyCardData.actionId}
              onclick={() => onContinueStudy(targetStudyTopic?.id ?? '', studyCardData.kind)}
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
            <Button
              variant="secondary"
              actionId={dueCardData.actionId}
              disabled={dueCardData.disabled}
              onclick={() => onStartReview(dueCardData.actionId)}
            >
              {dueCardData.ctaLabel}
            </Button>
          </div>
        </div>
      </div>
    </section>

    <section class="dsh__section" aria-label={topicsHeading}>
      <div class="dsh__section-head">
        <h2 class="t-section-title">{topicsHeading}</h2>
        <button type="button" class="dsh__view-lib" data-action-id="DSH-07" onclick={onViewLibrary}>
          {m.dashboard.viewLibrary}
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
              {topic.validLessons > 0 ? `${topic.completedLessons}/${topic.validLessons} ${isEn ? 'lessons' : 'bài'}` : '—'}
            </span>
            <ProgressBar value={pct} height={5} ariaLabel={topic.title} />
          </button>
        {/each}
      </div>
    </section>

    <section class="dsh__section" aria-label={m.dashboard.overallProgress}>
      <h2 class="t-section-title">{m.dashboard.overallProgress}</h2>
      <div class="k-card dsh__strip" class:dsh__strip--wrap={!layout.dashboardTwoCol}>
        <div class="dsh__strip-topics">
          <span class="dsh__strip-num">{topics.length} {settingsStore.values['appearance.locale'] === 'en' ? 'topics' : 'chủ đề'}</span>
          <span class="t-caption">{m.library.heading}</span>
        </div>
        <div class="dsh__strip-lessons">
          <div class="dsh__strip-row">
            <span class="dsh__strip-lesson-text">
              {totalValid > 0
                ? settingsStore.values['appearance.locale'] === 'en'
                  ? `${totalCompleted}/${totalValid} lessons completed`
                  : `${totalCompleted}/${totalValid} bài hoàn thành`
                : settingsStore.values['appearance.locale'] === 'en'
                  ? 'No lessons yet'
                  : 'Chưa có bài học'}
            </span>
            <span class="dsh__strip-pct">
              {overallPercent == null ? '—' : `${overallPercent}%`}
            </span>
          </div>
          <ProgressBar value={overallPercent ?? 0} height={5} ariaLabel={localText('Tiến độ bài hoàn thành', localeSettings.values['appearance.locale'])} />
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
