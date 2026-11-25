<script lang="ts">
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import ConfirmDialog from '../primitives/ConfirmDialog.svelte';
  import Button from '../primitives/Button.svelte';
  import Radio from '../primitives/Radio.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import Input from '../primitives/Input.svelte';

  export type ImportDialogKind =
    | 'POP-03'
    | 'POP-04'
    | 'POP-04-wrong'
    | 'POP-05'
    | 'POP-05-quit';

  interface Props {
    kind: ImportDialogKind;
    filename?: string;
    existingTopicTitle?: string;
    inlinePreview?: boolean;
    onAction: (action: string, payload?: Record<string, unknown>) => void;
    onClose: () => void;
  }

  let {
    kind,
    filename = 'Prompt.pdf',
    existingTopicTitle = 'AI & Prompt',
    inlinePreview = false,
    onAction,
    onClose,
  }: Props = $props();

  let dupChoice = $state<'skip' | 'independent'>('skip');
  let applyRemaining = $state(false);
  let password = $state('');
</script>

{#if kind === 'POP-03'}
  <ModalDialog title="Tài liệu đã tồn tại" width={520} popId="POP-03" {inlinePreview} onClose={onClose}>
    <p class="idlg-desc">
      <strong>{filename}</strong> có cùng nội dung với tài liệu đã nhập trong chủ đề <strong>{existingTopicTitle}</strong>.
    </p>
    <div class="idlg-radios">
      <Radio
        name="dup-choice"
        value="skip"
        label="Bỏ qua tài liệu này (mặc định)"
        checked={dupChoice === 'skip'}
        onchange={() => (dupChoice = 'skip')}
      />
      <Radio
        name="dup-choice"
        value="independent"
        label="Nhập bản riêng (không ghi đè chủ đề cũ)"
        checked={dupChoice === 'independent'}
        onchange={() => (dupChoice = 'independent')}
      />
    </div>
    <div class="idlg-check">
      <Checkbox bind:checked={applyRemaining} label="Áp dụng cho các file trùng còn lại trong đợt nhập này" />
    </div>

    {#snippet footer()}
      <Button variant="ghost" actionId="POP-03.cancel-remaining" onclick={() => onAction('cancel_remaining')}>
        Hủy phần còn lại
      </Button>
      <Button variant="secondary" actionId="POP-03.cancel" onclick={onClose}>Hủy</Button>
      <Button
        variant="primary"
        actionId="POP-03.confirm"
        onclick={() => onAction(dupChoice, { applyRemaining })}
      >
        {dupChoice === 'skip' ? 'Bỏ qua' : 'Nhập bản riêng'}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if kind === 'POP-04' || kind === 'POP-04-wrong'}
  <ModalDialog title="PDF được bảo vệ" width={420} popId="POP-04" {inlinePreview} onClose={onClose}>
    <p class="idlg-desc">
      Nhập mật khẩu để đọc <strong>{filename}</strong>. Mật khẩu chỉ dùng tạm trong bộ nhớ và không được lưu lại.
    </p>
    <Input
      type="password"
      label="Mật khẩu tài liệu"
      placeholder="Nhập mật khẩu…"
      bind:value={password}
      error={kind === 'POP-04-wrong' ? 'Mật khẩu không đúng. Vui lòng thử lại hoặc bỏ qua tài liệu này.' : undefined}
      actionId="POP-04.password"
    />
    {#snippet footer()}
      <Button variant="secondary" actionId="POP-04.skip" onclick={() => onAction('skip')}>Bỏ qua</Button>
      <Button
        variant="primary"
        disabled={password.length === 0 && kind !== 'POP-04-wrong'}
        actionId="POP-04.confirm"
        onclick={() => onAction('unlock', { password })}
      >
        {kind === 'POP-04-wrong' ? 'Thử lại' : 'Mở tài liệu'}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if kind === 'POP-05'}
  <ConfirmDialog
    title="Dừng tác vụ?"
    description="Dừng quá trình chuẩn bị kiến thức đang chạy. Các phần đã lưu hợp lệ trước đó vẫn được giữ nguyên."
    confirmLabel="Hủy tác vụ"
    cancelLabel="Tiếp tục"
    destructive
    width={420}
    popId="POP-05"
    {inlinePreview}
    onCancel={onClose}
    onConfirm={() => onAction('cancel_task')}
  />
{:else}
  <ConfirmDialog
    title="Thoát ứng dụng?"
    description="Đang có tác vụ chuẩn bị kiến thức chưa hoàn thành. Ứng dụng sẽ dừng tại điểm an toàn và lưu trạng thái để tiếp tục lần sau."
    confirmLabel="Dừng an toàn và thoát"
    cancelLabel="Ở lại"
    destructive
    width={420}
    popId="POP-05"
    {inlinePreview}
    onCancel={onClose}
    onConfirm={() => onAction('safe_quit')}
  />
{/if}

<style>
  .idlg-desc {
    font-size: var(--text-body-sm);
    color: var(--muted);
    line-height: 1.4;
  }

  .idlg-desc strong {
    color: var(--text);
  }

  .idlg-radios {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .idlg-radios :global(.k-radio-row),
  .idlg-check :global(.k-check-row) {
    min-height: 26px;
  }
</style>
