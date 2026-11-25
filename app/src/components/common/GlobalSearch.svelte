<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../primitives/Icon.svelte';
  import { normalizeSearchText } from '../../lib/i18n';
  import { isTauriRuntime } from '../../lib/adapters/tauri-native';
  import { ipcCommands } from '../../lib/ipc/commands';
  import type { TopicItem } from '../../lib/types/domain';

  interface SearchResultRow {
    id: string;
    group: 'CHỦ ĐỀ' | 'BÀI HỌC' | 'TÀI LIỆU';
    title: string;
    subtitle: string;
    topicId: string;
    kind: 'topic' | 'lesson' | 'source';
  }

  interface Props {
    topics: readonly TopicItem[];
    initialQuery?: string;
    inlinePreview?: boolean;
    onSelect: (row: SearchResultRow) => void;
    onClose: () => void;
  }

  let { topics, initialQuery = '', inlinePreview = false, onSelect, onClose }: Props = $props();
  let query = $state('');
  let activeIndex = $state(0);
  let inputEl: HTMLInputElement | undefined = $state();
  let remoteRows = $state<SearchResultRow[] | null>(null);

  $effect(() => {
    query = initialQuery;
  });

  $effect(() => {
    const q = query.trim();
    if (inlinePreview || !isTauriRuntime() || !q) {
      remoteRows = null;
      return;
    }
    let cancelled = false;
    const timer = setTimeout(() => {
      void ipcCommands
        .getSearchResults(q, 20)
        .then((hits) => {
          if (cancelled) return;
          remoteRows = hits.map((h) => ({
            id: `${h.group_kind}-${h.entity_id}`,
            group:
              h.group_kind === 'lesson'
                ? 'BÀI HỌC'
                : h.group_kind === 'source'
                  ? 'TÀI LIỆU'
                  : 'CHỦ ĐỀ',
            title: h.title,
            subtitle: h.subtitle,
            topicId: h.topic_id,
            kind:
              h.group_kind === 'lesson'
                ? 'lesson'
                : h.group_kind === 'source'
                  ? 'source'
                  : 'topic',
          }));
        })
        .catch(() => {
          if (!cancelled) remoteRows = null;
        });
    }, 100);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });

  const allRows = $derived.by(() => {
    const rows: SearchResultRow[] = [];
    for (const t of topics) {
      rows.push({
        id: `t-${t.id}`,
        group: 'CHỦ ĐỀ',
        title: t.title,
        subtitle: t.folderName,
        topicId: t.id,
        kind: 'topic',
      });
      for (const ch of t.chapters) {
        for (const les of ch.lessons) {
          rows.push({
            id: `l-${les.id}`,
            group: 'BÀI HỌC',
            title: les.title,
            subtitle: `${t.title} · Chương ${ch.order}`,
            topicId: t.id,
            kind: 'lesson',
          });
        }
      }
      for (const src of t.sources) {
        rows.push({
          id: `s-${src.id}`,
          group: 'TÀI LIỆU',
          title: src.filename,
          subtitle: t.title,
          topicId: t.id,
          kind: 'source',
        });
      }
    }
    return rows;
  });

  const filtered = $derived.by(() => {
    if (remoteRows !== null) {
      return remoteRows;
    }
    const q = normalizeSearchText(query);
    if (!q) {
      // Blank query: recent accessible items (§5.4)
      return [
        allRows.find((r) => r.group === 'CHỦ ĐỀ'),
        allRows.find((r) => r.group === 'BÀI HỌC'),
        allRows.find((r) => r.group === 'TÀI LIỆU'),
      ].filter((r): r is SearchResultRow => Boolean(r));
    }
    return allRows
      .filter(
        (r) => normalizeSearchText(r.title).includes(q) || normalizeSearchText(r.subtitle).includes(q),
      )
      .slice(0, 20);
  });

  const grouped = $derived.by(() => {
    const groups: { name: SearchResultRow['group']; items: SearchResultRow[] }[] = [];
    for (const g of ['CHỦ ĐỀ', 'BÀI HỌC', 'TÀI LIỆU'] as const) {
      const items = filtered.filter((r) => r.group === g);
      if (items.length > 0) groups.push({ name: g, items });
    }
    return groups;
  });

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    } else if (e.key === 'ArrowDown' && filtered.length > 0) {
      e.preventDefault();
      activeIndex = (activeIndex + 1) % filtered.length;
    } else if (e.key === 'ArrowUp' && filtered.length > 0) {
      e.preventDefault();
      activeIndex = (activeIndex - 1 + filtered.length) % filtered.length;
    } else if (e.key === 'Enter' && filtered[activeIndex]) {
      e.preventDefault();
      onSelect(filtered[activeIndex]);
      onClose();
    }
  }

  onMount(() => {
    if (!inlinePreview) inputEl?.focus();
  });
