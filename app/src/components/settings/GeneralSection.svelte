<script lang="ts">
  import { settingsStore, UI_SCALE_STEPS, READING_SCALE_STEPS } from '../../lib/stores/settings.svelte';
  import { SHORTCUT_CATALOG, type ShortcutEntry } from '../../lib/stores/shortcuts.svelte';
  import type { UiScale, ReadingScale, SidebarPref } from '../../lib/stores/layout';
  import AccordionSection from '../primitives/AccordionSection.svelte';
  import Button from '../primitives/Button.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import Icon from '../primitives/Icon.svelte';
  import SegmentedControl from '../primitives/SegmentedControl.svelte';
  import Select from '../primitives/Select.svelte';
  import Slider from '../primitives/Slider.svelte';
  import Toggle from '../primitives/Toggle.svelte';

  export type GeneralAccordionKey = 'none' | 'sound' | 'notifications' | 'shortcuts' | 'advanced';

  interface Props {
    compact?: boolean;
    initialAccordion?: GeneralAccordionKey;
    showScalePreview?: boolean;
    notificationPermissionDenied?: boolean;
    onEditShortcut?: (entry: ShortcutEntry) => void;
    onResetShortcuts?: () => void;
    onRequestNotificationPerm?: () => void;
    onPlaySoundSample?: () => void;
    onSettingsChanged?: () => void;
  }

  let {
    compact = false,
    initialAccordion = 'none',
    showScalePreview = false,
    notificationPermissionDenied = false,
    onEditShortcut,
    onResetShortcuts,
    onRequestNotificationPerm,
    onPlaySoundSample,
    onSettingsChanged,
  }: Props = $props();

  let openAccordion = $state<GeneralAccordionKey>('none');
  let shortcutQuery = $state('');

  $effect(() => {
    openAccordion = initialAccordion;
  });

  function toggleAccordion(key: GeneralAccordionKey) {
    openAccordion = openAccordion === key ? 'none' : key;
  }

  const themeOptions = [
    { value: 'light', label: 'Sáng' },
    { value: 'dark', label: 'Tối' },
    { value: 'system', label: 'Hệ thống' },
  ];

  const localeOptions = [
    { value: 'vi', label: 'Tiếng Việt' },
    { value: 'en', label: 'English' },
  ];

  const uiScaleOptions = UI_SCALE_STEPS.map((v) => ({ value: String(v), label: `${v}%` }));
  const readingScaleOptions = READING_SCALE_STEPS.map((v) => ({ value: String(v), label: `${v}%` }));

  const filteredShortcuts = $derived(
    SHORTCUT_CATALOG.filter((s) => {
      const q = shortcutQuery.trim().toLowerCase();
      if (!q) return true;
      return s.label.toLowerCase().includes(q) || s.defaultKeys.toLowerCase().includes(q);
    }),
  );

  const previewVisible = $derived(showScalePreview || settingsStore.undoScaleContext !== null);

  function updateSetting<K extends keyof typeof settingsStore.values>(
    key: K,
    value: (typeof settingsStore.values)[K],
  ) {
    settingsStore.update(key, value);
    onSettingsChanged?.();
  }
</script>

