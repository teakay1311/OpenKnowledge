<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import type { TopicItem } from '../../lib/types/domain';
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import Icon from '../primitives/Icon.svelte';

  interface Props {
    open: boolean;
    topics: TopicItem[];
    selectedTopicId: string;
    inlinePreview?: boolean;
    onSelect?: (topicId: string) => void;
    onClose?: () => void;
  }

  let { open, topics, selectedTopicId, inlinePreview = false, onSelect, onClose }: Props = $props();
  let query = $state('');

  $effect(() => {
    if (!open) query = '';
  });

  const filtered = $derived(
    topics.filter((t) => t.title.toLowerCase().includes(query.trim().toLowerCase())),
  );

  function topicSummary(topic: TopicItem): string {
    const chCount = topic.chapters.length;
    const doneCh = topic.chapters.filter((c) => c.summaryCompleted).length;
    if (topic.completedLessons === 0) {
      return t(`${chCount} chương · Chưa học`);
    }
    return t(`${doneCh}/${chCount} chương đã đọc xong`);
  }
</script>

{#if open}
  <ModalDialog title={t("Chọn chủ đề học tập")} width={560} {inlinePreview} onClose={() => onClose?.()}>
    <div class="topic-picker" data-testid="topic-picker-panel">
      <div class="topic-picker__search">
        <Icon name="search" size={16} class="topic-picker__icon" />
        <input
          type="text"
          bind:value={query}
          placeholder={t("Tìm chủ đề…")}
          aria-label={t("Tìm chủ đề học tập")}
        />
      </div>

      <div class="topic-picker__list" role="listbox" aria-label={t("Danh sách chủ đề")}>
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
            <span class="t-caption t-text-muted">· {topicSummary(topic)}</span>
          </button>
        {:else}
          <p class="t-body-sm t-text-muted topic-picker__empty">{t("Không tìm thấy chủ đề phù hợp.")}</p>
        {/each}
      </div>
    </div>
  </ModalDialog>
{/if}

<style>
  .topic-picker {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .topic-picker__search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    height: 36px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--muted);
  }

  .topic-picker__search input {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: var(--text-body);
    outline: none;
  }

  .topic-picker__list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 280px;
    overflow-y: auto;
  }

  .topic-picker__row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg);
    color: var(--text);
    text-align: left;
    cursor: pointer;
    font-size: var(--text-body-sm);
  }

  .topic-picker__row:hover {
    background: var(--hover);
  }

  .topic-picker__row--active {
    background: var(--active);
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