</script>

{#snippet panelContent()}
  <div
    class="gs-dialog"
    role="dialog"
    aria-modal="true"
    aria-label="Tìm kiếm toàn ứng dụng"
    tabindex="-1"
    data-ui-id="UI-002"
    data-pop-id="POP-01"
    onkeydown={handleKeydown}
  >
    <div class="gs-header">
      <h2 class="gs-title">Tìm kiếm</h2>
      <button type="button" class="gs-close" aria-label="Đóng" data-action-id="POP-01.close" onclick={onClose}>
        <Icon name="x" size={16} />
      </button>
    </div>

    <div class="gs-input-bar">
      <Icon name="search" size={16} />
      <input
        bind:this={inputEl}
        type="search"
        class="gs-input"
        placeholder="Tìm trong kiến thức…"
        bind:value={query}
        data-action-id="POP-01.search"
      />
      {#if query.length > 0}
        <button
          type="button"
          class="gs-clear"
          aria-label="Xóa từ khóa"
          data-action-id="POP-01.clear-search"
          onclick={() => (query = '')}
        >
          <Icon name="x" size={14} />
        </button>
      {/if}
    </div>

    <div class="gs-body">
      {#if grouped.length === 0}
        <div class="gs-empty">
          <p>Không tìm thấy kết quả phù hợp cho “{query}”.</p>
          <button type="button" class="gs-empty__btn" onclick={() => (query = '')}>Xóa từ khóa</button>
        </div>
      {:else}
        {#each grouped as group (group.name)}
          <div class="gs-group">
            <div class="gs-group__label">{group.name}</div>
            {#each group.items as item (item.id)}
              {@const flatIdx = filtered.findIndex((f) => f.id === item.id)}
              <button
                type="button"
                class="gs-row"
                class:gs-row--active={flatIdx === activeIndex}
                data-action-id="POP-01.select"
                data-entity-id={item.id}
                onclick={() => {
                  onSelect(item);
                  onClose();
                }}
              >
                <span class="gs-row__title">{item.title}</span>
                <span class="gs-row__meta">{item.subtitle}</span>
                <Icon name="chevron-right" size={14} />
              </button>
            {/each}
          </div>
        {/each}
      {/if}
    </div>

    <div class="gs-footer">
      <span>↑↓ Điều hướng</span>
      <span>Enter Mở</span>
      <span>Esc Đóng</span>
    </div>
  </div>
{/snippet}

{#if inlinePreview}
  {@render panelContent()}
{:else}
  <div
    class="gs-backdrop"
    role="presentation"
    onmousedown={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
  >
    {@render panelContent()}
  </div>
{/if}

<style>
  .gs-backdrop {
    position: fixed;
    inset: 0;
    background: var(--overlay);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 72px 16px 16px;
    z-index: 100;
  }

  .gs-dialog {
    width: min(600px, calc(100vw - 32px));
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-dialog);
    box-shadow: var(--shadow-modal);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .gs-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 20px 10px;
  }

  .gs-title {
    font-size: var(--text-card-title);
    font-weight: 600;
    color: var(--text);
  }

  .gs-close,
  .gs-clear {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
  }

  .gs-close:hover,
  .gs-clear:hover {
    background: var(--hover);
    color: var(--text);
  }

  .gs-input-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 20px 12px;
    padding: 0 12px;
    height: 40px;
    background: var(--bg);
    border: 1px solid var(--control-border);
    border-radius: var(--radius-button);
    color: var(--muted);
  }

  .gs-input-bar:focus-within {
    outline: var(--focus-width) solid var(--focus);
    outline-offset: var(--focus-offset);
  }

  .gs-input {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: var(--text-body);
    outline: none;
  }

  .gs-body {
    max-height: 300px;
    overflow-y: auto;
    padding: 4px 12px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .gs-group__label {
    font-size: var(--text-micro);
    font-weight: 600;
    letter-spacing: 0.04em;
    color: var(--muted);
    padding: 4px 8px;
  }

  .gs-row {
    width: 100%;
    min-height: 38px;
    padding: 8px 10px;
    border-radius: var(--radius-button);
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text);
    text-align: left;
  }

  .gs-row:hover,
  .gs-row--active {
    background: var(--active);
  }

  .gs-row__title {
    flex: 1;
    font-size: var(--text-body);
    font-weight: 500;
  }

  .gs-row__meta {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .gs-empty {
    padding: 24px;
    text-align: center;
    color: var(--muted);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .gs-empty__btn {
    color: var(--accent);
    font-weight: 600;
    font-size: var(--text-body-sm);
  }

  .gs-footer {
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 10px 20px;
    border-top: 1px solid var(--border);
    background: var(--bg);
    font-size: var(--text-caption);
    color: var(--muted);
  }
</style>
