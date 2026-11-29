<script lang="ts">
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import ConfirmDialog from '../primitives/ConfirmDialog.svelte';
  import Button from '../primitives/Button.svelte';
  import { formatCapturedShortcut, normalizeShortcutArrows, getShortcutLabel, RESERVED_SHORTCUTS, SHORTCUT_CATALOG } from '../../lib/stores/shortcuts.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';

  export type SettingsPopupSpec =
    | 'POP-31'
    | 'POP-31-valid'
    | 'POP-32'
    | 'POP-34'
    | 'POP-35'
    | 'POP-36'
    | 'POP-37'
    | 'POP-41'
    | 'POP-42'
    | 'POP-43'
    | 'POP-43-confirmed';

  interface Props {
    spec: SettingsPopupSpec | null;
    busy?: boolean;
    shortcutActionId?: string;
    shortcutActionLabel?: string;
    modelName?: string;
    modelSizeLabel?: string;
    freeDiskLabel?: string;
    deleteConfirmWord?: 'XÓA' | 'DELETE';
    restoreImpactItems?: readonly string[];
    deleteImpactItems?: readonly string[];
    inlinePreview?: boolean;
    onClose?: () => void;
    onConfirm?: (payload?: string) => void;
  }

  let {
    spec,
    busy = false,
    shortcutActionId,
    shortcutActionLabel,
    modelName = 'Qwen3 1.7B',
    modelSizeLabel,
    freeDiskLabel,
    deleteConfirmWord = 'XÓA',
    restoreImpactItems,
    deleteImpactItems,
    inlinePreview = false,
    onClose,
    onConfirm,
  }: Props = $props();

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
  let capturedKeys = $state('⌘ O');
  let conflictMessage = $state('');
  let captureEl = $state<HTMLDivElement | null>(null);

  function computeShortcutConflict(keys: string): string {
    const key = keys.split(' ').at(-1) ?? '';
    const validKey = (/^.$/u.test(key) && !/\p{Cc}/u.test(key)) ||
      /^(F[1-9]|F1[0-2]|Tab|Space|Esc|Enter|Return|Backspace|Delete)$/.test(key);
    if (!validKey) return isEn ? 'Choose a supported shortcut key.' : 'Hãy chọn phím tắt được hỗ trợ.';
    if (RESERVED_SHORTCUTS.has(keys)) {
      return isEn
        ? 'This shortcut is reserved by the system.'
        : 'Tổ hợp này thuộc phím tắt cố định của hệ thống.';
    }
    const overrides = settingsStore.values['shortcuts.overrides'];
    const conflict = SHORTCUT_CATALOG.find((entry) => {
      if (shortcutActionId && entry.id === shortcutActionId) return false;
      const bound = overrides[entry.id] ?? entry.defaultKeys;
      return normalizeShortcutArrows(bound) === keys;
    });
    if (!conflict) return '';
    const conflictName = getShortcutLabel(conflict, isEn ? 'en' : 'vi');
    return isEn
      ? `Already assigned to ${conflictName}. Choose another shortcut.`
      : `Tổ hợp này đã được dùng cho ${conflictName}. Chọn phím khác.`;
  }

  $effect(() => {
    if (spec === 'POP-31' || spec === 'POP-31-valid') {
      queueMicrotask(() => captureEl?.focus());
    }
    if (spec === 'POP-31-valid') {
      if (inlinePreview) {
        capturedKeys = '⌘ ⇧ K';
        conflictMessage = '';
      } else {
        const entry = shortcutActionId
          ? SHORTCUT_CATALOG.find((s) => s.id === shortcutActionId)
          : undefined;
        const bound =
          (shortcutActionId ? settingsStore.values['shortcuts.overrides'][shortcutActionId] : undefined) ??
          entry?.defaultKeys ??
          '⇧ ⌘ K';
        capturedKeys = bound;
        conflictMessage = computeShortcutConflict(bound);
      }
    } else if (spec === 'POP-31') {
      capturedKeys = '⌘ O';
      conflictMessage = isEn
        ? 'Already assigned to Import documents. Choose another shortcut.'
        : 'Tổ hợp này đã được dùng cho Nhập tài liệu. Chọn phím khác.';
    }
  });

  function handleShortcutKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' || e.key === 'Tab') return;
    e.preventDefault();
    const formatted = formatCapturedShortcut(e);
    if (!formatted) return;
    capturedKeys = formatted;
    conflictMessage = computeShortcutConflict(formatted);
  }
  const resolvedShortcutActionLabel = $derived(
    shortcutActionLabel ?? (isEn ? 'Global search' : 'Tìm kiếm toàn ứng dụng'),
  );
  const pop43Confirmed = $derived(spec === 'POP-43-confirmed');
  const pop43Description = $derived(
    pop43Confirmed
      ? (isEn ? 'Permanently delete knowledge, in-app sources, and progress. Keeps models, backups, and external files.' : 'Xóa vĩnh viễn kiến thức, nguồn lưu trong app và tiến độ. Giữ model, bản sao lưu và file ngoài.')
      : (isEn ? 'Permanently delete learning data inside the app. Back up first if needed. Does not remove models, backups, or external source files.' : 'Xóa vĩnh viễn dữ liệu học trong ứng dụng. Hãy sao lưu trước nếu cần giữ lại. Không xóa model, backup hoặc tài liệu gốc bên ngoài.'),
  );
  const pop43Impacts = $derived(
    pop43Confirmed
      ? []
      : (deleteImpactItems && deleteImpactItems.length > 0
          ? deleteImpactItems
          : isEn
            ? ['Topics, chapters, lessons, and sources', 'Flashcards, Q&A, Mini Games, and review schedules']
            : ['Chủ đề, chương, bài và tài liệu nguồn', 'Flashcard, Q&A, Mini Game và lịch ôn']),
  );
  const pop43InitialText = $derived(pop43Confirmed ? deleteConfirmWord : '');
