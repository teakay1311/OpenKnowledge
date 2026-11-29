<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import ModalDialog from '../primitives/ModalDialog.svelte';
  import Button from '../primitives/Button.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import Select from '../primitives/Select.svelte';
  import Textarea from '../primitives/Textarea.svelte';
  import Radio from '../primitives/Radio.svelte';

  export type LearningPopupSpec =
    | 'POP-23'
    | 'POP-24'
    | 'POP-25'
    | 'POP-26'
    | 'POP-27'
    | 'POP-28'
    | 'POP-29'
    | 'POP-30';

  interface Props {
    spec: LearningPopupSpec | null;
    busy?: boolean;
    pendingAction?: string | null;
    reportLocked?: boolean;
    inlinePreview?: boolean;
    chapterLabel?: string;
    topicTitle?: string;
    scopeOptions?: { value: string; label: string }[];
    lessonChecklist?: { title: string; done: boolean }[];
    processedCount?: number;
    totalCount?: number;
    contextLabel?: string;
    sessionMode?: 'flashcard' | 'qa' | 'game';
    onClose?: () => void;
    onConfirm?: (action?: string) => void;
    onReport?: (payload: { reason: string; note: string; skipCurrent: boolean }) => void;
    onStartOptions?: (opts: { scope: string; count: string; type: string; shuffle: boolean }) => void;
  }

  let {
    spec,
    busy = false,
    pendingAction = null,
    reportLocked = false,
    inlinePreview = false,
    chapterLabel = t('Chương 1'),
    topicTitle = 'AI & Prompt',
    lessonChecklist,
    scopeOptions,
    processedCount = 6,
    totalCount = 10,
    contextLabel = t('Chương 1 · Flashcard'),
    sessionMode = 'qa',
    onClose,
    onConfirm,
    onReport,
    onStartOptions,
  }: Props = $props();

  let reportReason = $state('incorrect');
  let reportNote = $state('');
  let reportSkipCurrent = $state(true);
  let optScope = $state('learned');
  let optCount = $state('auto-10');
  let optType = $state('auto');
  let optShuffle = $state(true);

  $effect(() => {
    void spec;
    reportReason = 'incorrect';
    reportNote = '';
    reportSkipCurrent = true;
    optScope = scopeOptions?.[0]?.value ?? 'learned';
    optCount = 'auto-10';
    optType = 'auto';
    optShuffle = true;
  });

  const reportReasons = $derived([
    { id: 'incorrect', label: t('Kiến thức không chính xác') },
    { id: 'bad-answer', label: t('Đáp án không hợp lý') },
    { id: 'confusing', label: t('Nội dung khó hiểu') },
    { id: 'bad-source', label: t('Tham chiếu nguồn sai') },
    { id: 'display', label: t('Lỗi hiển thị') },
  ]);

  function popupTitle(s: LearningPopupSpec | null): string {
    if (s === 'POP-23') return t('Học xong chương để mở ôn luyện');
    if (s === 'POP-24') return t('Kết thúc phiên học?');
    if (s === 'POP-25') return t('Bắt đầu lại phiên?');
    if (s === 'POP-26') return t('Đánh dấu nội dung cần kiểm tra');
    if (s === 'POP-27') return t('Nội dung học đã thay đổi');
    if (s === 'POP-28') return t('Tùy chọn luyện tập');
    if (s === 'POP-29') return t('Không còn nội dung phù hợp');
    if (s === 'POP-30') return t('Chưa thể lưu tiến độ');
    return '';
  }

  function popupWidth(s: LearningPopupSpec | null): number {
    if (s === 'POP-23') return 440;
    if (s === 'POP-26') return 520;
    if (s === 'POP-27' || s === 'POP-28') return 480;
    return 420;
  }
</script>

