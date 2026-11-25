<script lang="ts">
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
    onClose?: () => void;
    onConfirm?: (action?: string) => void;
  }

  let { spec, onClose, onConfirm }: Props = $props();

  let reportReason = $state('incorrect');
  let reportNote = $state('');
  let reportSkipCurrent = $state(true);
  let optScope = $state('learned');
  let optCount = $state('auto-10');
  let optType = $state('auto');
  let optShuffle = $state(true);

  const reportReasons = [
    { id: 'incorrect', label: 'Kiến thức không chính xác' },
    { id: 'bad-answer', label: 'Đáp án không hợp lý' },
    { id: 'confusing', label: 'Nội dung khó hiểu' },
    { id: 'bad-source', label: 'Tham chiếu nguồn sai' },
    { id: 'display', label: 'Lỗi hiển thị' },
  ];

  function popupTitle(s: LearningPopupSpec | null): string {
    if (s === 'POP-23') return 'Học xong chương để mở Q&A';
    if (s === 'POP-24') return 'Kết thúc phiên học?';
    if (s === 'POP-25') return 'Bắt đầu lại phiên?';
    if (s === 'POP-26') return 'Đánh dấu nội dung cần kiểm tra';
    if (s === 'POP-27') return 'Nội dung học đã thay đổi';
    if (s === 'POP-28') return 'Tùy chọn luyện tập';
    if (s === 'POP-29') return 'Không còn nội dung phù hợp';
    if (s === 'POP-30') return 'Chưa thể lưu tiến độ';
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
  <ModalDialog title={popupTitle(spec)} width={popupWidth(spec)} onClose={() => onClose?.()}>
    {#if spec === 'POP-23'}
      <div class="lp-stack" data-testid="popup-pop-23">
        <p class="k-body-sm k-text-secondary lp-p">
          Bạn cần hoàn thành nội dung chương 1 trước khi kiểm tra kiến thức.
        </p>
        <div class="lp-checklist">
          <div class="lp-check lp-check--done">✓ Bài 1. Prompt là gì?</div>
          <div class="lp-check lp-check--done">✓ Bài 2. Các thành phần</div>
          <div class="lp-check">○ Bài 3. Nguyên tắc cơ bản</div>
          <div class="lp-check">○ Tổng kết chương</div>
        </div>
      </div>
    {:else if spec === 'POP-24'}
      <div class="lp-stack" data-testid="popup-pop-24">
        <p class="k-body-sm k-text-secondary lp-p">
          Bạn đã xử lý 6/10 câu hỏi. Kết quả đã lưu được giữ nguyên.
        </p>
        <button type="button" class="lp-choice" onclick={() => onConfirm?.('save-resume')}>
          <span class="lp-choice__title">Lưu và học tiếp sau</span>
          <span class="k-caption k-text-muted">Giữ nguyên phiên và hàng đợi.</span>
        </button>
        <button type="button" class="lp-choice" onclick={() => onConfirm?.('finish-now')}>
          <span class="lp-choice__title">Kết thúc phiên</span>
          <span class="k-caption k-text-muted">Chốt kết quả phần đã hoàn thành.</span>
        </button>
      </div>
    {:else if spec === 'POP-25'}
      <p class="k-body-sm k-text-secondary lp-p" data-testid="popup-pop-25">
        Ứng dụng sẽ tạo phiên mới. Kiến thức, lịch sử và lịch ôn đã lưu không bị xóa.
      </p>
    {:else if spec === 'POP-26'}
      <div class="lp-stack" data-testid="popup-pop-26">
        <div class="k-caption k-text-muted">Chương 1 · Flashcard</div>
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
          label="Ghi chú (không bắt buộc)"
          bind:value={reportNote}
          rows={3}
          placeholder="Mô tả ngắn gọn vấn đề cần kiểm tra…"
        />
        <Checkbox bind:checked={reportSkipCurrent} label="Bỏ qua nội dung này trong phiên hiện tại" />
      </div>
    {:else if spec === 'POP-27'}
      <div class="lp-stack" data-testid="popup-pop-27">
        <p class="k-body-sm k-text-secondary lp-p">
          Một số kiến thức trong phiên đã được cập nhật. Kết quả trước đây được giữ nguyên.
        </p>
        <p class="k-caption k-text-muted lp-p">
          Phần thay đổi quan trọng cần được học lại; phần hợp lệ vẫn có thể tiếp tục.
        </p>
      </div>
    {:else if spec === 'POP-28'}
      <div class="lp-stack" data-testid="popup-pop-28">
        <div class="k-caption k-text-muted">Q&amp;A · AI &amp; Prompt</div>
        <Select
          label="Phạm vi kiến thức"
          bind:value={optScope}
          options={[
            { value: 'learned', label: 'Các chương đã học' },
            { value: 'ch-1', label: 'Chỉ Chương 1' },
            { value: 'wrong', label: 'Chỉ các câu đã làm sai' },
          ]}
        />
        <Select
          label="Số câu hỏi"
          bind:value={optCount}
          options={[
            { value: 'auto-10', label: 'Tự động · tối đa 10' },
            { value: '5', label: '5 câu hỏi' },
            { value: '20', label: '20 câu hỏi' },
          ]}
        />
        <Select
          label="Loại câu hỏi"
          bind:value={optType}
          options={[
            { value: 'auto', label: 'Tự động' },
            { value: 'mcq', label: 'Trắc nghiệm' },
            { value: 'tf', label: 'Đúng / Sai' },
            { value: 'cloze', label: 'Điền từ' },
          ]}
        />
        <Checkbox bind:checked={optShuffle} label="Xáo trộn câu hỏi" />
      </div>
    {:else if spec === 'POP-29'}
      <p class="k-body-sm k-text-secondary lp-p" data-testid="popup-pop-29">
        Các mục trong phiên không còn đủ điều kiện sử dụng. Kết quả đã ghi được giữ lại.
      </p>
    {:else if spec === 'POP-30'}
      <div class="lp-stack" data-testid="popup-pop-30">
        <p class="k-body-sm k-text-secondary lp-p">
          Không thể ghi dữ liệu. Phiên hiện tại vẫn được giữ. Thử lưu trước khi thoát.
        </p>
        <p class="k-caption lp-warn">Thoát có thể làm mất thay đổi chưa lưu.</p>
      </div>
    {/if}

    {#snippet footer()}
      {#if spec === 'POP-23'}
        <Button variant="secondary" onclick={onClose}>Đóng</Button>
        <Button variant="primary" onclick={() => onConfirm?.('continue')}>Tiếp tục học</Button>
      {:else if spec === 'POP-24'}
        <Button variant="primary" onclick={onClose}>Tiếp tục học</Button>
      {:else if spec === 'POP-25'}
        <Button variant="secondary" onclick={onClose}>Hủy</Button>
        <Button variant="primary" onclick={() => onConfirm?.('restart')}>Bắt đầu lại</Button>
      {:else if spec === 'POP-26'}
        <Button variant="secondary" onclick={onClose}>Hủy</Button>
        <Button variant="primary" onclick={() => onConfirm?.('save-flag')}>Lưu đánh dấu</Button>
      {:else if spec === 'POP-27'}
        <Button variant="ghost" onclick={onClose}>Về</Button>
        <Button variant="secondary" onclick={() => onConfirm?.('continue-valid')}>Tiếp tục hợp lệ</Button>
        <Button variant="primary" onclick={() => onConfirm?.('learn-updated')}>Học phần cập nhật</Button>
      {:else if spec === 'POP-28'}
        <Button variant="ghost" onclick={onClose}>Hủy</Button>
        <Button
          variant="secondary"
          onclick={() => {
            optScope = 'learned';
            optCount = 'auto-10';
            optType = 'auto';
            optShuffle = true;
          }}
        >
          Mặc định
        </Button>
        <Button variant="primary" onclick={() => onConfirm?.('start-new')}>Bắt đầu mới</Button>
      {:else if spec === 'POP-29'}
        <Button variant="secondary" onclick={onClose}>Đóng</Button>
        <Button variant="primary" onclick={() => onConfirm?.('roadmap')}>Về lộ trình</Button>
      {:else if spec === 'POP-30'}
        <Button variant="ghost" onclick={() => onConfirm?.('exit-warn')}>Thoát có cảnh báo</Button>
        <Button variant="secondary" onclick={onClose}>Ở lại</Button>
        <Button variant="primary" onclick={() => onConfirm?.('retry-save')}>Thử lưu</Button>
      {/if}
    {/snippet}
  </ModalDialog>
{/if}

<style>
  .lp-stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .lp-p {
    margin: 0;
  }

  .lp-checklist {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }

  .lp-check {
    font-size: var(--font-body);
    color: var(--text-secondary);
  }

  .lp-check--done {
    color: var(--success);
  }

  .lp-choice {
    width: 100%;
    padding: 12px 14px;
    border-radius: var(--radius-md);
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
    background: var(--surface-hover);
  }

  .lp-choice__title {
    font-size: var(--font-body);
    font-weight: 600;
    color: var(--text-primary);
  }

  .lp-radios {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .lp-warn {
    margin: 0;
    color: var(--warning);
  }
</style>
