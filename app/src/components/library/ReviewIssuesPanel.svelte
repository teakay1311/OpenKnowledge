<script lang="ts">
  import SidePanel from '../primitives/SidePanel.svelte';
  import Button from '../primitives/Button.svelte';
  import Select from '../primitives/Select.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import type { ReviewIssueItem } from '../../lib/types/domain';

  interface Props {
    issues: readonly ReviewIssueItem[];
    onOpenEditor: (issue: ReviewIssueItem) => void;
    onApplySelected: (ids: string[]) => void;
    onClose: () => void;
  }

  let { issues, onOpenEditor, onApplySelected, onClose }: Props = $props();

  let typeFilter = $state('all');
  let reasonFilter = $state('all');
  let selectedIds = $state<string[]>([]);
  let comparingId = $state<string | null>(null);

  $effect(() => {
    selectedIds = issues.filter((i) => i.selected).map((i) => i.id);
    const firstProp = issues.find((i) => i.kind === 'proposal');
    comparingId = firstProp ? firstProp.id : null;
  });

  const filtered = $derived(
    issues.filter((i) => {
      if (typeFilter !== 'all' && i.kind !== typeFilter) return false;
      if (reasonFilter === 'ocr') return i.reason.toLowerCase().includes('ocr') || i.reason.toLowerCase().includes('trích');
      if (reasonFilter === 'conflict') return i.kind === 'proposal' || i.reason.toLowerCase().includes('mâu thuẫn');
      return true;
    }),
  );
  const comparingItem = $derived(issues.find((i) => i.id === comparingId) ?? null);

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
  title="Phần cần kiểm tra"
  subtitle="{issues.length} mục cần kiểm tra · {issues.filter((i) => i.kind === 'proposal').length} đề xuất cập nhật"
  width={520}
  uiId="UI-015"
  {onClose}
>
  <div class="rv-filters">
    <Select
      bind:value={typeFilter}
      compact
      options={[
        { value: 'all', label: 'Tất cả loại' },
        { value: 'lesson', label: 'Bài học' },
        { value: 'qa', label: 'Q&A' },
        { value: 'flashcard', label: 'Flashcard' },
        { value: 'proposal', label: 'Đề xuất cập nhật' },
      ]}
    />
    <Select
      bind:value={reasonFilter}
      compact
      options={[
        { value: 'all', label: 'Tất cả lý do' },
        { value: 'ocr', label: 'Trích xuất / OCR' },
        { value: 'conflict', label: 'Mâu thuẫn nguồn' },
      ]}
    />
  </div>

  <div class="rv-list">
    {#each filtered as issue (issue.id)}
      <div class="rv-row">
        <Checkbox
          checked={selectedIds.includes(issue.id)}
          ariaLabel="Chọn {issue.title}"
          onchange={() => toggleSelect(issue.id)}
        />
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
            So sánh
          </Button>
        {:else}
          <Button
            variant="secondary"
            size="sm"
            actionId="UI-015.open"
            entityId={issue.id}
            onclick={() => onOpenEditor(issue)}
          >
            Mở
          </Button>
        {/if}
      </div>
    {/each}
  </div>

  {#if comparingItem && comparingItem.oldText && comparingItem.newText}
    <div class="rv-diff">
      <div class="rv-diff__head">So sánh đề xuất ({comparingItem.sourceLabel})</div>
      <div class="rv-diff__box rv-diff__box--old">
        <span class="t-caption">Bản hiện hành</span>
        <p>{comparingItem.oldText}</p>
      </div>
      <div class="rv-diff__box rv-diff__box--new">
        <span class="t-caption">Đề xuất mới</span>
        <p>{comparingItem.newText}</p>
      </div>
    </div>
  {/if}

  {#snippet footer()}
    <Button variant="secondary" actionId="UI-015.later" onclick={onClose}>Để sau</Button>
    <Button
      variant="primary"
      disabled={selectedIds.length === 0}
      actionId="UI-015.apply"
      onclick={() => onApplySelected(selectedIds)}
    >
      Áp dụng mục hợp lệ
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