{#if spec}
  <ModalDialog closeDisabled={busy || Boolean(pendingAction)} title={popupTitle(spec)} width={popupWidth(spec)} {inlinePreview} onClose={() => onClose?.()}>
    {#if spec === 'POP-23'}
      <div class="lp-stack" data-testid="popup-pop-23">
        <p class="t-body-sm t-text-muted lp-p">
          {#if lessonChecklist?.length === 0}
            {t('Không còn nội dung phù hợp')}
          {:else}
            {t("Bạn cần hoàn thành nội dung")} {chapterLabel.toLowerCase()} {t("trước khi kiểm tra kiến thức.")}
          {/if}
        </p>
        <div class="lp-checklist">
          {#if lessonChecklist}
            {#each lessonChecklist as row}
              <div class="lp-check" class:lp-check--done={row.done}>
                {row.done ? '✓' : '○'} {row.title}
              </div>
            {/each}
          {:else}
            <div class="lp-check lp-check--done">✓ Bài 1. Prompt là gì?</div>
            <div class="lp-check lp-check--done">✓ Bài 2. Các thành phần</div>
            <div class="lp-check">○ Bài 3. Nguyên tắc cơ bản</div>
            <div class="lp-check">○ Tổng kết chương</div>
          {/if}
        </div>
      </div>
    {:else if spec === 'POP-24'}
      <div class="lp-stack" data-testid="popup-pop-24">
        <p class="t-body-sm t-text-muted lp-p">
          {t("Bạn đã xử lý")} {processedCount}/{totalCount} {t("mục. Kết quả đã lưu được giữ nguyên.")}
        </p>
        <button type="button" class="lp-choice" disabled={busy || Boolean(pendingAction && pendingAction !== 'save-resume')} onclick={() => onConfirm?.('save-resume')}>
          <span class="lp-choice__title">{t("Lưu và học tiếp sau")}</span>
          <span class="t-caption t-text-muted">{t("Giữ nguyên phiên và hàng đợi.")}</span>
        </button>
        <button type="button" class="lp-choice" disabled={busy || Boolean(pendingAction && pendingAction !== 'finish-now')} onclick={() => onConfirm?.('finish-now')}>
          <span class="lp-choice__title">{t("Kết thúc phiên")}</span>
          <span class="t-caption t-text-muted">{t("Chốt kết quả phần đã hoàn thành.")}</span>
        </button>
      </div>
    {:else if spec === 'POP-25'}
      <p class="t-body-sm t-text-muted lp-p" data-testid="popup-pop-25">
        {t("Ứng dụng sẽ tạo phiên mới. Kiến thức, lịch sử và lịch ôn đã lưu không bị xóa.")}
      </p>
    {:else if spec === 'POP-26'}
      <div class="lp-stack" data-testid="popup-pop-26">
        <div class="t-caption t-text-muted">{contextLabel}</div>
        <fieldset class="lp-stack lp-report-fields" disabled={busy || reportLocked}>
        <div class="lp-radios">
          {#each reportReasons as r}
            <Radio
              name="report-reason"
              value={r.id}
              checked={reportReason === r.id}
              label={r.label}
              onchange={() => { reportReason = r.id; }}
            />
          {/each}
        </div>
        <Textarea
          label={t("Ghi chú (không bắt buộc)")}
          bind:value={reportNote}
          rows={2}
          placeholder={t("Mô tả ngắn gọn vấn đề cần kiểm tra…")}
        />
        <Checkbox bind:checked={reportSkipCurrent} label={t("Bỏ qua nội dung này trong phiên hiện tại")} />
        </fieldset>
      </div>
    {:else if spec === 'POP-27'}
      <div class="lp-stack" data-testid="popup-pop-27">
        <p class="t-body-sm t-text-muted lp-p">
          {t("Một số kiến thức trong phiên đã được cập nhật. Kết quả trước đây được giữ nguyên.")}
        </p>
        <p class="t-caption t-text-muted lp-p">
          {t("Phần thay đổi quan trọng cần được học lại; phần hợp lệ vẫn có thể tiếp tục.")}
        </p>
      </div>
    {:else if spec === 'POP-28'}
      <div class="lp-stack" data-testid="popup-pop-28">
        <div class="t-caption t-text-muted">{contextLabel || t(`Luyện tập · ${topicTitle}`)}</div>
        <Select
          label={t("Phạm vi kiến thức")}
          bind:value={optScope}
          options={scopeOptions ?? [
            { value: 'learned', label: t('Các chương đã học') },
            { value: 'ch-1', label: t(`Chỉ ${chapterLabel}`) },
            { value: 'wrong', label: t('Chỉ các câu đã làm sai') },
          ]}
        />
        <Select
          label={sessionMode === 'game' ? t('Số vòng chơi') : sessionMode === 'flashcard' ? t('Số thẻ') : t('Số câu hỏi')}
          bind:value={optCount}
          options={[
            { value: 'auto-10', label: t('Tự động · tối đa 10') },
            { value: '5', label: sessionMode === 'game' ? t('5 vòng') : sessionMode === 'flashcard' ? t('5 thẻ') : t('5 câu hỏi') },
            { value: '20', label: sessionMode === 'game' ? t('20 vòng') : sessionMode === 'flashcard' ? t('20 thẻ') : t('20 câu hỏi') },
          ]}
        />
        {#if sessionMode === 'qa'}
          <Select
            label={t("Loại câu hỏi")}
            bind:value={optType}
            options={[
              { value: 'auto', label: t('Tự động') },
              { value: 'mcq', label: t('Trắc nghiệm') },
              { value: 'tf', label: t('Đúng / Sai') },
              { value: 'free', label: t('Tự luận') },
              { value: 'cloze', label: t('Điền từ') },
            ]}
          />
        {/if}
      </div>
    {:else if spec === 'POP-29'}
      <p class="t-body-sm t-text-muted lp-p" data-testid="popup-pop-29">
        {t("Các mục trong phiên không còn đủ điều kiện sử dụng. Kết quả đã ghi được giữ lại.")}
      </p>
    {:else if spec === 'POP-30'}
      <div class="lp-stack" data-testid="popup-pop-30">
        <p class="t-body-sm t-text-muted lp-p">
          {t("Không thể ghi dữ liệu. Phiên hiện tại vẫn được giữ. Thử lưu trước khi thoát.")}
        </p>
        <p class="t-caption lp-warn">{t("Thoát có thể làm mất thay đổi chưa lưu.")}</p>
      </div>
    {/if}

    {#snippet footer()}
      {#if spec === 'POP-23'}
        <Button variant="secondary" onclick={onClose}>{t("Đóng")}</Button>
        <Button variant="primary" onclick={() => onConfirm?.('continue')}>{t("Tiếp tục học")}</Button>
      {:else if spec === 'POP-24'}
        <Button variant="primary" disabled={busy || Boolean(pendingAction)} onclick={onClose}>{t("Tiếp tục học")}</Button>
      {:else if spec === 'POP-25'}
        <Button variant="secondary" onclick={onClose}>{t("Hủy")}</Button>
        <Button variant="primary" onclick={() => onConfirm?.('restart')}>{t("Bắt đầu lại")}</Button>
      {:else if spec === 'POP-26'}
        <Button variant="secondary" disabled={busy || reportLocked} onclick={onClose}>{t("Hủy")}</Button>
        <Button
          variant="primary"
          disabled={busy}
          onclick={() => {
            if (busy) return;
            if (!reportLocked) onReport?.({ reason: reportReason, note: reportNote, skipCurrent: reportSkipCurrent });
            onConfirm?.(reportSkipCurrent ? 'skip-and-report' : 'save-flag');
          }}
        >
          {reportLocked && !busy ? t('Thử lại') : t('Lưu đánh dấu')}
        </Button>
      {:else if spec === 'POP-27'}
        <Button variant="ghost" onclick={onClose}>{t("Về")}</Button>
        <Button variant="secondary" onclick={() => onConfirm?.('continue-valid')}>{t("Tiếp tục hợp lệ")}</Button>
        <Button variant="primary" onclick={() => onConfirm?.('learn-updated')}>{t("Học phần cập nhật")}</Button>
      {:else if spec === 'POP-28'}
        <Button variant="ghost" onclick={onClose}>{t("Hủy")}</Button>
        <Button
          variant="secondary"
          onclick={() => {
            optScope = scopeOptions?.[0]?.value ?? 'learned';
            optCount = 'auto-10';
            optType = 'auto';
            optShuffle = true;
          }}
        >
          {t("Mặc định")}
        </Button>
        <Button
          variant="primary"
          disabled={busy || scopeOptions?.length === 0}
          onclick={() => {
            onStartOptions?.({ scope: optScope, count: optCount, type: optType, shuffle: optShuffle });
            if (!onStartOptions) onConfirm?.('start-new');
          }}
        >
          {t("Bắt đầu mới")}
        </Button>
      {:else if spec === 'POP-29'}
        <Button variant="secondary" onclick={onClose}>{t("Đóng")}</Button>
        <Button variant="primary" onclick={() => onConfirm?.('roadmap')}>{t("Về lộ trình")}</Button>
      {:else if spec === 'POP-30'}
        <Button variant="ghost" onclick={() => onConfirm?.('exit-warn')}>{t("Thoát có cảnh báo")}</Button>
        <Button variant="secondary" onclick={onClose}>{t("Ở lại")}</Button>
        <Button variant="primary" onclick={() => onConfirm?.('retry-save')}>{t("Thử lưu")}</Button>
      {/if}
    {/snippet}
  </ModalDialog>
{/if}

<style>
  .lp-report-fields { border:0; padding:0; margin:0; min-width:0; }

  .lp-stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .lp-p {
    margin: 0;
  }

  .lp-checklist {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    background: var(--hover);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
  }

  .lp-check {
    font-size: var(--text-body);
    color: var(--muted);
  }

  .lp-check--done {
    color: var(--success);
  }

  .lp-choice {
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

  .lp-choice:hover {
    border-color: var(--accent);
    background: var(--hover);
  }

  .lp-choice__title {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
  }

  .lp-radios {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .lp-radios :global(.k-radio-row) {
    min-height: 26px;
  }

  .lp-warn {
    margin: 0;
    color: var(--warning);
  }
</style>
