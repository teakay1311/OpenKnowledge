<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import type { Snippet } from 'svelte';
  import type { TopicItem } from '../../lib/types/domain';
  import Icon from '../primitives/Icon.svelte';
  import Button from '../primitives/Button.svelte';
  import IconButton from '../primitives/IconButton.svelte';
  import ContextMenu, { type MenuOption } from '../primitives/ContextMenu.svelte';

  interface Props {
    topic: TopicItem;
    canManagePractice?: boolean;
    breadcrumb: string;
    activeItemKey: string;
    activeChapterIndex?: number;
    progressPercent?: number;
    focusMode?: boolean;
    outlineOpen?: boolean;
    compact?: boolean;
    practiceUnlocked?: boolean;
    allLessonsDone?: boolean;
    summaryDone?: boolean;
    saveStatusLabel?: string;
    onBack?: () => void;
    onToggleFocus?: () => void;
    onToggleOutline?: () => void;
    onSelectLesson?: (lessonId: string, chapterId: string) => void;
    onSelectSummary?: (chapterId: string) => void;
    onSelectPractice?: (kind: 'flashcard' | 'qa' | 'game', chapterId: string) => void;
    onMenuAction?: (id: string) => void;
    stage?: HTMLElement;
    children?: Snippet;
  }

  let {
    topic,
    canManagePractice = false,
    breadcrumb,
    activeItemKey,
    activeChapterIndex = 0,
    progressPercent = 40,
    focusMode = false,
    outlineOpen = true,
    compact = false,
    practiceUnlocked,
    allLessonsDone,
    summaryDone,
    saveStatusLabel = t('Đã lưu tiến độ'),
    onBack,
    onToggleFocus,
    onToggleOutline,
    onSelectLesson,
    onSelectSummary,
    onSelectPractice,
    onMenuAction,
    stage = $bindable(),
    children,
  }: Props = $props();

  let expandedChapterIds = $state<string[]>(['ch-1']);
  let lastAutoExpandedId = '';
  let menuOpen = $state(false);

  $effect(() => {
    const chId = topic.chapters[activeChapterIndex]?.id ?? topic.chapters[0]?.id ?? '';
    if (chId && chId !== lastAutoExpandedId) {
      lastAutoExpandedId = chId;
      if (!expandedChapterIds.includes(chId)) {
        expandedChapterIds = [...expandedChapterIds, chId];
      }
    }
  });

  const showOutline = $derived(!focusMode && outlineOpen && !compact);
  const completedLessonsCount = $derived(
    allLessonsDone === true
      ? (topic.chapters[activeChapterIndex]?.lessons.length ?? topic.chapters[0]?.lessons.length ?? 3)
      : topic.chapters.reduce((acc, ch) => acc + ch.lessons.filter((l) => l.completed).length, 0),
  );
  const totalLessonsCount = $derived(
    topic.chapters.reduce((acc, ch) => acc + ch.lessons.length, 0) || topic.validLessons || 0,
  );

  const moreItems: MenuOption[] = $derived([
    { id: 'source', label: t('Xem nguồn tham chiếu'), onSelect: () => onMenuAction?.('source') },
    ...(canManagePractice ? [{ id: 'options', label: t('Tùy chọn luyện tập…'), onSelect: () => onMenuAction?.('options') }] : []),
    { id: 'report', label: t('Đánh dấu nội dung cần kiểm tra…'), onSelect: () => onMenuAction?.('report') },
    ...(canManagePractice ? [
      { id: 'restart', label: t('Bắt đầu lại phiên…'), separatorBefore: true, onSelect: () => onMenuAction?.('restart') },
      { id: 'finish', label: t('Kết thúc phiên…'), onSelect: () => onMenuAction?.('finish') },
    ] : []),
  ]);

  function toggleChapter(id: string) {
    if (expandedChapterIds.includes(id)) {
      expandedChapterIds = expandedChapterIds.filter((item) => item !== id);
    } else {
      expandedChapterIds = [...expandedChapterIds, id];
    }
  }
</script>

