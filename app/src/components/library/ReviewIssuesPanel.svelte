<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { untrack } from 'svelte';
  import SidePanel from '../primitives/SidePanel.svelte';
  import Button from '../primitives/Button.svelte';
  import Select from '../primitives/Select.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import type { ReviewIssueItem } from '../../lib/types/domain';

  interface Props {
    issues: readonly ReviewIssueItem[];
    onOpenEditor: (issue: ReviewIssueItem) => void;
    onDismissProposal?: (issue: ReviewIssueItem) => Promise<void>;
    onResolveIssue?: (issue: ReviewIssueItem, action: 'resolve' | 'dismiss') => Promise<void>;
    onApplySelected: (ids: string[]) => void;
    onClose: () => void;
  }

  let { issues, onOpenEditor, onDismissProposal, onResolveIssue, onApplySelected, onClose }: Props = $props();

  let typeFilter = $state('all');
  let reasonFilter = $state('all');
  let selectedIds = $state<string[]>([]);
  let dismissingId = $state<string | null>(null);
  let resolvingId = $state<string | null>(null);
  let comparingId = $state<string | null>(null);
  let initialized = false;

  $effect(() => {
    if (!initialized) {
      initialized = true;
      selectedIds = issues.filter((i) => i.selected && i.kind === 'proposal').map((i) => i.id);
      comparingId = filtered.find((i) => i.kind === 'proposal')?.id ?? null;
    } else {
      const visibleIds = new Set(filtered.filter((i) => i.kind === 'proposal').map((i) => i.id));
      const current = untrack(() => selectedIds);
      const pruned = current.filter((id) => visibleIds.has(id));
      if (pruned.length !== current.length) {
        selectedIds = pruned;
      }
    }
    const curComparing = untrack(() => comparingId);
    if (curComparing && !filtered.some((i) => i.id === curComparing)) comparingId = null;
  });

  const filtered = $derived(
    issues.filter((i) => {
      if (typeFilter !== 'all' && i.kind !== typeFilter) return false;
      if (reasonFilter === 'ocr') {
        const code = i.reasonCode ?? '';
        return code.startsWith('low_ocr_confidence_')
          || code === 'unreadable_scan_page'
          || code === 'markdown_table_limit'
          || code === 'docx_table_grid_inconsistent'
          || i.reason.toLowerCase().includes('ocr')
          || i.reason.toLowerCase().includes('trích');
      }
      if (reasonFilter === 'conflict') return i.kind === 'proposal' || i.reason.toLowerCase().includes('mâu thuẫn');
      return true;
    }),
  );
  const comparingItem = $derived(issues.find((i) => i.id === comparingId) ?? null);

  async function dismissProposal(issue: ReviewIssueItem) {
    if (!onDismissProposal || dismissingId) return;
    dismissingId = issue.id;
    try { await onDismissProposal(issue); }
    finally { dismissingId = null; }
  }

  async function resolveIssue(issue: ReviewIssueItem, action: 'resolve' | 'dismiss') {
    if (!onResolveIssue || resolvingId) return;
    resolvingId = issue.id;
    try { await onResolveIssue(issue, action); }
    finally { resolvingId = null; }
  }

  function toggleSelect(id: string) {
    if (selectedIds.includes(id)) {
      selectedIds = selectedIds.filter((x) => x !== id);
    } else {
      selectedIds = [...selectedIds, id];
    }
  }
</script>

<!-- §A.3: UI-015 logic width 520px -->
<SidePanel
  title={t("Phần cần kiểm tra")}
  subtitle="{issues.length} {t("mục cần kiểm tra ·")} {issues.filter((i) => i.kind === 'proposal').length} {t("đề xuất cập nhật")}"
  width={520}
  uiId="UI-015"
  {onClose}
