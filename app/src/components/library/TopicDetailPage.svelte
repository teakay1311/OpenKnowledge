<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import Button from '../primitives/Button.svelte';
  import IconButton from '../primitives/IconButton.svelte';
  import Icon from '../primitives/Icon.svelte';
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import ContextMenu from '../primitives/ContextMenu.svelte';
  import TopicContentTabs from './TopicContentTabs.svelte';
  import type { LibrarySubTab } from '../../lib/stores/app-state.svelte';
  import type { GameTemplateId, TopicItem } from '../../lib/types/domain';

  interface Props {
    topic: TopicItem;
    selectedEntityId?: string | null;
    selectedEntityLabel?: string;
    activeSubTab?: LibrarySubTab;
    advancedMode?: boolean;
    onBack: () => void;
    onSelectSubTab: (tab: LibrarySubTab) => void;
    onToggleAdvanced: () => void;
    onStartStudy: (lessonId?: string) => void;
    onStartPractice?: (kind: 'slide' | 'flashcard' | 'qa' | 'game', gameType?: GameTemplateId) => void;
    onAddDocument: () => void;
    onOpenSourceViewer: (sourceId: string) => void;
    onOpenExternalSource?: (sourceId: string) => void;
    onExportOriginalSource?: (sourceId: string) => void;
    onOpenReviewPanel: () => void;
    onOpenLessonEditor: (lessonId: string) => void;
    onOpenPopup: (popId: string, targetEntityId?: string | null) => void;
    onAddSlide?: (lessonId?: string) => void;
    onEditSlide?: (slideId: string) => void;
  }

  let {
    topic,
    selectedEntityId = null, selectedEntityLabel = '',
    activeSubTab = 'content',
    advancedMode = false,
    onBack,
    onSelectSubTab,
    onToggleAdvanced,
    onStartStudy,
    onStartPractice,
    onAddDocument,
    onOpenSourceViewer,
    onOpenExternalSource,
    onExportOriginalSource,
    onOpenReviewPanel,
    onOpenLessonEditor,
    onOpenPopup,
    onAddSlide,
    onEditSlide,
  }: Props = $props();

  let expandedChapters = $state<Record<string, boolean>>({});
  let lastTopicId = '';
  let autoExpanded = false;
  let topicMenuOpen = $state(false);
  let openSourceMenuId = $state<string | null>(null);

  $effect(() => {
    const tid = topic.id;
    const firstChId = topic.chapters[0]?.id;
    if (tid !== lastTopicId) {
      lastTopicId = tid;
      expandedChapters = {};
      autoExpanded = false;
    }
    if (!autoExpanded && firstChId) {
      expandedChapters = { [firstChId]: true };
      autoExpanded = true;
    }
  });

  const readinessLabel = $derived.by(() => {
    if (topic.readiness === 'ready') return t("Sẵn sàng học");
    if (topic.readiness === 'needs_review') return t("Cần kiểm tra");
    if (topic.readiness === 'processing') return t("Đang xử lý");
    return t("Chưa có bài học");
  });

  const pct = $derived(
    topic.validLessons > 0 ? Math.round((100 * topic.completedLessons) / topic.validLessons) : 0,
  );
  const canStartStudy = $derived(
    topic.validLessons > 0 ||
      topic.flashcards.length > 0 ||
      topic.questions.length > 0 ||
      (topic.games?.length ?? 0) > 0,
  );

  const TABS: { id: LibrarySubTab; label: string }[] = $derived([
    { id: 'content', label: t("Nội dung") },
    { id: 'slides', label: 'Slide' },
    { id: 'flashcards', label: 'Flashcard' },
    { id: 'qa', label: 'Q&A' },
    { id: 'games', label: 'Mini Game' },
  ]);

  function toggleChapter(id: string) {
    expandedChapters = { ...expandedChapters, [id]: !expandedChapters[id] };
  }
</script>