<div class="session-shell" class:session-shell--focus={focusMode} class:session-shell--compact={compact} data-testid="session-shell">
  <header class="session-shell__header">
    <div class="session-shell__left">
      <Button variant="ghost" size="sm" onclick={onBack}>
        <Icon name="arrow-left" size={14} />
        {t("Học tập")}
      </Button>
      <span class="session-shell__sep">/</span>
      <span class="session-shell__crumb">{breadcrumb}</span>
    </div>

    <div class="session-shell__right">
      <Button variant={focusMode ? 'secondary' : 'ghost'} size="sm" onclick={onToggleFocus}>
        {focusMode ? t('Thoát tập trung') : t('Tập trung')}
      </Button>
      {#if !focusMode}
        <IconButton
          icon="panel-left"
          ariaLabel={t("Bật/tắt mục lục")}
          size={16}
          active={outlineOpen}
          onclick={onToggleOutline}
        />
      {/if}
      <div class="session-shell__menu-wrap">
        <IconButton
          icon="more-horizontal"
          ariaLabel={t("Tùy chọn phiên học")}
          ariaHaspopup="menu"
          ariaExpanded={menuOpen}
          size={16}
          onclick={(e) => {
            e.stopPropagation();
            menuOpen = !menuOpen;
          }}
        />
        {#if menuOpen}
          <div class="session-shell__menu-pop">
            <ContextMenu
              items={moreItems}
              onClose={() => { menuOpen = false; }}
            />
          </div>
        {/if}
      </div>
    </div>
  </header>

  <div class="session-shell__progress" aria-hidden="true">
    <div class="session-shell__progress-fill" style:width={`${Math.max(4, Math.min(100, progressPercent))}%`}></div>
  </div>

  <div class="session-shell__body">
    {#if showOutline}
      <aside class="session-shell__toc" aria-label={t("Mục lục kiến thức")}>
        <div class="session-shell__toc-head">
          <div class="session-shell__toc-topic">{topic.title}</div>
          <div class="t-caption t-text-muted">{t("Mục lục kiến thức")}</div>
          <div class="t-caption t-text-muted t-tabular">{completedLessonsCount}/{totalLessonsCount} {t("bài hoàn thành")}</div>
        </div>

        <nav class="session-shell__toc-tree">
          {#each topic.chapters as chapter, chIdx}
            {@const isExpanded = expandedChapterIds.includes(chapter.id)}
            {@const isActiveCh = chIdx === activeChapterIndex}
            {@const unlocked = (isActiveCh && practiceUnlocked === true) || chapter.practiceUnlocked}
            {@const chSummaryDone = (isActiveCh && summaryDone === true) || chapter.summaryCompleted || unlocked}
            <div class="toc-ch">
              <button
                type="button"
                class="toc-ch__toggle"
                aria-expanded={isExpanded}
                onclick={() => toggleChapter(chapter.id)}
              >
                <Icon name={isExpanded ? 'chevron-down' : 'chevron-right'} size={14} />
                <span class="toc-ch__title">{chapter.title}</span>
              </button>

              {#if isExpanded}
                <div class="toc-ch__items">
                  {#each chapter.lessons as lesson}
                    {@const isDone = (isActiveCh && allLessonsDone === true) || lesson.completed}
                    <button
                      type="button"
                      class="toc-item"
                      class:toc-item--active={activeItemKey === lesson.id}
                      onclick={() => onSelectLesson?.(lesson.id, chapter.id)}
                    >
                      <span class="toc-item__mark" class:toc-item__mark--done={isDone}>
                        {isDone ? '✓' : '○'}
                      </span>
                      <span class="toc-item__label">{lesson.title}</span>
                    </button>
                  {/each}

                  <button
                    type="button"
                    class="toc-item"
                    class:toc-item--active={isActiveCh && activeItemKey === 'summary'}
                    onclick={() => onSelectSummary?.(chapter.id)}
                  >
                    <span class="toc-item__mark" class:toc-item__mark--done={chSummaryDone}>
                      {chSummaryDone ? '✓' : '○'}
                    </span>
                    <span class="toc-item__label">{t("Tổng kết chương")}</span>
                  </button>

                  <div class="toc-ch__divider"></div>

                  <button
                    type="button"
                    class="toc-item toc-item--practice"
                    class:toc-item--active={isActiveCh && activeItemKey === 'flashcard'}
                    class:toc-item--locked={!unlocked}
                    onclick={() => onSelectPractice?.('flashcard', chapter.id)}
                  >
                    <span class="toc-item__mark">{unlocked ? '›' : ''}</span>
                    <span class="toc-item__label">Flashcard</span>
                    {#if !unlocked}
                      <span class="toc-item__lock">{t("Khóa")}</span>
                    {/if}
                  </button>

                  <button
                    type="button"
                    class="toc-item toc-item--practice"
                    class:toc-item--active={isActiveCh && activeItemKey === 'qa'}
                    class:toc-item--locked={!unlocked}
                    onclick={() => onSelectPractice?.('qa', chapter.id)}
                  >
                    <span class="toc-item__mark">{unlocked ? '›' : ''}</span>
                    <span class="toc-item__label">Q&amp;A</span>
                    {#if !unlocked}
                      <span class="toc-item__lock">{t("Khóa")}</span>
                    {/if}
                  </button>

                  <button
                    type="button"
                    class="toc-item toc-item--practice"
                    class:toc-item--active={isActiveCh && activeItemKey === 'game'}
                    class:toc-item--locked={!unlocked}
                    onclick={() => onSelectPractice?.('game', chapter.id)}
                  >
                    <span class="toc-item__mark">{unlocked ? '›' : ''}</span>
                    <span class="toc-item__label">Mini Game</span>
                    {#if !unlocked}
                      <span class="toc-item__lock">{t("Khóa")}</span>
                    {/if}
                  </button>
                </div>
              {/if}
            </div>
          {/each}
        </nav>

        <footer class="session-shell__toc-foot">
          <Icon name="check" size={14} />
          <span>{saveStatusLabel}</span>
        </footer>
      </aside>
    {/if}

    <main class="session-shell__stage" bind:this={stage}>
      {@render children?.()}
    </main>
  </div>
</div>

<style>
  .session-shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    width: 100%;
    background: var(--bg);
    overflow: hidden;
  }

  .session-shell__header {
    height: var(--header-height);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 16px 0 calc(var(--macos-titlebar-inset) * 2 + 16px);
    background: var(--surface);
    border-bottom: 1px solid var(--border);
  }

  .session-shell__left,
  .session-shell__right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .session-shell__sep {
    color: var(--muted);
  }

  .session-shell__crumb {
    font-size: var(--text-body);
    font-weight: 500;
    color: var(--text);
  }

  .session-shell__menu-wrap {
    position: relative;
  }

  .session-shell__menu-pop {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 40;
  }

  .session-shell__progress {
    height: 4px;
    width: 100%;
    background: var(--track);
    flex-shrink: 0;
  }

  .session-shell__progress-fill {
    height: 100%;
    background: var(--accent);
    transition: width var(--dur-progress) var(--ease-standard);
  }

  .session-shell__body {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .session-shell__toc {
    width: 260px;
    flex-shrink: 0;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .session-shell__toc-head {
    padding: 16px 16px 12px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .session-shell__toc-topic {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
  }

  .session-shell__toc-tree {
    flex: 1;
    overflow-y: auto;
    padding: 10px 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .toc-ch__toggle {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    border-radius: var(--radius-sm);
  }

  .toc-ch__toggle:hover {
    background: var(--hover);
  }

  .toc-ch__title {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .toc-ch__items {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-left: 10px;
    margin-top: 2px;
  }

  .toc-ch__divider {
    height: 1px;
    background: var(--border);
    margin: 6px 8px;
  }

  .toc-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: none;
    background: transparent;
    border-radius: var(--radius-sm);
    color: var(--muted);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }

  .toc-item:hover {
    background: var(--hover);
    color: var(--text);
  }

  .toc-item--active {
    background: var(--active);
    color: var(--accent);
    font-weight: 500;
  }

  .toc-item--locked {
    color: var(--muted);
  }

  .toc-item__mark {
    width: 14px;
    display: inline-flex;
    justify-content: center;
    flex-shrink: 0;
    font-size: 12px;
  }

  .toc-item__mark--done {
    color: var(--success);
  }

  .toc-item__label {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .toc-item__lock {
    font-size: 11px;
    color: var(--muted);
    background: var(--hover);
    padding: 1px 6px;
    border-radius: var(--radius-pill);
  }

  .session-shell__toc-foot {
    padding: 10px 14px;
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--success);
  }

  .session-shell__stage {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 24px 28px;
    display: flex;
    flex-direction: column;
    align-items: center;
  }

  .session-shell--compact .session-shell__stage {
    padding: 16px;
  }
</style>
