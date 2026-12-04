<script lang="ts">
  import { isTopModal, registerModal } from '../../lib/ui/modal-stack';
  import { onMount } from 'svelte';
  import Icon from '../primitives/Icon.svelte';
  import { normalizeSearchText } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { isTauriRuntime } from '../../lib/adapters/tauri-native';
  import { ipcCommands, formatSystemTitle, type SearchCursor, type SearchHitProjection } from '../../lib/ipc/commands';
  import { IpcCallError } from '../../lib/ipc/client';
  import type { TopicItem } from '../../lib/types/domain';

  export interface SearchResultRow {
    id: string;
    group: 'CHỦ ĐỀ' | 'BÀI HỌC' | 'ÔN LUYỆN' | 'TÀI LIỆU';
    title: string;
    subtitle: string;
    topicId: string;
    entityId?: string;
    kind: 'topic' | 'lesson' | 'practice' | 'source';
    entityKind?: string | null;
    templateId?: string | null;
    snippet?: SearchHitProjection['snippet'];
    systemTitle?: SearchHitProjection['system_title'];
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
  let searchError = $state<string | null>(null);
  let pageError = $state(false);
  let loadingMore = $state(false);
  let nextCursor = $state<SearchCursor | null>(null);
  let retrySequence = $state(0);
  let queryEpoch = 0;
  function mapHit(hit: SearchHitProjection): SearchResultRow {
    return { id:`${hit.group_kind}-${hit.topic_id}-${hit.entity_id}`,group:hit.group_kind === 'lesson' ? 'BÀI HỌC' : hit.group_kind === 'practice' ? 'ÔN LUYỆN' : hit.group_kind === 'source' ? 'TÀI LIỆU' : 'CHỦ ĐỀ',
      title:hit.title,subtitle:hit.subtitle,topicId:hit.topic_id,entityId:hit.entity_id,
      kind:hit.group_kind === 'lesson' ? 'lesson' : hit.group_kind === 'practice' ? 'practice' : hit.group_kind === 'source' ? 'source' : 'topic',
      entityKind:hit.entity_kind,templateId:hit.template_id,snippet:hit.snippet,systemTitle:hit.system_title };
  }
  async function loadMore() {
    if (!nextCursor || loadingMore) return;
    const epoch=queryEpoch; const cursor=nextCursor; const q=query.trim();
    loadingMore=true; pageError=false;
    try {
      const page=await ipcCommands.getSearchPage(q,20,cursor);
      if (epoch!==queryEpoch) return;
      const seen=new Set((remoteRows ?? []).map(row=>row.id));
      remoteRows=[...(remoteRows ?? []),...page.items.map(mapHit).filter(row=>!seen.has(row.id))];
      nextCursor=page.next_cursor;
    } catch(error) {
      if(epoch!==queryEpoch)return;
      if(error instanceof IpcCallError && error.code==='SEARCH_CURSOR_STALE') retrySequence++;
      else pageError=true;
    } finally { if(epoch===queryEpoch)loadingMore=false; }
  }
  function snippetSegments(snippet: NonNullable<SearchHitProjection['snippet']>) {
    const segments: {text:string;hit:boolean}[]=[];let offset=0;
    for(const [start,end] of snippet.matches) {
      if(!Number.isSafeInteger(start)||!Number.isSafeInteger(end)||start<offset||end<=start||end>snippet.text.length)continue;
      segments.push({text:snippet.text.slice(offset,start),hit:false},{text:snippet.text.slice(start,end),hit:true});offset=end;
    }
    segments.push({text:snippet.text.slice(offset),hit:false});return segments;
  }

  $effect(() => {
    query = initialQuery;
  });

  $effect(() => {
    const q = query.trim(); void retrySequence;
    const epoch=++queryEpoch;
    activeIndex=0;remoteRows=null;nextCursor=null;searchError=null;pageError=false;loadingMore=false;
    if (inlinePreview || !isTauriRuntime()) { searching=false;return; }
    searching=true;
    const timer=setTimeout(() => {
      void ipcCommands.getSearchPage(q,20).then(page=> {
        if(epoch!==queryEpoch)return;
        remoteRows=page.items.map(mapHit);nextCursor=page.next_cursor;searching=false;
      }).catch(error=> {
        if(epoch!==queryEpoch)return;
        searchError=error instanceof IpcCallError ? error.code : 'SEARCH_FAILED';
        remoteRows=[];searching=false;
      });
    },150);
    return () => {clearTimeout(timer);if(epoch===queryEpoch)queryEpoch++;};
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
          id: `s-${t.id}-${src.id}`,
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
      return [];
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
    } else if (e.key === 'Enter' && e.target === inputEl && !searching && flatOrdered[activeIndex]) {
      e.preventDefault();
      onSelect(flatOrdered[activeIndex]);
      onClose();
    }
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.isComposing || e.defaultPrevented || !isTopModal(backdropEl)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    onClose();
  }

  onMount(() => {
    if (inlinePreview) return;
    const previousFocused =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const releaseModal = backdropEl ? registerModal(backdropEl) : () => {};
    window.addEventListener('keydown', handleWindowKeydown, true);
    inputEl?.focus();
    return () => {
      window.removeEventListener('keydown', handleWindowKeydown, true);
      releaseModal();
      if (previousFocused && document.contains(previousFocused) && !previousFocused.closest('[inert]')) {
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
    aria-label={isEn ? 'Search all knowledge' : 'Tìm kiếm toàn ứng dụng'}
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
      {:else if searchError}
        <div class="gs-empty" role="alert">
          <p>{isEn ? 'Could not load search results.' : 'Không tải được kết quả tìm kiếm.'} ({searchError})</p>
          <button type="button" class="gs-empty__btn" onclick={() => { retrySequence++; }}>{isEn ? 'Retry' : 'Thử lại'}</button>
        </div>
      {:else if grouped.length === 0}
        <div class="gs-empty">
          {#if query.trim().length > 0}
            <p>{isEn ? `No results matching “${query}”.` : `Không tìm thấy kết quả phù hợp cho “${query}”.`}</p>
            <button type="button" class="gs-empty__btn" onclick={() => { query = ''; inputEl?.focus(); }}>{isEn ? 'Clear search' : 'Xóa từ khóa'}</button>
          {:else}
            <p>{isEn ? 'Type to search your knowledge. No recent topics.' : 'Nhập từ khóa để tìm kiến thức. Chưa có chủ đề truy cập gần đây.'}</p>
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
                <span class="gs-row__title">{formatSystemTitle(item.title,item.systemTitle,settingsStore.values['appearance.locale'])}</span>
                <span class="gs-row__meta">{item.subtitle}</span>
                {#if item.snippet}
                  <span class="gs-row__snippet">{#each snippetSegments(item.snippet) as segment}{#if segment.hit}<mark>{segment.text}</mark>{:else}{segment.text}{/if}{/each}</span>
                {/if}
                <Icon name="chevron-right" size={14} />
              </button>
            {/each}
          </div>
        {/each}
        {#if nextCursor}
          {#if pageError}<p role="alert">{isEn ? 'Could not load more results.' : 'Không tải được kết quả tiếp theo.'}</p>{/if}
          <button type="button" class="gs-empty__btn" disabled={loadingMore} onclick={() => void loadMore()}>{loadingMore ? (isEn ? 'Loading…' : 'Đang tải…') : pageError ? (isEn ? 'Retry' : 'Thử lại') : (isEn ? 'Load more' : 'Tải thêm')}</button>
        {/if}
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
  .gs-row__snippet { grid-column: 1 / -1; grid-row: 2; font-size: 12px; overflow-wrap: anywhere; color: var(--muted); }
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
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    column-gap: 10px;
    row-gap: 2px;
    color: var(--text);
    text-align: left;
  }

  .gs-row:hover,
  .gs-row--active {
    background: var(--active);
  }

  .gs-row__title {
    grid-column: 1;
    grid-row: 1;
    min-width: 0;
    font-size: var(--text-body);
    font-weight: 500;
  }

  .gs-row__meta {
    grid-column: 2;
    grid-row: 1;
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