<div class="td" data-ui-id="UI-008">
  <button type="button" class="td__crumb" data-action-id="TOP-01" onclick={onBack}>
    {t("← Thư viện /")} {topic.folderName}
  </button>

  <div class="td__head">
    <div class="td__head-left">
      <h1 class="t-page-title">{topic.title}</h1>
      <p class="t-caption">
        {topic.sources.length} {t("nguồn ·")} {topic.chapters.length} {t("chương ·")} {topic.completedLessons}/{topic.validLessons} {t("bài ·")} {readinessLabel}
      </p>
    </div>

    <div class="td__head-right">
      <Button
        variant="primary"
        actionId="TOP-02"
        disabled={!canStartStudy}
        title={!canStartStudy ? t("Chủ đề chưa có bài học hoặc câu hỏi để bắt đầu") : undefined}
        onclick={() => onStartStudy()}
      >
        {t("Học tiếp →")}
      </Button>
      <div class="td__menu-wrap">
        <IconButton
          icon="more-horizontal"
          ariaLabel={t("Menu chủ đề")}
          ariaHaspopup="menu"
          ariaExpanded={topicMenuOpen}
          actionId="TOP-03"
          onclick={(e) => {
            e.stopPropagation();
            openSourceMenuId = null;
            topicMenuOpen = !topicMenuOpen;
          }}
        />
        {#if topicMenuOpen}
          <div class="td__menu-pop">
            <ContextMenu
              popId="POP-07"
              items={[
                { id: 'edit', label: t("Sửa thông tin chủ đề"), onSelect: () => onOpenPopup('POP-08') },
                { id: 'move', label: t("Di chuyển thư mục"), onSelect: () => onOpenPopup('POP-09') },
                { id: 'dup', label: t("Nhân bản chủ đề"), onSelect: () => onOpenPopup('POP-10') },
                { id: 'reproc', label: t("Tổng hợp lại"), onSelect: () => onOpenPopup('POP-18') },
                { id: 'export', label: t("Xuất kiến thức (JSON)"), onSelect: () => onOpenPopup('POP-21') },
                { id: 'delete', label: t("Xóa chủ đề"), destructive: true, separatorBefore: true, onSelect: () => onOpenPopup('POP-11') },
              ]}
              onClose={() => (topicMenuOpen = false)}
            />
          </div>
        {/if}
      </div>
    </div>
  </div>

  <ProgressBar value={pct} height={5} ariaLabel={t("Tiến độ đọc chủ đề")} />

  <div class="td__tabs" role="tablist" aria-label={t("Thành phần chủ đề")}>
    {#each TABS as t (t.id)}
      <button
        type="button"
        role="tab"
        class="td__tab"
        class:td__tab--active={activeSubTab === t.id}
        aria-selected={activeSubTab === t.id}
        data-action-id="TOP-04"
        data-entity-id={t.id}
        onclick={() => onSelectSubTab(t.id)}
      >
        {t.label}
      </button>
    {/each}
  </div>

  {#if activeSubTab === 'content'}
    <section class="td__section">
      <div class="td__sec-head">
        <h2 class="t-section-title">{t("Tài liệu nguồn")}</h2>
        <Button variant="secondary" size="sm" actionId="TOP-05" onclick={onAddDocument}>
          {t("+ Thêm tài liệu")}
        </Button>
      </div>
      <div class="k-card td__box">
        {#each topic.sources as src (src.id)}
          <div class="td__src-row">
            <span class="td__src-name">{src.filename}</span>
            <span class="t-caption td__src-meta">
              {src.pageCount ? `${src.pageCount} ${settingsStore.values['appearance.locale'] === 'en' ? 'pages' : 'trang'} · ` : ''}{t(src.status === 'missing' ? 'Nguồn không khả dụng' : src.status === 'processing' ? 'Đang xử lý' : src.status === 'needs_review' ? 'Cần kiểm tra' : 'Đã chuẩn bị')}
            </span>
            <div class="td__src-actions">
              <Button
                variant="secondary"
                size="sm"
                actionId="TOP-06"
                entityId={src.id}
                onclick={() => onOpenSourceViewer(src.id)}
              >
                {t("Xem nguồn")}
              </Button>
              <div class="td__menu-wrap">
                <IconButton
                  icon="more-horizontal"
                  ariaLabel="{t("Tùy chọn nguồn")} {src.filename}"
                  ariaHaspopup="menu"
                  ariaExpanded={openSourceMenuId === src.id}
                  actionId="TOP-07"
                  entityId={src.id}
                  onclick={(e) => {
                    e.stopPropagation();
                    topicMenuOpen = false;
                    openSourceMenuId = openSourceMenuId === src.id ? null : src.id;
                  }}
                />
                {#if openSourceMenuId === src.id}
                  <div class="td__menu-pop">
                    <ContextMenu
                      popId="POP-07"
                      items={[
                        {
                          id: 'open-ext',
                          label: t("Mở ngoài ứng dụng"),
                          onSelect: () => {
                            openSourceMenuId = null;
                            onOpenExternalSource?.(src.id);
                          },
                        },
                        {
                          id: 'reproc',
                          label: t("Tổng hợp lại từ nguồn này"),
                          onSelect: () => {
                            openSourceMenuId = null;
                            onOpenPopup('POP-18', src.id);
                          },
                        },
                        {
                          id: 'export-orig',
                          label: t("Xuất bản gốc"),
                          onSelect: () => {
                            openSourceMenuId = null;
                            if (onExportOriginalSource) onExportOriginalSource(src.id);
                            else onOpenExternalSource?.(src.id);
                          },
                        },
                        {
                          id: 'detach',
                          label: t("Gỡ liên kết nguồn"),
                          destructive: true,
                          separatorBefore: true,
                          onSelect: () => {
                            openSourceMenuId = null;
                            onOpenPopup('POP-12', src.id);
                          },
                        },
                      ]}
                      onClose={() => (openSourceMenuId = null)}
                    />
                  </div>
                {/if}
              </div>
            </div>
          </div>
        {/each}
      </div>
    </section>

    <section class="td__section">
      <div class="td__sec-head">
        <h2 class="t-section-title">{t("Lộ trình kiến thức")}</h2>
        <button type="button" class="td__adv-link" data-action-id="TOP-11" onclick={onToggleAdvanced}>
          {advancedMode ? t("Thoát chỉnh sửa nâng cao") : t("Chỉnh sửa nâng cao ›")}
        </button>
      </div>

      <div class="k-card td__box">
        {#each topic.chapters as ch (ch.id)}
          {@const open = Boolean(expandedChapters[ch.id])}
          {@const doneLessons = ch.lessons.filter((l) => l.completed).length}
          <div class="td__chapter">
            <button
              type="button"
              class="td__ch-head"
              aria-expanded={open}
              data-action-id="TOP-08"
              data-entity-id={ch.id}
              onclick={() => toggleChapter(ch.id)}
            >
              <Icon name={open ? 'chevron-down' : 'chevron-right'} size={16} />
              <span class="td__ch-title">{ch.title}</span>
              <span class="t-caption">{doneLessons}/{ch.lessons.length} {t("bài")}</span>
            </button>

            {#if open}
              <div class="td__lessons">
                {#each ch.lessons as les (les.id)}
                  <div class="td__les-row">
                    <span class="td__les-icon" class:td__les-icon--done={les.completed}>
                      <Icon name={les.completed ? 'check' : 'book-open'} size={14} />
                    </span>
                    <button
                      type="button"
                      class="td__les-title"
                      class:td__les-title--done={les.completed}
                      data-action-id="TOP-09"
                      data-entity-id={les.id}
                      onclick={() => (advancedMode ? onOpenLessonEditor(les.id) : onStartStudy(les.id))}
                    >
                      {les.title}
                    </button>
                    {#if advancedMode}
                      <Button variant="secondary" size="sm" onclick={() => onOpenLessonEditor(les.id)}>
                        {t("Sửa bài")}
                      </Button>
                    {:else if les.inProgress}
                      <Button variant="secondary" size="sm" actionId="TOP-10" onclick={() => onStartStudy(les.id)}>
                        {t("Học tiếp")}
                      </Button>
                    {/if}
                    <span class="t-caption td__les-slides">{les.slideCount} Slide</span>
                  </div>
                {/each}
                <div class="td__les-row">
                  <span class="td__les-icon"><Icon name="layers" size={14} /></span>
                  <span class="td__les-title">{t("Tổng kết chương")}</span>
                  <span class="t-caption">{ch.summaryCompleted ? t("Đã hoàn thành") : t("Chưa hoàn thành")}</span>
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    </section>

    {#if topic.issues.length > 0}
      <button type="button" class="td__issues-btn" data-action-id="TOP-12" onclick={onOpenReviewPanel}>
        <Icon name="alert-triangle" size={16} />
        <span>{t("Phần cần kiểm tra ·")} {topic.issues.length} {t("mục")}</span>
        <Icon name="chevron-right" size={16} />
      </button>
    {/if}
  {:else}
    <TopicContentTabs
      tab={activeSubTab}
      {topic}
      {selectedEntityId}
      {selectedEntityLabel}
      advanced={advancedMode}
      {onStartStudy}
      {onStartPractice}
      {onOpenPopup}
      {onAddSlide}
      {onEditSlide}
    />
  {/if}
</div>

<style>
  .td {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: 1120px;
  }

  .td__crumb {
    align-self: flex-start;
    font-size: var(--text-body-sm);
    color: var(--muted);
  }

  .td__crumb:hover {
    color: var(--text);
  }

  .td__head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .td__head-left {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .td__head-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .td__menu-wrap {
    position: relative;
  }

  .td__menu-pop {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 65;
  }

  .td__tabs {
    display: flex;
    align-items: center;
    gap: 24px;
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
  }

  .td__tab {
    padding: 10px 4px;
    font-size: var(--text-body);
    font-weight: 500;
    color: var(--muted);
    border-bottom: 2px solid transparent;
    white-space: nowrap;
  }

  .td__tab--active {
    color: var(--accent);
    font-weight: 600;
    border-bottom-color: var(--accent);
  }

  .td__section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .td__sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .td__adv-link {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--accent);
  }

  .td__box {
    padding: 4px 0;
  }

  .td__src-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 18px;
    border-bottom: 1px solid var(--border);
  }

  .td__src-row:last-child {
    border-bottom: none;
  }

  .td__src-name {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
    min-width: 160px;
  }

  .td__src-meta {
    flex: 1;
  }

  .td__src-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .td__chapter {
    border-bottom: 1px solid var(--border);
  }

  .td__chapter:last-child {
    border-bottom: none;
  }

  .td__ch-head {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 18px;
    text-align: left;
    color: var(--text);
  }

  .td__ch-head:hover {
    background: var(--hover);
  }

  .td__ch-title {
    flex: 1;
    font-size: var(--text-body);
    font-weight: 600;
  }

  .td__lessons {
    padding: 0 18px 12px 36px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .td__les-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 36px;
  }

  .td__les-icon {
    color: var(--muted);
    display: inline-flex;
  }

  .td__les-icon--done {
    color: var(--success);
  }

  .td__les-title {
    flex: 1;
    text-align: left;
    font-size: var(--text-body-sm);
    color: var(--text);
  }

  .td__les-title--done {
    color: var(--success);
  }

  .td__les-slides {
    min-width: 56px;
    text-align: right;
  }

  .td__issues-btn {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: var(--warning-soft);
    border: 1px solid var(--warning);
    border-radius: var(--radius-button);
    color: var(--warning);
    font-size: var(--text-body-sm);
    font-weight: 600;
  }
</style>
