<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../primitives/Icon.svelte';
  import { normalizeSearchText } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { isTauriRuntime } from '../../lib/adapters/tauri-native';
  import { ipcCommands } from '../../lib/ipc/commands';
  import type { TopicItem } from '../../lib/types/domain';

  interface SearchResultRow {
    id: string;
    group: 'CHỦ ĐỀ' | 'BÀI HỌC' | 'ÔN LUYỆN' | 'TÀI LIỆU';
    title: string;
    subtitle: string;
    topicId: string;
    entityId?: string;
    kind: 'topic' | 'lesson' | 'practice' | 'source';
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
  let backdropEl: HTMLDivElement | undefined = $state();
  let dialogEl: HTMLDivElement | undefined = $state();
  let remoteRows = $state<SearchResultRow[] | null>(null);
  let searching = $state(false);

  $effect(() => {
    query = initialQuery;
  });

  $effect(() => {
    const q = query.trim();
    activeIndex = 0;
    remoteRows = null;
    if (inlinePreview || !isTauriRuntime() || !q) {
      searching = false;
      return;
    }
    searching = true;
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
                : h.group_kind === 'practice'
                  ? 'ÔN LUYỆN'
                  : h.group_kind === 'source'
                    ? 'TÀI LIỆU'
                    : 'CHỦ ĐỀ',
            title: h.title,
            subtitle: h.subtitle,
            topicId: h.topic_id,
            entityId: h.entity_id,
            kind:
              h.group_kind === 'lesson'
                ? 'lesson'
                : h.group_kind === 'practice'
                  ? 'practice'
                  : h.group_kind === 'source'
                    ? 'source'
                    : 'topic',
          }));
          searching = false;
        })
        .catch(() => {
          if (!cancelled) {
            remoteRows = null;
            searching = false;
          }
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
        entityId: t.id,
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
            entityId: les.id,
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
          entityId: src.id,
          kind: 'source',
        });
      }
    }
    return rows;
  });

  const filtered = $derived.by(() => {
    if (searching) return [];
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

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
  function groupHeading(g: SearchResultRow['group']): string {
    if (!isEn) return g;
    if (g === 'CHỦ ĐỀ') return 'TOPICS';
    if (g === 'BÀI HỌC') return 'LESSONS';
    if (g === 'ÔN LUYỆN') return 'PRACTICE';
    return 'SOURCES';
  }
  const grouped = $derived.by(() => {
    const groups: { name: SearchResultRow['group']; items: SearchResultRow[] }[] = [];
    for (const g of ['CHỦ ĐỀ', 'BÀI HỌC', 'ÔN LUYỆN', 'TÀI LIỆU'] as const) {
      const items = filtered.filter((r) => r.group === g);
      if (items.length > 0) groups.push({ name: g, items });
    }
    return groups;
  });

  const flatOrdered = $derived(grouped.flatMap((g) => g.items));

  function handleKeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === 'Tab' && dialogEl) {
      const focusables = dialogEl.querySelectorAll<HTMLElement>(
        'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
      );
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (e.shiftKey && (document.activeElement === first || document.activeElement === dialogEl)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    } else if (e.key === 'ArrowDown' && flatOrdered.length > 0) {
      e.preventDefault();
      activeIndex = (activeIndex + 1) % flatOrdered.length;
    } else if (e.key === 'ArrowUp' && flatOrdered.length > 0) {
      e.preventDefault();
      activeIndex = (activeIndex - 1 + flatOrdered.length) % flatOrdered.length;
    } else if (e.key === 'Enter' && !searching && flatOrdered[activeIndex]) {
      e.preventDefault();
      onSelect(flatOrdered[activeIndex]);
      onClose();
    }
  }

  onMount(() => {
    if (inlinePreview) return;
    const previousFocused =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const modifiedSiblings: HTMLElement[] = [];
    if (backdropEl?.parentElement) {
      for (const sibling of backdropEl.parentElement.children) {
        if (
          sibling instanceof HTMLElement &&
          sibling !== backdropEl &&
          !sibling.classList.contains('k-toast-host') &&
          !sibling.inert
        ) {
          sibling.inert = true;
          modifiedSiblings.push(sibling);
        }
      }
    }
    inputEl?.focus();
    return () => {
      for (const sibling of modifiedSiblings) {
        sibling.inert = false;
      }
      if (previousFocused && document.contains(previousFocused)) {
        previousFocused.focus();
      }
    };
  });
</script>

{#snippet panelContent()}
  <div
    bind:this={dialogEl}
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
      <h2 class="gs-title">{isEn ? 'Search' : 'Tìm kiếm'}</h2>
      <button type="button" class="gs-close" aria-label={isEn ? 'Close' : 'Đóng'} data-action-id="POP-01.close" onclick={onClose}>
        <Icon name="x" size={16} />
      </button>
    </div>

    <div class="gs-input-bar">
      <Icon name="search" size={16} />
      <input
        bind:this={inputEl}
        type="search"
        class="gs-input"
        placeholder={isEn ? 'Search your knowledge…' : 'Tìm trong kiến thức…'}
        bind:value={query}
        data-action-id="POP-01.search"
      />
      {#if query.length > 0}
        <button
          type="button"
          class="gs-clear"
          aria-label={isEn ? 'Clear search' : 'Xóa từ khóa'}
          data-action-id="POP-01.clear-search"
          onclick={() => { query = ''; inputEl?.focus(); }}
        >
          <Icon name="x" size={14} />
        </button>
      {/if}
    </div>

    <div class="gs-body">
      {#if searching}
        <div class="gs-empty">
          <p>{isEn ? 'Searching…' : 'Đang tìm kiếm…'}</p>
        </div>
      {:else if grouped.length === 0}
        <div class="gs-empty">
          {#if query.trim().length > 0}
            <p>{isEn ? `No results matching “${query}”.` : `Không tìm thấy kết quả phù hợp cho “${query}”.`}</p>
            <button type="button" class="gs-empty__btn" onclick={() => { query = ''; inputEl?.focus(); }}>{isEn ? 'Clear search' : 'Xóa từ khóa'}</button>
          {:else}
            <p>{isEn ? 'No searchable knowledge yet. Import documents or create a topic.' : 'Chưa có dữ liệu nào để tìm kiếm. Hãy nhập tài liệu hoặc tạo chủ đề mới.'}</p>
          {/if}
        </div>
      {:else}
        {#each grouped as group (group.name)}
          <div class="gs-group">
            <div class="gs-group__label">{groupHeading(group.name)}</div>
            {#each group.items as item (item.id)}
              {@const flatIdx = flatOrdered.findIndex((f) => f.id === item.id)}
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
      <span>{isEn ? '↑↓ Navigate' : '↑↓ Điều hướng'}</span>
      <span>{isEn ? 'Enter Open' : 'Enter Mở'}</span>
      <span>{isEn ? 'Esc Close' : 'Esc Đóng'}</span>
    </div>
  </div>
{/snippet}

{#if inlinePreview}
  {@render panelContent()}
{:else}
  <div
    bind:this={backdropEl}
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

  .gs-input::-webkit-search-cancel-button {
    -webkit-appearance: none;
    appearance: none;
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
