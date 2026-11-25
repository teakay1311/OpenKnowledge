<script lang="ts">
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import ConfirmDialog from '../primitives/ConfirmDialog.svelte';
  import Button from '../primitives/Button.svelte';
  import { formatCapturedShortcut, RESERVED_SHORTCUTS } from '../../lib/stores/shortcuts.svelte';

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
    shortcutActionLabel?: string;
    modelName?: string;
    deleteConfirmWord?: 'XÓA' | 'DELETE';
    deleteImpactItems?: readonly string[];
    inlinePreview?: boolean;
    onClose?: () => void;
    onConfirm?: (payload?: string) => void;
  }

  let {
    spec,
    shortcutActionLabel = 'Tìm kiếm toàn ứng dụng',
    modelName = 'Qwen3 1.7B',
    deleteConfirmWord = 'XÓA',
    deleteImpactItems,
    inlinePreview = false,
    onClose,
    onConfirm,
  }: Props = $props();

  let capturedKeys = $state('⌘ O');
  let conflictMessage = $state('Tổ hợp này đã được dùng cho Nhập tài liệu. Chọn phím khác.');

  $effect(() => {
    if (spec === 'POP-31-valid') {
      capturedKeys = '⌘ ⇧ K';
      conflictMessage = '';
    } else if (spec === 'POP-31') {
      capturedKeys = '⌘ O';
      conflictMessage = 'Tổ hợp này đã được dùng cho Nhập tài liệu. Chọn phím khác.';
    }
  });

  function handleShortcutKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') return;
    e.preventDefault();
    const formatted = formatCapturedShortcut(e);
    if (!formatted) return;
    capturedKeys = formatted;
    if (RESERVED_SHORTCUTS.has(formatted)) {
      conflictMessage = 'Tổ hợp này thuộc phím tắt cố định của hệ thống.';
    } else if (formatted === '⌘ O') {
      conflictMessage = 'Tổ hợp này đã được dùng cho Nhập tài liệu. Chọn phím khác.';
    } else {
      conflictMessage = '';
    }
  }
  const pop43Confirmed = $derived(spec === 'POP-43-confirmed');
  const pop43Description = $derived(
    pop43Confirmed
      ? 'Xóa vĩnh viễn kiến thức, nguồn lưu trong app và tiến độ. Giữ model, bản sao lưu và file ngoài.'
      : 'Xóa vĩnh viễn dữ liệu học trong ứng dụng. Hãy sao lưu trước nếu cần giữ lại. Không xóa model, backup hoặc tài liệu gốc bên ngoài.',
  );
  const pop43Impacts = $derived(
    pop43Confirmed
      ? []
      : (deleteImpactItems && deleteImpactItems.length > 0
          ? deleteImpactItems
          : ['Chủ đề, chương, bài và tài liệu nguồn', 'Flashcard, Q&A, Mini Game và lịch ôn']),
  );
  const pop43InitialText = $derived(pop43Confirmed ? deleteConfirmWord : '');
</script>

