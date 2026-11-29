<script lang="ts">
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import ConfirmDialog from '../primitives/ConfirmDialog.svelte';
  import Button from '../primitives/Button.svelte';
  import Radio from '../primitives/Radio.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import Input from '../primitives/Input.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';

  export type ImportDialogKind =
    | 'POP-03'
    | 'POP-04'
    | 'POP-04-wrong'
    | 'POP-05'
    | 'POP-05-quit';

  interface Props {
    kind: ImportDialogKind;
    jobId?: string;
    filename?: string;
    existingTopicTitle?: string;
    inlinePreview?: boolean;
    onAction: (action: string, payload?: Record<string, unknown>) => void | Promise<void>;
    onClose: () => void;
  }

  let {
    kind,
    jobId = '',
    filename = 'Prompt.pdf',
    existingTopicTitle = 'AI & Prompt',
    inlinePreview = false,
    onAction,
    onClose,
  }: Props = $props();
  const topicName = $derived(existingTopicTitle.replace(/^(?:Duplicate of:|Trùng với:)\s*/i, ''));

  let dupChoice = $state<'skip' | 'independent'>('skip');
  let applyRemaining = $state(false);
  let password = $state('');
  let submitting = $state(false);
  let actionSequence = 0;

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');

  async function runAction(action: string, payload?: Record<string, unknown>) {
    if (submitting) return;
    const sequence = ++actionSequence;
    submitting = true;
    try {
      await onAction(action, payload);
    } finally {
      if (sequence === actionSequence) submitting = false;
    }
  }

  $effect(() => {
    void jobId;
    void filename;
    actionSequence += 1;
    dupChoice = 'skip';
    applyRemaining = false;
    password = '';
    submitting = false;
  });
</script>

{#if kind === 'POP-03'}
  <ModalDialog closeDisabled={submitting} title={isEn ? 'Document already exists' : 'Tài liệu đã tồn tại'} width={520} popId="POP-03" {inlinePreview} onClose={onClose}>
    <p class="idlg-desc">
      {#if isEn}
        <strong>{filename}</strong> has the same content as an existing document in <strong>{topicName}</strong>.
      {:else}
        <strong>{filename}</strong> có cùng nội dung với tài liệu đã nhập trong chủ đề <strong>{topicName}</strong>.
      {/if}
    </p>
    <div class="idlg-radios">
      <Radio
        name="dup-choice"
        value="skip"
        label={isEn ? 'Skip this document (default)' : 'Bỏ qua tài liệu này (mặc định)'}
        checked={dupChoice === 'skip'}
        onchange={() => (dupChoice = 'skip')}
      />
      <Radio
        name="dup-choice"
        value="independent"
        label={isEn ? 'Import separately (keep existing topic unchanged)' : 'Nhập bản riêng (không ghi đè chủ đề cũ)'}
        checked={dupChoice === 'independent'}
        onchange={() => (dupChoice = 'independent')}
      />
    </div>
    <div class="idlg-check">
      <Checkbox bind:checked={applyRemaining} label={isEn ? 'Apply to remaining duplicate files in this batch' : 'Áp dụng cho các file trùng còn lại trong đợt nhập này'} />
    </div>

    {#snippet footer()}
      <Button variant="ghost" disabled={submitting} actionId="POP-03.cancel-remaining" onclick={() => void runAction('cancel_remaining')}>
        {isEn ? 'Cancel remaining' : 'Hủy phần còn lại'}
      </Button>
      <Button variant="secondary" disabled={submitting} actionId="POP-03.cancel" onclick={onClose}>{isEn ? 'Cancel' : 'Hủy'}</Button>
      <Button
        variant="primary"
        disabled={submitting}
        actionId="POP-03.confirm"
        onclick={() => void runAction(dupChoice, { applyRemaining })}
      >
        {dupChoice === 'skip' ? (isEn ? 'Skip' : 'Bỏ qua') : (isEn ? 'Import separately' : 'Nhập bản riêng')}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if kind === 'POP-04' || kind === 'POP-04-wrong'}
  <ModalDialog closeDisabled={submitting} title={isEn ? 'Protected PDF' : 'PDF được bảo vệ'} width={420} popId="POP-04" {inlinePreview} onClose={onClose}>
    <p class="idlg-desc">
      {#if isEn}
        Enter the password to read <strong>{filename}</strong>. The password is kept in memory only and never saved.
      {:else}
        Nhập mật khẩu để đọc <strong>{filename}</strong>. Mật khẩu chỉ dùng tạm trong bộ nhớ và không được lưu lại.
      {/if}
    </p>
    <Input
      type="password"
      label={isEn ? 'Document password' : 'Mật khẩu tài liệu'}
      placeholder={isEn ? 'Enter password…' : 'Nhập mật khẩu…'}
      bind:value={password}
      error={kind === 'POP-04-wrong' ? (isEn ? 'Incorrect password. Please try again or skip this document.' : 'Mật khẩu không đúng. Vui lòng thử lại hoặc bỏ qua tài liệu này.') : undefined}
      actionId="POP-04.password"
    />
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} actionId="POP-04.skip" onclick={() => void runAction('skip')}>{isEn ? 'Skip' : 'Bỏ qua'}</Button>
      <Button
        variant="primary"
        disabled={password.length === 0 || submitting}
        actionId="POP-04.confirm"
        onclick={() => void runAction('unlock', { password })}
      >
        {kind === 'POP-04-wrong' ? (isEn ? 'Retry' : 'Thử lại') : (isEn ? 'Open document' : 'Mở tài liệu')}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if kind === 'POP-05'}
  <ConfirmDialog
    title={isEn ? 'Stop task?' : 'Dừng tác vụ?'}
    description={isEn ? 'Stop the active knowledge preparation task. Previously saved valid items are preserved.' : 'Dừng quá trình chuẩn bị kiến thức đang chạy. Các phần đã lưu hợp lệ trước đó vẫn được giữ nguyên.'}
    confirmLabel={isEn ? 'Cancel task' : 'Hủy tác vụ'}
    cancelLabel={isEn ? 'Continue' : 'Tiếp tục'}
    destructive
    width={420}
    popId="POP-05"
    {inlinePreview}
    onCancel={onClose}
    busy={submitting}
    onConfirm={() => runAction('cancel_task')}
  />
{:else}
  <ConfirmDialog
    title={isEn ? 'Quit application?' : 'Thoát ứng dụng?'}
    description={isEn ? 'Knowledge preparation tasks are still running. The app will pause at a safe checkpoint and resume later.' : 'Đang có tác vụ chuẩn bị kiến thức chưa hoàn thành. Ứng dụng sẽ dừng tại điểm an toàn và lưu trạng thái để tiếp tục lần sau.'}
    confirmLabel={isEn ? 'Safe stop & quit' : 'Dừng an toàn và thoát'}
    cancelLabel={isEn ? 'Stay' : 'Ở lại'}
    destructive
    width={420}
    popId="POP-05"
    {inlinePreview}
    onCancel={onClose}
    busy={submitting}
    onConfirm={() => runAction('safe_quit')}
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