<div class="set-section" data-testid="settings-general">
  <header class="set-head">
    <h1 class="k-page-title">Chung</h1>
    <p class="k-body-sm k-text-muted">Cá nhân hóa trải nghiệm sử dụng.</p>
  </header>

  <section class="set-group">
    <h2 class="set-group__title">Giao diện và hiển thị</h2>
    <div class="k-card set-card">
      <div class="set-row">
        <span class="set-row__label">Giao diện</span>
        {#if compact}
          <div class="set-control-sm">
            <Select
              ariaLabel="Giao diện"
              value={settingsStore.values['appearance.theme']}
              options={themeOptions}
              onchange={(val) => updateSetting('appearance.theme', val as 'light' | 'dark' | 'system')}
            />
          </div>
        {:else}
          <SegmentedControl
            ariaLabel="Giao diện"
            value={settingsStore.values['appearance.theme']}
            options={themeOptions}
            onchange={(val) => updateSetting('appearance.theme', val as 'light' | 'dark' | 'system')}
          />
        {/if}
      </div>

      <div class="set-row set-row--bordered">
        <span class="set-row__label">Ngôn ngữ</span>
        <div class="set-control-sm">
          <Select
            ariaLabel="Ngôn ngữ"
            value={settingsStore.values['appearance.locale']}
            options={localeOptions}
            onchange={(val) => updateSetting('appearance.locale', val as 'vi' | 'en')}
          />
        </div>
      </div>

      <div class="set-row set-row--bordered">
        <span class="set-row__label">Kích thước giao diện</span>
        <div class="set-control-xs">
          <Select
            ariaLabel="Kích thước giao diện"
            value={String(settingsStore.values['appearance.ui_scale'])}
            options={uiScaleOptions}
            onchange={(val) => updateSetting('appearance.ui_scale', Number(val) as UiScale)}
          />
        </div>
      </div>

      <div class="set-row set-row--bordered">
        <span class="set-row__label">Kích thước nội dung học</span>
        <div class="set-control-xs">
          <Select
            ariaLabel="Kích thước nội dung học"
            value={String(settingsStore.values['appearance.reading_scale'])}
            options={readingScaleOptions}
            onchange={(val) => updateSetting('appearance.reading_scale', Number(val) as ReadingScale)}
          />
        </div>
      </div>

      {#if previewVisible}
        <div class="scale-preview" data-testid="scale-preview-card">
          <div class="scale-preview__top">
            <span class="k-overline">MINH HỌA KÍCH THƯỚC NỘI DUNG</span>
            <Button
              variant="ghost"
              size="sm"
              onclick={() => {
                settingsStore.restoreScaleUndo();
                onSettingsChanged?.();
              }}
            >
              Hoàn nguyên
            </Button>
          </div>
          <div class="scale-preview__title">Prompt là gì?</div>
          <div class="scale-preview__body">Chỉ dẫn cung cấp cho mô hình AI.</div>
        </div>
      {/if}
    </div>
  </section>

  <section class="set-group">
    <h2 class="set-group__title">Trải nghiệm sử dụng</h2>
    <div class="k-card set-card set-card--accordions">
      <AccordionSection
        title="Âm thanh"
        summary={settingsStore.values['audio.enabled'] ? 'Bật' : 'Tắt'}
        expanded={openAccordion === 'sound'}
        ontoggle={() => toggleAccordion('sound')}
      >
        <div class="acc-body">
          <div class="acc-row">
            <span>Bật âm thanh ứng dụng</span>
            <Toggle
              ariaLabel="Bật âm thanh ứng dụng"
              checked={settingsStore.values['audio.enabled']}
              onchange={(v) => updateSetting('audio.enabled', v)}
            />
          </div>
          <div class="acc-row">
            <span>Âm lượng</span>
            <div class="acc-slider">
              <Slider
                ariaLabel="Âm lượng"
                value={settingsStore.values['audio.volume']}
                min={0}
                max={100}
                step={5}
                onchange={(v) => updateSetting('audio.volume', v)}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>Nghe thử</span>
            <Button variant="secondary" size="sm" onclick={onPlaySoundSample}>Phát âm mẫu</Button>
          </div>
          <div class="acc-checks">
            <Checkbox
              label="Trả lời đúng"
              checked={settingsStore.values['audio.events.correct']}
              onchange={(v) => updateSetting('audio.events.correct', v)}
            />
            <Checkbox
              label="Trả lời sai"
              checked={settingsStore.values['audio.events.wrong']}
              onchange={(v) => updateSetting('audio.events.wrong', v)}
            />
            <Checkbox
              label="Lật Flashcard"
              checked={settingsStore.values['audio.events.flip']}
              onchange={(v) => updateSetting('audio.events.flip', v)}
            />
            <Checkbox
              label="Tương tác Mini Game"
              checked={settingsStore.values['audio.events.game']}
              onchange={(v) => updateSetting('audio.events.game', v)}
            />
            <Checkbox
              label="Hoàn thành phiên"
              checked={settingsStore.values['audio.events.complete']}
              onchange={(v) => updateSetting('audio.events.complete', v)}
            />
            <Checkbox
              label="Hoàn tất tác vụ"
              checked={settingsStore.values['audio.events.task']}
              onchange={(v) => updateSetting('audio.events.task', v)}
            />
          </div>
        </div>
      </AccordionSection>

      <div class="acc-divider"></div>

      <AccordionSection
        title="Thông báo"
        summary={settingsStore.values['notification.enabled'] ? 'Bật' : 'Tắt'}
        expanded={openAccordion === 'notifications'}
        ontoggle={() => toggleAccordion('notifications')}
      >
        <div class="acc-body">
          {#if notificationPermissionDenied}
            <div class="perm-banner" data-testid="notification-permission-denied">
              <div class="perm-banner__text">
                <div class="perm-banner__title">Thông báo chưa được cấp quyền</div>
                <div class="k-caption k-text-muted">Bật quyền trong Cài đặt hệ thống macOS.</div>
              </div>
              <Button variant="secondary" size="sm" onclick={onRequestNotificationPerm}>
                Mở Cài đặt hệ thống
              </Button>
            </div>
          {/if}
          <div class="acc-row">
            <span>Thông báo macOS</span>
            <Toggle
              ariaLabel="Thông báo macOS"
              checked={settingsStore.values['notification.enabled']}
              onchange={(v) => updateSetting('notification.enabled', v)}
            />
          </div>
          <div class="acc-row">
            <span>Nhắc ôn tập hằng ngày</span>
            <Toggle
              ariaLabel="Nhắc ôn tập hằng ngày"
              checked={settingsStore.values['notification.daily_review']}
              onchange={(v) => updateSetting('notification.daily_review', v)}
            />
          </div>
          <div class="acc-row">
            <span>Thời gian nhắc</span>
            <input
              type="time"
              class="time-input"
              aria-label="Thời gian nhắc"
              value={settingsStore.values['notification.reminder_local_time']}
              onchange={(e) => updateSetting('notification.reminder_local_time', e.currentTarget.value)}
            />
          </div>
          <div class="acc-row">
            <span>Thông báo hoàn tất tác vụ</span>
            <Toggle
              ariaLabel="Thông báo hoàn tất tác vụ"
              checked={settingsStore.values['notification.task_completion']}
              onchange={(v) => updateSetting('notification.task_completion', v)}
            />
          </div>
          <div class="acc-row">
            <span>Không làm phiền khi học</span>
            <Toggle
              ariaLabel="Không làm phiền khi học"
              checked={settingsStore.values['notification.quiet_while_learning']}
              onchange={(v) => updateSetting('notification.quiet_while_learning', v)}
            />
          </div>
        </div>
      </AccordionSection>

      <div class="acc-divider"></div>

      <AccordionSection
        title="Phím tắt"
        summary="Quản lý"
        expanded={openAccordion === 'shortcuts'}
        ontoggle={() => toggleAccordion('shortcuts')}
      >
        <div class="acc-body">
          <div class="shortcut-toolbar">
            <div class="shortcut-search">
              <Icon name="search" size={14} />
              <input
                type="text"
                bind:value={shortcutQuery}
                placeholder="Tìm phím tắt..."
                aria-label="Tìm phím tắt"
              />
            </div>
            <Button variant="ghost" size="sm" onclick={onResetShortcuts}>Đặt lại mặc định</Button>
          </div>

          <div class="shortcut-list">
            {#each filteredShortcuts as entry (entry.id)}
              {@const boundKeys = settingsStore.values['shortcuts.overrides'][entry.id] ?? entry.defaultKeys}
              <div class="shortcut-row">
                <span class="shortcut-row__label">{entry.label}</span>
                <div class="shortcut-row__right">
                  <kbd class="shortcut-kbd">{boundKeys}</kbd>
                  {#if entry.editable}
                    <Button variant="ghost" size="sm" onclick={() => onEditShortcut?.(entry)}>Sửa</Button>
                  {:else}
                    <span class="shortcut-fixed">Cố định</span>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        </div>
      </AccordionSection>

      <div class="acc-divider"></div>

      <AccordionSection
        title="Tùy chọn nâng cao"
        expanded={openAccordion === 'advanced'}
        ontoggle={() => toggleAccordion('advanced')}
      >
        <div class="acc-body">
          <div class="acc-row">
            <span>Chế độ hiệu năng</span>
            <div class="set-control-sm">
              <Select
                ariaLabel="Chế độ hiệu năng"
                value={settingsStore.values['advanced.performance']}
                options={[
                  { value: 'auto', label: 'Tự động' },
                  { value: 'normal', label: 'Chuẩn' },
                  { value: 'low', label: 'Tiết kiệm' },
                ]}
                onchange={(v) => updateSetting('advanced.performance', v as 'auto' | 'low' | 'normal')}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>Giảm chuyển động</span>
            <div class="set-control-sm">
              <Select
                ariaLabel="Giảm chuyển động"
                value={settingsStore.values['advanced.motion']}
                options={[
                  { value: 'system', label: 'Theo hệ thống' },
                  { value: 'reduce', label: 'Luôn giảm' },
                ]}
                onchange={(v) => updateSetting('advanced.motion', v as 'system' | 'reduce')}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>Sidebar</span>
            <div class="set-control-sm">
              <Select
                ariaLabel="Sidebar"
                value={settingsStore.values['advanced.sidebar']}
                options={[
                  { value: 'auto', label: 'Tự động' },
                  { value: 'expanded', label: 'Luôn mở' },
                  { value: 'collapsed', label: 'Thu gọn' },
                ]}
                onchange={(v) => updateSetting('advanced.sidebar', v as SidebarPref)}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>Ghi nhớ vị trí cửa sổ</span>
            <Toggle
              ariaLabel="Ghi nhớ vị trí cửa sổ"
              checked={settingsStore.values['advanced.remember_window']}
              onchange={(v) => updateSetting('advanced.remember_window', v)}
            />
          </div>
          <div class="acc-row">
            <span>Ưu tiên học tiếp</span>
            <Toggle
              ariaLabel="Ưu tiên học tiếp"
              checked={settingsStore.values['advanced.prefer_resume']}
              onchange={(v) => updateSetting('advanced.prefer_resume', v)}
            />
          </div>
          <div class="acc-row">
            <span>Chế độ tập trung</span>
            <Toggle
              ariaLabel="Chế độ tập trung"
              checked={settingsStore.values['advanced.focus_on_entry']}
              onchange={(v) => updateSetting('advanced.focus_on_entry', v)}
            />
          </div>
          <div class="acc-row">
            <span>Hiện lịch ôn Flashcard</span>
            <Toggle
              ariaLabel="Hiện lịch ôn Flashcard"
              checked={settingsStore.values['advanced.show_fsrs_intervals']}
              onchange={(v) => updateSetting('advanced.show_fsrs_intervals', v)}
            />
          </div>
        </div>
      </AccordionSection>
    </div>
  </section>
</div>

<style>
  .set-section {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .set-head h1 {
    margin: 0 0 4px;
  }

  .set-head p {
    margin: 0;
  }

  .set-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .set-group__title {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .set-card {
    padding: 0;
    overflow: hidden;
  }

  .set-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 13px 16px;
  }

  .set-row--bordered {
    border-top: 1px solid var(--border);
  }

  .set-row__label {
    font-size: var(--font-body);
    color: var(--text-primary);
  }

  .set-control-sm {
    width: 160px;
  }

  .set-control-xs {
    width: 112px;
  }

  .scale-preview {
    margin: 0 16px 16px;
    padding: 14px 16px;
    border-radius: var(--radius-md);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .scale-preview__top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .scale-preview__title {
    font-size: calc(18px * var(--reading-scale));
    font-weight: 600;
    color: var(--text-primary);
  }

  .scale-preview__body {
    font-size: calc(15px * var(--reading-scale));
    color: var(--text-secondary);
  }

  .acc-divider {
    height: 1px;
    background: var(--border);
  }

  .acc-body {
    padding: 4px 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .acc-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: var(--font-body);
    color: var(--text-primary);
  }

  .acc-slider {
    width: 210px;
  }

  .acc-checks {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px 14px;
    padding-top: 6px;
    border-top: 1px solid var(--border);
  }

  .perm-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--warning-soft);
    border: 1px solid var(--warning);
  }

  .perm-banner__title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .time-input {
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-main);
    color: var(--text-primary);
    font-size: 13px;
  }

  .shortcut-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .shortcut-search {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-main);
    color: var(--text-muted);
  }

  .shortcut-search input {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 13px;
    outline: none;
  }

  .shortcut-list {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .shortcut-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 12px;
    background: var(--surface);
    border-top: 1px solid var(--border);
    font-size: 13px;
  }

  .shortcut-row:first-child {
    border-top: none;
  }

  .shortcut-row__right {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .shortcut-kbd {
    padding: 2px 8px;
    border-radius: 5px;
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-primary);
  }

  .shortcut-fixed {
    font-size: 12px;
    color: var(--text-muted);
    padding: 0 8px;
  }
</style>