{#if spec === 'POP-31' || spec === 'POP-31-valid'}
  <ModalDialog title="Thay đổi phím tắt" width={480} {inlinePreview} onClose={() => onClose?.()}>
    <div class="sp-stack" data-testid="popup-pop-31">
      <div class="t-body-sm t-text-muted">Thao tác: {shortcutActionLabel}</div>
      <div
        class="sp-capture"
        role="textbox"
        tabindex="0"
        aria-label="Nhấn tổ hợp phím mới"
        onkeydown={handleShortcutKeydown}
      >
        <kbd class="sp-capture__kbd">{capturedKeys}</kbd>
        <span class="t-caption t-text-muted">Nhấn tổ hợp phím mới</span>
      </div>
      {#if conflictMessage}
        <p class="t-caption sp-error">{conflictMessage}</p>
      {/if}
    </div>
    {#snippet footer()}
      <Button
        variant="ghost"
        onclick={() => {
          capturedKeys = '⌘ K';
          conflictMessage = '';
        }}
      >
        Mặc định
      </Button>
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" disabled={Boolean(conflictMessage)} onclick={() => onConfirm?.(capturedKeys)}>
        Lưu phím tắt
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-32'}
  <ConfirmDialog
    title="Đặt lại toàn bộ phím tắt?"
    description="Các phím tắt tùy chỉnh trở về bộ phím mặc định. Không thay đổi quyền macOS."
    confirmLabel="Đặt lại"
    width={420}
    popId="POP-32"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('reset-shortcuts')}
  />
{:else if spec === 'POP-34'}
  <ModalDialog title={modelName} width={620} {inlinePreview} onClose={() => onClose?.()}>
    <div class="sp-stack" data-testid="popup-pop-34">
      <div class="t-caption t-text-muted">Xác nhận nội tuyến tại dòng model · 1,28 GB · GGUF Q4_K_M</div>
      <div class="t-body-sm">Nguồn tải: Hugging Face</div>
      <div class="t-body-sm t-text-muted">Dung lượng trống: 18 GB (mẫu)</div>
      <p class="t-caption t-text-muted sp-p">
        Cần Internet để tải. Sau khi cài đặt, model hoạt động offline.
      </p>
    </div>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" onclick={() => onConfirm?.('start-download')}>Bắt đầu tải</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-35'}
  <ConfirmDialog
    title="Hủy tải model?"
    description={`Tác vụ tải ${modelName} sẽ dừng và phần file tải dở sẽ bị xóa.`}
    cancelLabel="Tiếp tục tải"
    confirmLabel="Hủy tải"
    destructive={true}
    width={420}
    popId="POP-35"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('cancel-download')}
  />
{:else if spec === 'POP-36'}
  <ModalDialog title="Tắt AI đang xử lý?" width={480} {inlinePreview} onClose={() => onClose?.()}>
    <div class="sp-stack" data-testid="popup-pop-36">
      <p class="t-body-sm t-text-muted sp-p">
        AI đang phân tích tài liệu. Chọn cách dừng để giữ dữ liệu an toàn.
      </p>
      <button type="button" class="sp-choice" onclick={() => onConfirm?.('finish-then-off')}>
        <span class="sp-choice__title">Hoàn thành rồi tắt</span>
        <span class="t-caption t-text-muted">Giữ tác vụ hiện tại, không bắt đầu tác vụ AI mới.</span>
      </button>
      <button type="button" class="sp-choice" onclick={() => onConfirm?.('safe-cancel')}>
        <span class="sp-choice__title">Hủy an toàn rồi tắt</span>
        <span class="t-caption t-text-muted">Dừng tại điểm an toàn, giữ phần đã lưu.</span>
      </button>
    </div>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Quay lại</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-37'}
  <ConfirmDialog
    title={`Xóa ${modelName}?`}
    description="Giải phóng khoảng 1,28 GB. Kiến thức, Flashcard, Q&A, game và tiến độ được giữ nguyên."
    confirmLabel="Xóa model"
    destructive={true}
    width={420}
    popId="POP-37"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('delete-model')}
  />
{:else if spec === 'POP-41'}
  <ConfirmDialog
    title="Khôi phục bản sao lưu?"
    description="Dữ liệu hiện tại sẽ được thay thế. Ứng dụng tạo bản sao an toàn trước khi khôi phục."
    impactItems={[
      '8 chủ đề · 24 chương · 96 bài',
      'Tài liệu nguồn và lịch sử học',
      'Cài đặt và lịch ôn FSRS',
    ]}
    confirmLabel="Khôi phục"
    width={520}
    popId="POP-41"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('restore-backup')}
  />
{:else if spec === 'POP-42'}
  <ConfirmDialog
    title="Đặt lại toàn bộ cài đặt?"
    description="Khôi phục giao diện, phím tắt, âm thanh, thông báo, AI và lịch sao lưu về mặc định. Không xóa kiến thức hoặc file model."
    confirmLabel="Đặt lại"
    destructive={true}
    width={420}
    popId="POP-42"
    {inlinePreview}
    onCancel={() => onClose?.()}
    onConfirm={() => onConfirm?.('reset-settings')}
  />
{:else if spec === 'POP-43' || spec === 'POP-43-confirmed'}
  <ConfirmDialog
    title="Xóa toàn bộ kiến thức?"
    description={pop43Description}
    impactItems={pop43Impacts}
    requireTextMatch={deleteConfirmWord}
    requireTextLabel="Nhập {deleteConfirmWord} để xác nhận"
    initialTypedText={pop43InitialText}
    confirmLabel="Xóa dữ liệu"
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
