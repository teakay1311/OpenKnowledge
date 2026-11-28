<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { untrack } from 'svelte';
  import Button from '../primitives/Button.svelte';
  import IconButton from '../primitives/IconButton.svelte';
  import Input from '../primitives/Input.svelte';
  import Select from '../primitives/Select.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import StatusBadge, { type BadgeTone } from '../primitives/StatusBadge.svelte';
  import ContextMenu, { type MenuOption } from '../primitives/ContextMenu.svelte';
  import { getMessages, normalizeSearchText } from '../../lib/i18n';
  import { appStore } from '../../lib/stores/app-state.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import type { LayoutMetrics } from '../../lib/stores/layout';
  import type { FolderItem, TopicItem, TopicReadiness } from '../../lib/types/domain';

  interface Props {
    topics: readonly TopicItem[];
    folders: readonly FolderItem[];
    layout: LayoutMetrics;
    initialQuery?: string;
    initialSelectedIds?: string[];
    selectionReset?: number;
    onOpenTopic: (topicId: string) => void;
    onQuickAction: (topic: TopicItem) => void;
    onOpenCreateTopic: () => void;
    onOpenCreateFolder: () => void;
    onOpenFolderManager: () => void;
    onTopicMenuAction: (action: string, topic: TopicItem) => void;
    onBulkAction: (action: 'move' | 'export' | 'delete', ids: string[]) => void;
  }

  let {
    topics,
    folders,
    layout,
    initialQuery = '',
    initialSelectedIds = [],
    selectionReset = 0,
    onOpenTopic,
    onQuickAction,
    onOpenCreateTopic,
    onOpenCreateFolder,
    onOpenFolderManager,
    onTopicMenuAction,
    onBulkAction,
  }: Props = $props();

  const m = $derived(getMessages(settingsStore.values['appearance.locale']));
  let query = $state(appStore.libraryFilterQuery);
  let folderFilter = $state(appStore.libraryFilterFolder);
  let statusFilter = $state(appStore.libraryFilterStatus);
  let sortBy = $state(appStore.librarySort);
  let selectedIds = $state<string[]>([]);
  let lastSelectionReset = untrack(() => selectionReset);
  $effect(() => {
    if (selectionReset !== lastSelectionReset) { selectedIds = []; lastSelectionReset = selectionReset; }
    const valid = new Set(topics.map(topic => topic.id));
    const selected = untrack(() => selectedIds);
    if (selected.some(id => !valid.has(id))) selectedIds = selected.filter(id => valid.has(id));
  });
  let createMenuOpen = $state(false);
  let openRowMenuId = $state<string | null>(null);

  let initialSelectionApplied = false;
  $effect(() => {
    if (initialQuery) query = initialQuery;
    if (!initialSelectionApplied) {
      selectedIds = [...initialSelectedIds];
      initialSelectionApplied = true;
    }
  });

  $effect(() => {
    appStore.libraryFilterQuery = query;
    appStore.libraryFilterFolder = folderFilter;
    appStore.libraryFilterStatus = statusFilter;
    appStore.librarySort = sortBy;
  });

  $effect(() => {
    const validIds = new Set(filtered.map((t) => t.id));
    const currentSelected = untrack(() => selectedIds);
    const pruned = currentSelected.filter((id) => validIds.has(id));
    if (pruned.length !== currentSelected.length) {
      selectedIds = pruned;
    }
  });

  $effect(() => {
    const curFolder = untrack(() => folderFilter);
    if (curFolder !== 'all' && !folders.some((f) => f.id === curFolder)) {
      folderFilter = 'all';
    }
  });

  const folderOptions = $derived([
    { value: 'all', label: t("Tất cả thư mục") },
    ...folders.map((f) => ({ value: f.id, label: f.name })),
  ]);

  const statusOptions = $derived([
    { value: 'all', label: t("Trạng thái") },
    { value: 'ready', label: t("Sẵn sàng học") },
    { value: 'needs_review', label: t("Cần kiểm tra") },
    { value: 'processing', label: t("Đang xử lý") },
    { value: 'no_lessons', label: t("Chưa có bài học") },
  ]);

  const sortOptions = $derived([
    { value: 'recent', label: t("Gần đây nhất") },
    { value: 'az', label: t("Tên A–Z") },
    { value: 'za', label: t("Tên Z–A") },
    { value: 'progress_desc', label: t("Tiến độ cao → thấp") },
  ]);

  const filtered = $derived.by(() => {
    const q = normalizeSearchText(query);
    let list = topics.filter((t) => {
      if (folderFilter !== 'all' && t.folderId !== folderFilter) return false;
      if (statusFilter !== 'all' && t.readiness !== statusFilter) return false;
      if (q) {
        const hitTitle = normalizeSearchText(t.title).includes(q);
        const hitSrc = t.sources.some((s) => normalizeSearchText(s.filename).includes(q));
        if (!hitTitle && !hitSrc) return false;
      }
      return true;
    });

    if (sortBy === 'az') {
      list = [...list].sort((a, b) => a.title.localeCompare(b.title, 'vi'));
    } else if (sortBy === 'za') {
      list = [...list].sort((a, b) => b.title.localeCompare(a.title, 'vi'));
    } else if (sortBy === 'progress_desc') {
      list = [...list].sort((a, b) => {
        const pa = a.validLessons > 0 ? a.completedLessons / a.validLessons : -1;
        const pb = b.validLessons > 0 ? b.completedLessons / b.validLessons : -1;
        return pb - pa;
      });
    }
    return list;
  });

  const totalSources = $derived(topics.reduce((acc, t) => acc + t.sources.length, 0));
  const allChecked = $derived(filtered.length > 0 && filtered.every((t) => selectedIds.includes(t.id)));
  const someChecked = $derived(selectedIds.length > 0 && !allChecked);

  function toggleAll() {
    if (allChecked) {
      selectedIds = [];
    } else {
      selectedIds = filtered.map((t) => t.id);
    }
  }

  function toggleRow(id: string) {
    if (selectedIds.includes(id)) {
      selectedIds = selectedIds.filter((x) => x !== id);
    } else {
      selectedIds = [...selectedIds, id];
    }
  }

  function clearFilters() {
    query = '';
    folderFilter = 'all';
    statusFilter = 'all';
    selectedIds = [];
  }

  function statusMeta(readiness: TopicReadiness): { label: string; tone: BadgeTone } {
    if (readiness === 'ready') return { label: t("Sẵn sàng học"), tone: 'success' };
    if (readiness === 'needs_review') return { label: t("Cần kiểm tra"), tone: 'warning' };
    if (readiness === 'processing') return { label: t("Đang xử lý"), tone: 'neutral' };
    return { label: t("Chưa có bài học"), tone: 'neutral' };
  }

  function buildTopicMenu(topic: TopicItem): MenuOption[] {
    return [
      { id: 'open', label: t("Mở chi tiết"), onSelect: () => onOpenTopic(topic.id) },
      { id: 'study', label: topic.quickActionLabel, onSelect: () => onQuickAction(topic) },
      { id: 'edit', label: t("Chỉnh sửa thông tin"), separatorBefore: true, onSelect: () => onTopicMenuAction('edit', topic) },
      { id: 'move', label: t("Di chuyển thư mục"), onSelect: () => onTopicMenuAction('move', topic) },
      { id: 'duplicate', label: t("Nhân bản chủ đề"), onSelect: () => onTopicMenuAction('duplicate', topic) },
      { id: 'reprocess', label: t("Tổng hợp lại"), onSelect: () => onTopicMenuAction('reprocess', topic) },
      { id: 'export', label: t("Xuất kiến thức (JSON)"), onSelect: () => onTopicMenuAction('export', topic) },
      { id: 'delete', label: t("Xóa chủ đề"), destructive: true, separatorBefore: true, onSelect: () => onTopicMenuAction('delete', topic) },
    ];
  }
