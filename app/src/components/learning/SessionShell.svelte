<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { TopicItem } from '../../lib/types/domain';
  import Icon from '../primitives/Icon.svelte';
  import Button from '../primitives/Button.svelte';
  import IconButton from '../primitives/IconButton.svelte';
  import ContextMenu, { type MenuOption } from '../primitives/ContextMenu.svelte';

  interface Props {
    topic: TopicItem;
    breadcrumb: string;
    activeItemKey: string;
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
    onSelectLesson?: (lessonId: string) => void;
    onSelectSummary?: () => void;
    onSelectPractice?: (kind: 'flashcard' | 'qa' | 'game') => void;
    onMenuAction?: (id: string) => void;
    children?: Snippet;
  }

  let {
    topic,
    breadcrumb,
    activeItemKey,
    progressPercent = 40,
    focusMode = false,
    outlineOpen = true,
    compact = false,
    practiceUnlocked = false,
    allLessonsDone = false,
    summaryDone = false,
    saveStatusLabel = 'Đã lưu tiến độ',
    onBack,
    onToggleFocus,
    onToggleOutline,
    onSelectLesson,
    onSelectSummary,
    onSelectPractice,
    onMenuAction,
    children,
  }: Props = $props();

  let expandedChapterIds = $state<string[]>(['ch-1']);
  let menuOpen = $state(false);

  const showOutline = $derived(!focusMode && outlineOpen && !compact);
  const completedLessonsCount = $derived(
    allLessonsDone
      ? 3
      : topic.chapters.reduce((acc, ch) => acc + ch.lessons.filter((l) => l.completed).length, 0),
  );
  const totalLessonsCount = $derived(
    topic.chapters.reduce((acc, ch) => acc + ch.lessons.length, 0) || 9,
  );

  const moreItems: MenuOption[] = [
    { id: 'source', label: 'Xem nguồn tham chiếu', onSelect: () => onMenuAction?.('source') },
    { id: 'options', label: 'Tùy chọn luyện tập…', onSelect: () => onMenuAction?.('options') },
    { id: 'report', label: 'Đánh dấu nội dung cần kiểm tra…', onSelect: () => onMenuAction?.('report') },
    { id: 'restart', label: 'Bắt đầu lại phiên…', separatorBefore: true, onSelect: () => onMenuAction?.('restart') },
    { id: 'finish', label: 'Kết thúc phiên…', onSelect: () => onMenuAction?.('finish') },
  ];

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
        Học tập
      </Button>
      <span class="session-shell__sep">/</span>
      <span class="session-shell__crumb">{breadcrumb}</span>
    </div>

    <div class="session-shell__right">
      <Button variant={focusMode ? 'secondary' : 'ghost'} size="sm" onclick={onToggleFocus}>
        {focusMode ? 'Thoát tập trung' : 'Tập trung'}
      </Button>
      {#if !focusMode}
        <IconButton
          icon="panel-left"
          ariaLabel="Bật/tắt mục lục"
          size={16}
          active={outlineOpen}
          onclick={onToggleOutline}
        />
      {/if}
      <div class="session-shell__menu-wrap">
        <IconButton
          icon="more-horizontal"
          ariaLabel="Tùy chọn phiên học"
          size={16}
          onclick={() => { menuOpen = !menuOpen; }}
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
      <aside class="session-shell__toc" aria-label="Mục lục kiến thức">
        <div class="session-shell__toc-head">
          <div class="session-shell__toc-topic">{topic.title}</div>
          <div class="k-caption k-text-muted">Mục lục kiến thức</div>
          <div class="k-caption k-text-muted k-tabular">{completedLessonsCount}/{totalLessonsCount} bài hoàn thành</div>
        </div>

        <nav class="session-shell__toc-tree">
          {#each topic.chapters as chapter, chIdx}
            {@const isExpanded = expandedChapterIds.includes(chapter.id)}
            {@const unlocked = chIdx === 0 ? practiceUnlocked || chapter.practiceUnlocked : chapter.practiceUnlocked}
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
                    {@const isDone = chIdx === 0 && allLessonsDone ? true : lesson.completed}
                    <button
                      type="button"
                      class="toc-item"
                      class:toc-item--active={activeItemKey === lesson.id}
                      onclick={() => onSelectLesson?.(lesson.id)}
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
                    class:toc-item--active={activeItemKey === 'summary'}
                    onclick={onSelectSummary}
                  >
                    <span class="toc-item__mark" class:toc-item__mark--done={summaryDone || unlocked}>
                      {summaryDone || unlocked ? '✓' : '○'}
                    </span>
                    <span class="toc-item__label">Tổng kết chương</span>
                  </button>

                  <div class="toc-ch__divider"></div>

                  <button
                    type="button"
                    class="toc-item toc-item--practice"
                    class:toc-item--active={activeItemKey === 'flashcard'}
                    class:toc-item--locked={!unlocked}
                    onclick={() => onSelectPractice?.('flashcard')}
                  >
                    <span class="toc-item__mark">{unlocked ? '›' : ''}</span>
                    <span class="toc-item__label">Flashcard</span>
                    {#if !unlocked}
                      <span class="toc-item__lock">Khóa</span>
                    {/if}
                  </button>

                  <button
                    type="button"
                    class="toc-item toc-item--practice"
                    class:toc-item--active={activeItemKey === 'qa'}
                    class:toc-item--locked={!unlocked}
                    onclick={() => onSelectPractice?.('qa')}
                  >
                    <span class="toc-item__mark">{unlocked ? '›' : ''}</span>
                    <span class="toc-item__label">Q&amp;A</span>
                    {#if !unlocked}
                      <span class="toc-item__lock">Khóa</span>
                    {/if}
                  </button>

                  <button
                    type="button"
                    class="toc-item toc-item--practice"
                    class:toc-item--active={activeItemKey === 'game'}
                    class:toc-item--locked={!unlocked}
                    onclick={() => onSelectPractice?.('game')}
                  >
                    <span class="toc-item__mark">{unlocked ? '›' : ''}</span>
                    <span class="toc-item__label">Mini Game</span>
                    {#if !unlocked}
                      <span class="toc-item__lock">Khóa</span>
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

    <main class="session-shell__stage">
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
    background: var(--bg-main);
    overflow: hidden;
  }

  .session-shell__header {
    height: var(--header-height);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 16px;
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
    color: var(--text-muted);
  }

  .session-shell__crumb {
    font-size: var(--font-body);
    font-weight: 500;
    color: var(--text-primary);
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
    transition: width var(--dur-normal) var(--ease-standard);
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
    background: var(--bg-sidebar);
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
    font-size: var(--font-body);
    font-weight: 600;
    color: var(--text-primary);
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
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    border-radius: var(--radius-sm);
  }

  .toc-ch__toggle:hover {
    background: var(--surface-hover);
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
    color: var(--text-secondary);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }

  .toc-item:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .toc-item--active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }

  .toc-item--locked {
    color: var(--text-muted);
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
    color: var(--text-muted);
    background: var(--bg-subtle);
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