</script>

{#if spec === 'POP-31' || spec === 'POP-31-valid'}
  <ModalDialog closeDisabled={busy} title={isEn ? 'Change shortcut' : 'Thay đổi phím tắt'} width={480} {inlinePreview} onClose={() => onClose?.()}>
    <div class="sp-stack" data-testid="popup-pop-31">
      <div class="t-body-sm t-text-muted">{isEn ? 'Action' : 'Thao tác'}: {resolvedShortcutActionLabel}</div>
      <div
        bind:this={captureEl}
        class="sp-capture"
        role="textbox"
        tabindex="0"
        aria-label={isEn ? 'Press new key combination' : 'Nhấn tổ hợp phím mới'}
        onkeydown={handleShortcutKeydown}
      >
        <kbd class="sp-capture__kbd">{capturedKeys}</kbd>
        <span class="t-caption t-text-muted">{isEn ? 'Press new key combination' : 'Nhấn tổ hợp phím mới'}</span>
      </div>
      {#if conflictMessage}
        <p class="t-caption sp-error">{conflictMessage}</p>
      {/if}
    </div>
    {#snippet footer()}
      <Button disabled={busy}
        variant="ghost"
        onclick={() => {
          const entry = shortcutActionId
            ? SHORTCUT_CATALOG.find((s) => s.id === shortcutActionId)
            : undefined;
          const defaultKeys = entry?.defaultKeys ?? '⌘ K';
          capturedKeys = defaultKeys;
          conflictMessage = computeShortcutConflict(defaultKeys);
        }}
      >
        {isEn ? 'Default' : 'Mặc định'}
      </Button>
      <Button disabled={busy} variant="secondary" onclick={onClose}>{isEn ? 'Cancel' : 'Hủy'}</Button>
      <Button variant="primary" disabled={busy || Boolean(conflictMessage)} onclick={() => onConfirm?.(capturedKeys)}>
        {isEn ? 'Save shortcut' : 'Lưu phím tắt'}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-32'}
  <ConfirmDialog busy={busy}
    title={isEn ? 'Reset all shortcuts?' : 'Đặt lại toàn bộ phím tắt?'}
    description={isEn ? 'Custom shortcuts revert to defaults. macOS permissions remain unchanged.' : 'Các phím tắt tùy chỉnh trở về bộ phím mặc định. Không thay đổi quyền macOS.'}
    confirmLabel={isEn ? 'Reset' : 'Đặt lại'}
    cancelLabel={isEn ? 'Cancel' : 'Hủy'}
    width={420}
    popId="POP-32"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('reset-shortcuts')}
  />
{:else if spec === 'POP-34'}
  <ModalDialog closeDisabled={busy} title={modelName} width={620} {inlinePreview} onClose={() => onClose?.()}>
    <div class="sp-stack" data-testid="popup-pop-34">
      <div class="t-caption t-text-muted">{isEn ? 'Inline confirmation' : 'Xác nhận nội tuyến tại dòng model'} · {modelSizeLabel ?? '1,28 GB'} · GGUF Q4_K_M</div>
      <div class="t-body-sm">{isEn ? 'Download source: Hugging Face' : 'Nguồn tải: Hugging Face'}</div>
      <div class="t-body-sm t-text-muted">{isEn ? 'Free disk space' : 'Dung lượng trống'}: {freeDiskLabel ?? (isEn ? '18 GB (sample)' : '18 GB (mẫu)')}</div>
      <p class="t-caption t-text-muted sp-p">
        {isEn ? 'Internet is required to download. Once installed, the model works offline.' : 'Cần Internet để tải. Sau khi cài đặt, model hoạt động offline.'}
      </p>
    </div>
    {#snippet footer()}
      <Button disabled={busy} variant="secondary" onclick={onClose}>{isEn ? 'Cancel' : 'Hủy'}</Button>
      <Button disabled={busy} variant="primary" onclick={() => onConfirm?.('start-download')}>{isEn ? 'Start download' : 'Bắt đầu tải'}</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-35'}
  <ConfirmDialog busy={busy}
    title={isEn ? 'Cancel model download?' : 'Hủy tải model?'}
    description={isEn ? `Downloading ${modelName} will stop and partial files will be deleted.` : `Tác vụ tải ${modelName} sẽ dừng và phần file tải dở sẽ bị xóa.`}
    cancelLabel={isEn ? 'Continue download' : 'Tiếp tục tải'}
    confirmLabel={isEn ? 'Cancel download' : 'Hủy tải'}
    destructive={true}
    width={420}
    popId="POP-35"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('cancel-download')}
  />
{:else if spec === 'POP-36'}
  <ModalDialog closeDisabled={busy} title={isEn ? 'Disable busy AI?' : 'Tắt AI đang xử lý?'} width={480} {inlinePreview} onClose={() => onClose?.()}>
    <div class="sp-stack" data-testid="popup-pop-36">
      <p class="t-body-sm t-text-muted sp-p">
        {isEn ? 'AI is analyzing documents. Choose how to stop safely.' : 'AI đang phân tích tài liệu. Chọn cách dừng để giữ dữ liệu an toàn.'}
      </p>
      <button type="button" class="sp-choice" onclick={() => onConfirm?.('finish-then-off')}>
        <span class="sp-choice__title">{isEn ? 'Finish current task then turn off' : 'Hoàn thành rồi tắt'}</span>
        <span class="t-caption t-text-muted">{isEn ? 'Keep current task, do not start new AI tasks.' : 'Giữ tác vụ hiện tại, không bắt đầu tác vụ AI mới.'}</span>
      </button>
      <button type="button" class="sp-choice" onclick={() => onConfirm?.('safe-cancel')}>
        <span class="sp-choice__title">{isEn ? 'Safe cancel then turn off' : 'Hủy an toàn rồi tắt'}</span>
        <span class="t-caption t-text-muted">{isEn ? 'Stop at a safe checkpoint, keeping saved progress.' : 'Dừng tại điểm an toàn, giữ phần đã lưu.'}</span>
      </button>
    </div>
    {#snippet footer()}
      <Button disabled={busy} variant="secondary" onclick={onClose}>{isEn ? 'Back' : 'Quay lại'}</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-37'}
  <ConfirmDialog busy={busy}
    title={isEn ? `Delete ${modelName}?` : `Xóa ${modelName}?`}
    description={isEn ? `Frees about ${modelSizeLabel ?? '1.28 GB'}. Knowledge, Flashcards, Q&A, games, and progress are preserved.` : `Giải phóng khoảng ${modelSizeLabel ?? '1,28 GB'}. Kiến thức, Flashcard, Q&A, game và tiến độ được giữ nguyên.`}
    cancelLabel={isEn ? 'Cancel' : 'Hủy'}
    confirmLabel={isEn ? 'Delete model' : 'Xóa model'}
    destructive={true}
    width={420}
    popId="POP-37"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('delete-model')}
  />
{:else if spec === 'POP-41'}
  <ConfirmDialog busy={busy}
    title={isEn ? 'Restore backup?' : 'Khôi phục bản sao lưu?'}
    description={isEn ? 'Current data will be replaced. A safety backup is created before restoring.' : 'Dữ liệu hiện tại sẽ được thay thế. Ứng dụng tạo bản sao an toàn trước khi khôi phục.'}
    impactItems={restoreImpactItems && restoreImpactItems.length > 0
      ? restoreImpactItems
      : isEn
        ? ['Backup validation is not available']
        : [
            'Chưa có kết quả kiểm tra bản sao lưu',
            'Tài liệu nguồn và lịch sử học',
            'Cài đặt và lịch ôn FSRS',
          ]}
    cancelLabel={isEn ? 'Cancel' : 'Hủy'}
    confirmLabel={isEn ? 'Restore' : 'Khôi phục'}
    width={520}
    popId="POP-41"
    confirmDisabled={!restoreImpactItems?.length && !inlinePreview}
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('restore-backup')}
  />
{:else if spec === 'POP-42'}
  <ConfirmDialog busy={busy}
    title={isEn ? 'Reset all settings?' : 'Đặt lại toàn bộ cài đặt?'}
    description={isEn ? 'Restores appearance, shortcuts, sound, notifications, AI, and backup schedule to defaults. Does not delete knowledge or model files.' : 'Khôi phục giao diện, phím tắt, âm thanh, thông báo, AI và lịch sao lưu về mặc định. Không xóa kiến thức hoặc file model.'}
    cancelLabel={isEn ? 'Cancel' : 'Hủy'}
    confirmLabel={isEn ? 'Reset' : 'Đặt lại'}
    destructive={true}
    width={420}
    popId="POP-42"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('reset-settings')}
  />
{:else if spec === 'POP-43' || spec === 'POP-43-confirmed'}
  <ConfirmDialog busy={busy}
    title={isEn ? 'Delete all knowledge?' : 'Xóa toàn bộ kiến thức?'}
    description={pop43Description}
    impactItems={pop43Impacts}
    requireTextMatch={deleteConfirmWord}
    requireTextLabel={isEn ? `Type ${deleteConfirmWord} to confirm` : `Nhập ${deleteConfirmWord} để xác nhận`}
    initialTypedText={pop43InitialText}
    cancelLabel={isEn ? 'Cancel' : 'Hủy'}
    confirmLabel={isEn ? 'Delete data' : 'Xóa dữ liệu'}
    destructive={true}
    width={520}
    popId="POP-43"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('delete-all-data')}
  />
{/if}

<style>
  .sp-stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sp-p {
    margin: 0;
  }

  .sp-capture {
    padding: 20px;
    border-radius: var(--radius-button);
    border: 1px dashed var(--control-border);
    background: var(--hover);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    outline: none;
  }

  .sp-capture:focus-visible {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--active);
  }

  .sp-capture__kbd {
    padding: 6px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    border: 1px solid var(--border);
    font-family: var(--font-code);
    font-size: 16px;
    font-weight: 600;
    color: var(--text);
  }

  .sp-error {
    margin: 0;
    color: var(--error);
  }

  .sp-choice {
    width: 100%;
    padding: 12px 14px;
    border-radius: var(--radius-button);
    border: 1px solid var(--border);
    background: var(--surface);
    display: flex;
    flex-direction: column;
    gap: 2px;
    text-align: left;
    cursor: pointer;
  }

  .sp-choice:hover {
    border-color: var(--accent);
    background: var(--hover);
  }

  .sp-choice__title {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
  }
</style>
