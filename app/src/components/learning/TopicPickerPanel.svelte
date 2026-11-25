<script lang="ts">
  import type { TopicItem } from '../../lib/types/domain';
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import Icon from '../primitives/Icon.svelte';

  interface Props {
    open: boolean;
    topics: TopicItem[];
    selectedTopicId: string;
    onSelect?: (topicId: string) => void;
    onClose?: () => void;
  }

  let { open, topics, selectedTopicId, onSelect, onClose }: Props = $props();
  let query = $state('');

  const filtered = $derived(
    topics.filter((t) => t.title.toLowerCase().includes(query.trim().toLowerCase())),
  );

  function topicSummary(topic: TopicItem): string {
    const chCount = topic.chapters.length || 3;
    const doneCh = topic.chapters.filter((c) => c.summaryCompleted).length;
    if (topic.completedLessons === 0) {
      return `${chCount} chương · Chưa học`;
    }
    return `${doneCh}/${chCount} chương đã đọc xong`;
  }
</script>

{#if open}
  <ModalDialog title="Chọn chủ đề học tập" width={560} onClose={() => onClose?.()}>
    <div class="topic-picker" data-testid="topic-picker-panel">
      <div class="topic-picker__search">
        <Icon name="search" size={16} class="topic-picker__icon" />
        <input
          type="text"
          bind:value={query}
          placeholder="Tìm chủ đề…"
          aria-label="Tìm chủ đề học tập"
        />
      </div>

      <div class="topic-picker__list" role="listbox" aria-label="Danh sách chủ đề">
        {#each filtered as topic}
          {@const selected = topic.id === selectedTopicId}
          <button
            type="button"
            class="topic-picker__row"
            class:topic-picker__row--active={selected}
            role="option"
            aria-selected={selected}
            onclick={() => {
              onSelect?.(topic.id);
              onClose?.();
            }}
          >
            <span class="topic-picker__check">
              {#if selected}
                <Icon name="check" size={16} />
              {/if}
            </span>
            <span class="topic-picker__title">{topic.title}</span>
            <span class="k-caption k-text-muted">· {topicSummary(topic)}</span>
          </button>
        {:else}
          <p class="k-body-sm k-text-muted topic-picker__empty">Không tìm thấy chủ đề phù hợp.</p>
        {/each}
      </div>
    </div>
  </ModalDialog>
{/if}

<style>
  .topic-picker {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .topic-picker__search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    height: 36px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-main);
    color: var(--text-muted);
  }

  .topic-picker__search input {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--font-body);
    outline: none;
  }

  .topic-picker__list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 280px;
    overflow-y: auto;
  }

  .topic-picker__row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
    font-size: var(--font-body);
  }

  .topic-picker__row:hover {
    background: var(--surface-hover);
  }

  .topic-picker__row--active {
    background: var(--accent-soft);
    border-color: var(--accent);
  }

  .topic-picker__check {
    width: 16px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--accent);
    flex-shrink: 0;
  }

  .topic-picker__title {
    font-weight: 500;
  }

  .topic-picker__empty {
    margin: 12px 0;
    text-align: center;
  }
</style>
