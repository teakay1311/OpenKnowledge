<script lang="ts">
  import { onDestroy } from 'svelte';
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import Button from '../primitives/Button.svelte';
  import Select from '../primitives/Select.svelte';
  import Icon from '../primitives/Icon.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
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
    onRemoveFile?: (fileId: string) => void;
    onOpenAiSettings: () => void;
    onSubmit: (files: PendingImportFile[], target: string, folderId: string) => void | Promise<void>;
    onClose: () => void;
    onBusyChange?: (busy: boolean) => void;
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
    onRemoveFile,
    onOpenAiSettings,
    onSubmit,
    onClose,
    onBusyChange,
  }: Props = $props();

  let files = $state<PendingImportFile[]>([]);
  let targetMode = $state('auto');
  let folderId = $state('folder-unclassified');
  let submitting = $state(false);
  let initializedDefaults = false;
  $effect(() => { onBusyChange?.(submitting); });
  onDestroy(() => onBusyChange?.(false));

  $effect(() => {
    files = [...initialFiles];
  });

  $effect(() => {
    const dt = defaultTarget;
    const df = defaultFolderId || folders[0]?.id || 'folder-unclassified';
    if (!initializedDefaults) {
      initializedDefaults = true;
      targetMode = dt;
      folderId = df;
    } else if (folders.length > 0 && !folders.some((f) => f.id === folderId)) {
      folderId = df;
    }
  });

  const validCount = $derived(files.filter((f) => !f.error).length);
  const hasJsonFile = $derived(files.some((f) => !f.error && f.name.toLowerCase().endsWith('.json')));

  $effect(() => {
    if (hasJsonFile && targetMode !== 'auto') {
      targetMode = 'auto';
    }
  });

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');

  const targetOptions = $derived.by(() => {
    const opts = [{ value: 'auto', label: isEn ? 'Auto-create topic from documents' : 'Tự tạo chủ đề từ tài liệu' }];
    if (hasJsonFile) {
      return opts;
    }
    if (topics) {
      for (const t of topics) {
        opts.push({ value: `existing:${t.id}`, label: isEn ? `Add to topic: ${t.title}` : `Thêm vào chủ đề: ${t.title}` });
      }
    } else {
      opts.push({ value: 'existing:topic-ai-prompt', label: isEn ? 'Add to topic: AI & Prompt' : 'Thêm vào chủ đề: AI & Prompt' });
    }
    opts.push({ value: 'group', label: isEn ? 'Group into one new topic' : 'Gom nhóm thành một chủ đề mới' });
    return opts;
  });

  const folderOptions = $derived(folders.map((f) => ({ value: f.id, label: f.name })));

  function removeFile(id: string) {
    if (submitting) return;
    files = files.filter((f) => f.id !== id);
    onRemoveFile?.(id);
  }
</script>

<ModalDialog
  closeDisabled={submitting}
  title={isEn ? 'Import documents' : 'Nhập tài liệu'}
  width={560}
  popId="POP-02"
  {inlinePreview}
  onClose={onClose}
>
  <div class="imp-list-head" data-ui-id="UI-003">
    <span class="imp-count">{isEn ? `${files.length} files selected` : `${files.length} tài liệu đã chọn`}</span>
    <button type="button" class="imp-add-link" data-action-id="IMP-01" disabled={submitting} onclick={onAddFiles}>
      {isEn ? '+ Add documents' : '+ Thêm tài liệu'}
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
          disabled={submitting}
          aria-label={isEn ? `Remove ${file.name}` : `Bỏ ${file.name}`}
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
    label={isEn ? 'Destination' : 'Đích nhập'}
    bind:value={targetMode}
    options={targetOptions}
    actionId="IMP-03"
  />
  {#if hasJsonFile}
    <p class="imp-policy__text">{isEn ? 'JSON packages only create new topics using the package structure in the selected folder.' : 'Gói JSON chỉ hỗ trợ tạo chủ đề mới theo cấu trúc gói trong thư mục đã chọn.'}</p>
  {/if}

  {#if !targetMode.startsWith('existing:')}
    <Select
      label={isEn ? 'Folder' : 'Thư mục'}
      bind:value={folderId}
      options={folderOptions}
      actionId="IMP-04"
    />
  {/if}

  <div class="imp-policy">
    <p class="imp-policy__text">{isEn ? 'Processing: Automatic · Local AI if enabled' : 'Xử lý: Tự động · AI cục bộ nếu đã cho phép'}</p>
    <button type="button" class="imp-policy__link" data-action-id="IMP-05" disabled={submitting} onclick={() => { if (!submitting) onOpenAiSettings(); }}>
      {isEn ? 'Offline AI' : 'AI Offline'}
    </button>
  </div>

  {#snippet footer()}
    <Button variant="secondary" disabled={submitting} actionId="IMP-07" onclick={onClose}>{isEn ? 'Cancel' : 'Hủy'}</Button>
    <Button
      variant="primary"
      disabled={validCount === 0 || submitting}
      actionId="IMP-06"
      onclick={async () => {
        if (validCount === 0 || submitting) return;
        submitting = true;
        try {
          await onSubmit(files, targetMode, folderId);
        } finally {
          submitting = false;
        }
      }}
    >
      {isEn ? 'Import documents' : 'Nhập tài liệu'}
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
