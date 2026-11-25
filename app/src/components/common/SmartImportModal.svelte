<script lang="ts">
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import Button from '../primitives/Button.svelte';
  import Select from '../primitives/Select.svelte';
  import Icon from '../primitives/Icon.svelte';
  import type { FolderItem, TopicItem } from '../../lib/types/domain';

  export interface PendingImportFile {
    id: string;
    name: string;
    sizeLabel: string;
    error?: string;
  }

  interface Props {
    folders: readonly FolderItem[];
    topics?: readonly TopicItem[];
    initialFiles?: PendingImportFile[];
    defaultTarget?: string;
    defaultFolderId?: string;
    inlinePreview?: boolean;
    onAddFiles: () => void;
    onOpenAiSettings: () => void;
    onSubmit: (files: PendingImportFile[], target: string, folderId: string) => void;
    onClose: () => void;
  }

  let {
    folders,
    topics,
    initialFiles = [
      { id: 'f1', name: 'Prompt.pdf', sizeLabel: '2,4 MB' },
      { id: 'f2', name: 'Notes.md', sizeLabel: '24 KB' },
      { id: 'f3', name: 'Example.docx', sizeLabel: '80 KB' },
    ],
    defaultTarget = 'auto',
    defaultFolderId = 'folder-unclassified',
    inlinePreview = false,
    onAddFiles,
    onOpenAiSettings,
    onSubmit,
    onClose,
  }: Props = $props();

  let files = $state<PendingImportFile[]>([]);
  let targetMode = $state('auto');
  let folderId = $state('folder-unclassified');

  $effect(() => {
    files = [...initialFiles];
    targetMode = defaultTarget;
    folderId = defaultFolderId || folders[0]?.id || 'folder-unclassified';
  });

  const validCount = $derived(files.filter((f) => !f.error).length);

  const targetOptions = $derived.by(() => {
    const opts = [{ value: 'auto', label: 'Tự tạo chủ đề từ tài liệu' }];
    if (topics) {
      for (const t of topics) {
        opts.push({ value: `existing:${t.id}`, label: `Thêm vào chủ đề: ${t.title}` });
      }
    } else {
      opts.push({ value: 'existing:topic-ai-prompt', label: 'Thêm vào chủ đề: AI & Prompt' });
    }
    opts.push({ value: 'group', label: 'Gom nhóm thành một chủ đề mới' });
    return opts;
  });

  const folderOptions = $derived(folders.map((f) => ({ value: f.id, label: f.name })));

  function removeFile(id: string) {
    files = files.filter((f) => f.id !== id);
  }
</script>

<ModalDialog
  title="Nhập tài liệu"
  width={560}
  popId="POP-02"
  {inlinePreview}
  onClose={onClose}
>
  <div class="imp-list-head" data-ui-id="UI-003">
    <span class="imp-count">{files.length} tài liệu đã chọn</span>
    <button type="button" class="imp-add-link" data-action-id="IMP-01" onclick={onAddFiles}>
      + Thêm tài liệu
    </button>
  </div>

  <div class="imp-files">
    {#each files as file (file.id)}
      <div class="imp-file-row" class:imp-file-row--error={Boolean(file.error)}>
        <Icon name="file-text" size={16} />
        <span class="imp-file-row__name">{file.name}</span>
        <span class="imp-file-row__size">{file.sizeLabel}</span>
        <button
          type="button"
          class="imp-file-row__rm"
          aria-label="Bỏ {file.name}"
          data-action-id="IMP-02"
          data-entity-id={file.id}
          onclick={() => removeFile(file.id)}
        >
          <Icon name="x" size={14} />
        </button>
      </div>
      {#if file.error}
        <p class="imp-file-err">{file.error}</p>
      {/if}
    {/each}
  </div>

  <Select
    label="Đích nhập"
    bind:value={targetMode}
    options={targetOptions}
    actionId="IMP-03"
  />

  {#if !targetMode.startsWith('existing:')}
    <Select
      label="Thư mục"
      bind:value={folderId}
      options={folderOptions}
      actionId="IMP-04"
    />
  {/if}

  <div class="imp-policy">
    <p class="imp-policy__text">Xử lý: Tự động · AI cục bộ nếu đã cho phép</p>
    <button type="button" class="imp-policy__link" data-action-id="IMP-05" onclick={onOpenAiSettings}>
      AI Offline
    </button>
  </div>

  {#snippet footer()}
    <Button variant="secondary" actionId="IMP-07" onclick={onClose}>Hủy</Button>
    <Button
      variant="primary"
      disabled={validCount === 0}
      actionId="IMP-06"
      onclick={() => onSubmit(files, targetMode, folderId)}
    >
      Nhập tài liệu
    </Button>
  {/snippet}
</ModalDialog>

<style>
  .imp-list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    font-size: var(--text-body-sm);
  }

  .imp-count {
    font-weight: 500;
    color: var(--text);
  }

  .imp-add-link {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--accent);
  }

  .imp-files {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: none;
  }

  .imp-file-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 34px;
    padding: 4px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    font-size: var(--text-body-sm);
    color: var(--muted);
  }

  .imp-file-row--error {
    border-color: var(--error);
    background: var(--error-soft);
  }

  .imp-file-row__name {
    color: var(--text);
    font-weight: 500;
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .imp-file-row__size {
    font-size: var(--text-caption);
    color: var(--muted);
  }

  .imp-file-row__rm {
    width: 24px;
    height: 24px;
    border-radius: 4px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
  }

  .imp-file-row__rm:hover {
    background: var(--hover);
    color: var(--text);
  }

  .imp-file-err {
    font-size: var(--text-caption);
    color: var(--error);
    margin-top: -4px;
  }

  .imp-policy {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding-top: 0;
  }

  .imp-policy__text {
    font-size: var(--text-body-sm);
    color: var(--muted);
  }

  .imp-policy__link {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--accent);
  }
</style>