</script>

<div class="lib" data-ui-id="UI-006">
  <div class="lib__top">
    <div>
      <h1 class="t-page-title">{m.library.heading}</h1>
      <p class="t-muted">{m.library.subtitle}</p>
    </div>

    <div class="lib__create-wrap">
      <Button
        variant="secondary"
        actionId="LIB-02"
        onclick={(e) => {
          e.stopPropagation();
          openRowMenuId = null;
          createMenuOpen = !createMenuOpen;
        }}
      >
        {m.common.createNew}
      </Button>
      {#if createMenuOpen}
        <div class="lib__menu-pop">
          <ContextMenu
            width={200}
            items={[
              { id: 'new-topic', label: t("Chủ đề mới"), shortcut: '⌘N', onSelect: onOpenCreateTopic },
              { id: 'new-folder', label: t("Thư mục mới"), onSelect: onOpenCreateFolder },
            ]}
            onClose={() => (createMenuOpen = false)}
          />
        </div>
      {/if}
    </div>
  </div>

  <div class="lib__filters" class:lib__filters--compact={!layout.libraryFullColumns}>
    <div class="lib__search">
      <Input
        type="search"
        leadingIcon="search"
        placeholder={m.library.searchPlaceholder}
        clearable
        bind:value={query}
        actionId="LIB-03"
        clearActionId="LIB-04"
        oninput={() => (selectedIds = [])}
      />
    </div>
    <div class="lib__selects">
      <Select
        bind:value={folderFilter}
        options={folderOptions}
        compact
        actionId="LIB-05"
        onchange={() => (selectedIds = [])}
      />
      <Select
        bind:value={statusFilter}
        options={statusOptions}
        compact
        actionId="LIB-06"
        onchange={() => (selectedIds = [])}
      />
      <Select bind:value={sortBy} options={sortOptions} compact actionId="LIB-07" />
    </div>
  </div>

  {#if selectedIds.length > 0}
    <div class="lib__bulk-bar" role="region" aria-label={t("Thao tác nhiều chủ đề")}>
      <span class="lib__bulk-count">{t("Đã chọn")} {selectedIds.length} {t("chủ đề")}</span>
      <div class="lib__bulk-actions">
        <Button
          variant="secondary"
          size="sm"
          actionId="LIB-BULK.move"
          onclick={() => {
            const ids = [...selectedIds];
            onBulkAction('move', ids);
          }}
        >
          {t("Di chuyển")}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          actionId="LIB-BULK.export"
          onclick={() => {
            const ids = [...selectedIds];
            selectedIds = [];
            onBulkAction('export', ids);
          }}
        >
          {t("Xuất")}
        </Button>
        <Button variant="destructive" size="sm" actionId="LIB-BULK.delete" onclick={() => onBulkAction('delete', selectedIds)}>
          {t("Xóa")}
        </Button>
        <Button variant="ghost" size="sm" actionId="LIB-BULK.clear" onclick={() => (selectedIds = [])}>
          {t("Bỏ chọn")}
        </Button>
      </div>
    </div>
  {:else}
    <div class="lib__count-bar">
      <span class="t-caption">{topics.length} {t("chủ đề ·")} {totalSources} {t("tài liệu")}</span>
      <button type="button" class="lib__folder-link" data-action-id="LIB-09" onclick={onOpenFolderManager}>
        {t("Quản lý thư mục ›")}
      </button>
    </div>
  {/if}

  {#if filtered.length === 0}
    <div class="k-card lib__no-res">
      <h2 class="t-card-title">{t("Không tìm thấy chủ đề phù hợp")}</h2>
      <p class="t-muted">{t("Thử thay đổi từ khóa tìm kiếm hoặc xóa bộ lọc đang áp dụng.")}</p>
      <Button variant="secondary" actionId="LIB-08" onclick={clearFilters}>{t("Xóa bộ lọc")}</Button>
    </div>
  {:else}
    <div class="lib__table">
      {#if layout.libraryFullColumns}
        <div class="lib__thead">
          <div class="lib__col-check">
            <Checkbox checked={allChecked} indeterminate={someChecked} ariaLabel={t("Chọn tất cả")} actionId="LIB-11" onchange={toggleAll} />
          </div>
          <div>{t("Chủ đề")}</div>
          <div>{t("Thư mục")}</div>
          <div>{t("Tiến độ")}</div>
          <div>{t("Trạng thái")}</div>
          <div></div>
        </div>
      {/if}

      {#each filtered as topic (topic.id)}
        {@const st = statusMeta(topic.readiness)}
        {@const pct = topic.validLessons > 0 ? Math.round((100 * topic.completedLessons) / topic.validLessons) : 0}
        <div
          class="lib__row"
          class:lib__row--compact={!layout.libraryFullColumns}
          class:lib__row--selected={selectedIds.includes(topic.id)}
        >
          <div class="lib__col-check">
            <Checkbox
              checked={selectedIds.includes(topic.id)}
              ariaLabel="{t("Chọn")} {topic.title}"
              actionId="LIB-11"
              entityId={topic.id}
              onchange={() => toggleRow(topic.id)}
            />
          </div>

          <button
            type="button"
            class="lib__topic-btn"
            data-action-id="LIB-10"
            data-entity-id={topic.id}
            onclick={() => onOpenTopic(topic.id)}
          >
            <span class="lib__topic-name">{topic.title}</span>
            <span class="lib__topic-sub">
              {topic.sources.length} {t("tài liệu")}{topic.chapters.length > 0 ? ` · ${topic.chapters.length} ${settingsStore.values['appearance.locale'] === 'en' ? 'chapters' : 'chương'}` : ''}
              {#if !layout.libraryFullColumns}
                · {topic.folderName} · {topic.validLessons > 0 ? `${topic.completedLessons}/${topic.validLessons} ${settingsStore.values['appearance.locale'] === 'en' ? 'lessons' : 'bài'}` : '—'}
              {/if}
            </span>
          </button>

          {#if layout.libraryFullColumns}
            <div class="lib__col-folder">{topic.folderName}</div>
            <div class="lib__col-prog">
              <span class="lib__prog-label">
                {topic.validLessons > 0 ? `${topic.completedLessons}/${topic.validLessons} ${settingsStore.values['appearance.locale'] === 'en' ? 'lessons' : 'bài'}` : '—'}
              </span>
              <ProgressBar value={pct} height={4} ariaLabel={topic.title} />
            </div>
            <div class="lib__col-status">
              <StatusBadge label={st.label} tone={st.tone} subtle />
            </div>
          {/if}

          <div class="lib__col-actions">
            <Button
              variant="secondary"
              size="sm"
              actionId="UI-006.quick-action"
              entityId={topic.id}
              onclick={() => onQuickAction(topic)}
            >
              {topic.quickActionLabel}
            </Button>
            <div class="lib__row-menu-wrap">
              <IconButton
                icon="more-horizontal"
                ariaLabel="{t("Thao tác cho")} {topic.title}"
                ariaHaspopup="menu"
                ariaExpanded={openRowMenuId === topic.id}
                actionId="LIB-12"
                entityId={topic.id}
                onclick={(e) => {
                  e.stopPropagation();
                  createMenuOpen = false;
                  openRowMenuId = openRowMenuId === topic.id ? null : topic.id;
                }}
              />
              {#if openRowMenuId === topic.id}
                <div class="lib__menu-pop">
                  <ContextMenu
                    popId="POP-07"
                    items={buildTopicMenu(topic)}
                    onClose={() => (openRowMenuId = null)}
                  />
                </div>
              {/if}
            </div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .lib {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 1120px;
  }

  .lib__top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }

  .lib__create-wrap,
  .lib__row-menu-wrap {
    position: relative;
  }

  .lib__menu-pop {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 65;
  }

  .lib__filters {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .lib__search {
    flex: 1;
    min-width: 240px;
  }

  .lib__selects {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .lib__count-bar,
  .lib__bulk-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
    min-height: 36px;
  }

  .lib__bulk-bar {
    padding: 8px 14px;
    background: var(--active);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
  }

  .lib__bulk-count {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--accent);
  }

  .lib__bulk-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .lib__folder-link {
    font-size: var(--text-body-sm);
    font-weight: 500;
    color: var(--accent);
  }

  .lib__table {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
  }

  .lib__thead,
  .lib__row {
    display: grid;
    grid-template-columns: 44px minmax(220px, 1.8fr) 130px 130px 130px 168px;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
  }

  .lib__thead {
    min-height: 38px;
    background: var(--sidebar);
    border-bottom: 1px solid var(--border);
    border-radius: var(--radius-card) var(--radius-card) 0 0;
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--muted);
  }

  .lib__row {
    min-height: 64px;
    padding-top: 10px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border);
    transition: background-color var(--dur-hover) var(--ease-standard);
  }

  .lib__row:last-child {
    border-bottom: none;
  }

  .lib__row:hover {
    background: var(--hover);
  }

  .lib__row--selected {
    background: var(--active);
  }

  .lib__row--compact {
    grid-template-columns: 40px minmax(0, 1fr) auto;
  }

  .lib__col-check {
    display: flex;
    justify-content: center;
  }

  .lib__topic-btn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    text-align: left;
    gap: 3px;
    min-width: 0;
  }

  .lib__topic-name {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
  }

  .lib__topic-sub {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .lib__col-folder,
  .lib__prog-label {
    font-size: var(--text-body-sm);
    color: var(--text);
  }

  .lib__col-prog {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .lib__col-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .lib__no-res {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
    padding: 40px 24px;
  }
</style>