>
  <div class="rv-filters">
    <Select
      bind:value={typeFilter}
      compact
      options={[
        { value: 'all', label: t("Tất cả loại") },
        { value: 'lesson', label: t("Bài học") },
        { value: 'qa', label: 'Q&A' },
        { value: 'flashcard', label: 'Flashcard' },
        { value: 'game', label: 'Mini Game' },
        { value: 'source', label: t("Tài liệu nguồn") },
        { value: 'proposal', label: t("Đề xuất cập nhật") },
      ]}
    />
    <Select
      bind:value={reasonFilter}
      compact
      options={[
        { value: 'all', label: t("Tất cả lý do") },
        { value: 'ocr', label: t("Trích xuất / OCR") },
        { value: 'conflict', label: t("Mâu thuẫn nguồn") },
      ]}
    />
  </div>

  <div class="rv-list">
    {#each filtered as issue (issue.id)}
      <div class="rv-row">
        {#if issue.kind === 'proposal'}
          <Checkbox
            checked={selectedIds.includes(issue.id)}
            ariaLabel="{t("Chọn")} {issue.title}"
            onchange={() => toggleSelect(issue.id)}
          />
        {/if}
        <div class="rv-row__body">
          <span class="rv-row__title">{issue.title}</span>
          <span class="t-caption">{issue.reason}</span>
        </div>
        {#if issue.kind === 'proposal'}
          <Button
            variant="secondary"
            size="sm"
            actionId="UI-015.compare"
            entityId={issue.id}
            onclick={() => (comparingId = comparingId === issue.id ? null : issue.id)}
          >
            {t("So sánh")}
          </Button>
          {#if onDismissProposal}
            <Button variant="secondary" size="sm" disabled={Boolean(dismissingId)}
              actionId={issue.oldText ? 'UI-015.keep-old' : 'UI-015.discard-proposal'}
              entityId={issue.id} onclick={() => void dismissProposal(issue)}>
              {t(issue.oldText ? 'Giữ bản cũ' : 'Bỏ đề xuất')}
            </Button>
          {/if}
        {:else}
          {#if onResolveIssue}
            <Button
              variant="secondary"
              size="sm"
              disabled={Boolean(resolvingId)}
              actionId="UI-015.resolve"
              entityId={issue.id}
              onclick={() => void resolveIssue(issue, 'resolve')}
            >
              {isEn ? 'Resolve' : 'Đã xử lý'}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={Boolean(resolvingId)}
              actionId="UI-015.dismiss"
              entityId={issue.id}
              onclick={() => void resolveIssue(issue, 'dismiss')}
            >
              {isEn ? 'Dismiss' : 'Bỏ qua'}
            </Button>
          {/if}
          <Button
            variant="secondary"
            size="sm"
            actionId="UI-015.open"
            entityId={issue.id}
            onclick={() => onOpenEditor(issue)}
          >
            {t("Mở")}
          </Button>
        {/if}
      </div>
    {:else}
      <p class="t-body-sm t-text-muted">{t('Không còn mục cần kiểm tra.')}</p>
    {/each}
  </div>

  {#if comparingItem && (comparingItem.oldText || comparingItem.newText)}
    <div class="rv-diff">
      <div class="rv-diff__head">{t("So sánh đề xuất (")}{comparingItem.sourceLabel || t("Tài liệu nguồn")})</div>
      <div class="rv-diff__box rv-diff__box--old">
        <span class="t-caption">{t("Bản hiện hành")}</span>
        <p>{comparingItem.oldText || t("(Trống)")}</p>
      </div>
      <div class="rv-diff__box rv-diff__box--new">
        <span class="t-caption">{t("Đề xuất mới")}</span>
        <p>{comparingItem.newText || t("(Trống)")}</p>
      </div>
    </div>
  {/if}

  {#snippet footer()}
    <Button variant="secondary" actionId="UI-015.later" onclick={onClose}>{t("Để sau")}</Button>
    <Button
      variant="primary"
      disabled={selectedIds.length === 0}
      actionId="UI-015.apply"
      onclick={() => onApplySelected(selectedIds)}
    >
      {t("Áp dụng mục hợp lệ")}
    </Button>
  {/snippet}
</SidePanel>

<style>
  .rv-filters {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }

  .rv-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .rv-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
  }

  .rv-row__body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .rv-row__title {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--text);
  }

  .rv-diff {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
  }

  .rv-diff__head {
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--accent);
  }

  .rv-diff__box {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    font-size: var(--text-body-sm);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .rv-diff__box--old {
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .rv-diff__box--new {
    background: var(--success-soft);
    border: 1px solid var(--success);
  }
</style>
