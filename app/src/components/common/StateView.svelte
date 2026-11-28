<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import Button from '../primitives/Button.svelte';
  import Icon, { type IconName } from '../primitives/Icon.svelte';
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import ToastHost from '../primitives/ToastHost.svelte';
  import Tooltip from '../primitives/Tooltip.svelte';

  export type CommonStateVariant =
    | 'empty'
    | 'loading'
    | 'error'
    | 'no_due'
    | 'partial'
    | 'no_game'
    | 'locked'
    | 'saved'
    | 'save-error'
    | 'toast-tooltip';

  interface Props {
    variant: CommonStateVariant;
    title?: string;
    description?: string;
    primaryLabel?: string;
    secondaryLabel?: string;
    primaryActionId?: string;
    onPrimary?: () => void;
    onSecondary?: () => void;
  }

  let {
    variant,
    title,
    description,
    primaryLabel,
    secondaryLabel,
    primaryActionId,
    onPrimary,
    onSecondary,
  }: Props = $props();

  interface StatePreset {
    icon: IconName;
    tone: 'neutral' | 'success' | 'warning' | 'error' | 'accent';
    title: string;
    description: string;
    primary?: string;
    secondary?: string;
  }

  const PRESETS: Record<Exclude<CommonStateVariant, 'toast-tooltip'>, StatePreset> = $derived({
    empty: {
      icon: 'book-open',
      tone: 'accent',
      title: t("Bắt đầu kiến thức đầu tiên"),
      description: t("Nhập tài liệu PDF, DOCX, Markdown, TXT hoặc JSON để tự động chuẩn bị lộ trình học."),
      primary: t("+ Nhập tài liệu"),
    },
    loading: {
      icon: 'loader',
      tone: 'neutral',
      title: t("Đang tải không gian học tập…"),
      description: t("Ứng dụng đang đọc dữ liệu cục bộ trên máy Mac."),
    },
    error: {
      icon: 'alert-circle',
      tone: 'error',
      title: t("Không thể đọc dữ liệu"),
      description: t("Đã xảy ra lỗi khi đọc kho kiến thức cục bộ. Dữ liệu hiện có vẫn được giữ nguyên."),
      primary: t("Thử lại"),
    },
    no_due: {
      icon: 'check-circle',
      tone: 'success',
      title: t("Đã hết thẻ đến hạn hôm nay"),
      description: t("Bạn có thể học thẻ mới đủ điều kiện hoặc ôn thêm các thẻ đã lên lịch."),
      primary: t("Học thẻ mới"),
      secondary: t("Ôn thêm"),
    },
    partial: {
      icon: 'alert-triangle',
      tone: 'warning',
      title: t("Một phần nội dung đã sẵn sàng"),
      description: t("Bạn có thể học ngay phần hợp lệ; các phần chưa rõ được giữ tại Phần cần kiểm tra."),
      primary: t("Học phần hợp lệ"),
      secondary: t("Phần cần kiểm tra"),
    },
    no_game: {
      icon: 'gamepad',
      tone: 'neutral',
      title: t("Chưa có trò chơi phù hợp cho chương này"),
      description: t("Dữ liệu hiện có chưa đủ điều kiện tạo vòng chơi chính xác. Hãy dùng Flashcard hoặc Q&A."),
      primary: t("Quay về ôn luyện"),
    },
    locked: {
      icon: 'lock',
      tone: 'warning',
      title: t("Chưa mở khóa ôn luyện"),
      description: t("Hoàn thành toàn bộ bài học bắt buộc và Tổng kết chương để mở Flashcard, Q&A và Mini Game."),
      primary: t("Học tiếp nội dung"),
    },
    saved: {
      icon: 'check-circle',
      tone: 'success',
      title: t("Phiên học đã được lưu"),
      description: t("Tiến độ gần nhất đã được ghi cục bộ. Bạn có thể tiếp tục bất kỳ lúc nào."),
      primary: t("Tiếp tục học"),
    },
    'save-error': {
      icon: 'alert-circle',
      tone: 'error',
      title: t("Chưa thể lưu tiến độ"),
      description: t("Nội dung vừa nhập vẫn được giữ tạm. Hãy thử lưu lại trước khi rời màn hình."),
      primary: t("Thử lưu lại"),
      secondary: t("Ở lại"),
    },
  });

  const preset = $derived(variant === 'toast-tooltip' ? null : PRESETS[variant]);
</script>

{#if variant === 'toast-tooltip'}
  <div class="k-toast-demo" data-ui-id="UI-046">
    <div class="k-toast-demo__row">
      <Tooltip text={t("Ẩn/hiện thanh bên")} shortcut="⌘B" forceOpen>
        <Button variant="secondary">{t("Thanh bên")}</Button>
      </Tooltip>
    </div>
    <ToastHost
      previewItems={[
        {
          id: 'p1',
          variant: 'success',
          title: t("Đã lưu tiến độ học tập"),
          description: t("Tự động ẩn sau 3 giây."),
        },
        {
          id: 'p2',
          variant: 'error',
          title: t("Chưa thể lưu thay đổi"),
          description: t("Giữ đến khi xử lý hoặc đóng."),
          actionLabel: t("Thử lại"),
          onAction: () => {},
        },
      ]}
    />
  </div>
{:else if preset}
  <section class="k-state" data-ui-id="UI-046" data-state-variant={variant}>
    <div class="k-state__card">
      <div class="k-state__icon k-state__icon--{preset.tone}">
        <Icon name={preset.icon} size={24} />
      </div>
      <h2 class="k-state__title">{title ?? preset.title}</h2>
      <p class="k-state__desc">{description ?? preset.description}</p>
      {#if variant === 'loading'}
        <div class="k-state__bar">
          <ProgressBar value={null} height={6} ariaLabel={t("Đang tải dữ liệu")} />
        </div>
      {/if}
      {#if primaryLabel ?? preset.primary}
        <div class="k-state__actions">
          {#if secondaryLabel ?? preset.secondary}
            <Button variant="secondary" onclick={onSecondary}>
              {secondaryLabel ?? preset.secondary}
            </Button>
          {/if}
          <Button variant="primary" actionId={primaryActionId} onclick={onPrimary}>
            {primaryLabel ?? preset.primary}
          </Button>
        </div>
      {/if}
    </div>
  </section>
{/if}

<style>
  .k-state {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    min-height: 340px;
    padding: 32px 16px;
  }

  .k-state__card {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 12px;
    max-width: 460px;
    width: 100%;
    padding: 32px 28px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
  }

  .k-state__icon {
    width: 48px;
    height: 48px;
    border-radius: 50%;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .k-state__icon--accent {
    background: var(--active);
    color: var(--accent);
  }
  .k-state__icon--neutral {
    background: var(--track);
    color: var(--muted);
  }
  .k-state__icon--success {
    background: var(--success-soft);
    color: var(--success);
  }
  .k-state__icon--warning {
    background: var(--warning-soft);
    color: var(--warning);
  }
  .k-state__icon--error {
    background: var(--error-soft);
    color: var(--error);
  }

  .k-state__title {
    font-size: var(--text-section-title);
    font-weight: 600;
    color: var(--text);
  }

  .k-state__desc {
    font-size: var(--text-body);
    color: var(--muted);
    line-height: 1.5;
  }

  .k-state__bar {
    width: 240px;
    margin-top: 6px;
  }

  .k-state__actions {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 8px;
  }

  .k-toast-demo {
    display: flex;
    flex-direction: column;
    gap: 28px;
    padding: 48px 32px;
    background: var(--bg);
    min-height: 360px;
  }

  .k-toast-demo__row {
    padding-top: 24px;
  }
</style>
