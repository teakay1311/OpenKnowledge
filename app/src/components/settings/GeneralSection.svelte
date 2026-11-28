<script lang="ts">
  import { settingsStore, UI_SCALE_STEPS, READING_SCALE_STEPS } from '../../lib/stores/settings.svelte';
  import { getShortcutLabel, SHORTCUT_CATALOG, type ShortcutEntry } from '../../lib/stores/shortcuts.svelte';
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
    accordionNonce?: number;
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
    accordionNonce = 0,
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
    void accordionNonce;
    openAccordion = initialAccordion;
  });

  function toggleAccordion(key: GeneralAccordionKey) {
    openAccordion = openAccordion === key ? 'none' : key;
  }

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');

  const themeOptions = $derived([
    { value: 'light', label: isEn ? 'Light' : 'Sáng' },
    { value: 'dark', label: isEn ? 'Dark' : 'Tối' },
    { value: 'system', label: isEn ? 'System' : 'Hệ thống' },
  ]);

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
      const effectiveKeys = settingsStore.values['shortcuts.overrides'][s.id] ?? s.defaultKeys;
      const localized = getShortcutLabel(s, settingsStore.values['appearance.locale']);
      return localized.toLowerCase().includes(q) || s.label.toLowerCase().includes(q) || effectiveKeys.toLowerCase().includes(q);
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
    <h1 class="t-page-title">{isEn ? 'General' : 'Chung'}</h1>
    <p class="t-body-sm t-text-muted">{isEn ? 'Personalize your experience.' : 'Cá nhân hóa trải nghiệm sử dụng.'}</p>
  </header>

  <section class="set-group">
    <h2 class="set-group__title">{isEn ? 'Appearance & display' : 'Giao diện và hiển thị'}</h2>
    <div class="k-card set-card">
      <div class="set-row">
        <span class="set-row__label">{isEn ? 'Theme' : 'Giao diện'}</span>
        {#if compact}
          <div class="set-control-sm">
            <Select
              ariaLabel={isEn ? 'Theme' : 'Giao diện'}
              value={settingsStore.values['appearance.theme']}
              options={themeOptions}
              onchange={(val) => updateSetting('appearance.theme', val as 'light' | 'dark' | 'system')}
            />
          </div>
        {:else}
          <SegmentedControl
            ariaLabel={isEn ? 'Theme' : 'Giao diện'}
            value={settingsStore.values['appearance.theme']}
            options={themeOptions}
            onchange={(val) => updateSetting('appearance.theme', val as 'light' | 'dark' | 'system')}
          />
        {/if}
      </div>

      <div class="set-row set-row--bordered">
        <span class="set-row__label">{isEn ? 'Language' : 'Ngôn ngữ'}</span>
        <div class="set-control-sm">
          <Select
            ariaLabel={isEn ? 'Language' : 'Ngôn ngữ'}
            value={settingsStore.values['appearance.locale']}
            options={localeOptions}
            onchange={(val) => updateSetting('appearance.locale', val as 'vi' | 'en')}
          />
        </div>
      </div>

      <div class="set-row set-row--bordered">
        <span class="set-row__label">{isEn ? 'Interface scale' : 'Kích thước giao diện'}</span>
        <div class="set-control-xs">
          <Select
            ariaLabel={isEn ? 'Interface scale' : 'Kích thước giao diện'}
            value={String(settingsStore.values['appearance.ui_scale'])}
            options={uiScaleOptions}
            onchange={(val) => updateSetting('appearance.ui_scale', Number(val) as UiScale)}
          />
        </div>
      </div>

      <div class="set-row set-row--bordered">
        <span class="set-row__label">{isEn ? 'Reading content scale' : 'Kích thước nội dung học'}</span>
        <div class="set-control-xs">
          <Select
            ariaLabel={isEn ? 'Reading content scale' : 'Kích thước nội dung học'}
            value={String(settingsStore.values['appearance.reading_scale'])}
            options={readingScaleOptions}
            onchange={(val) => updateSetting('appearance.reading_scale', Number(val) as ReadingScale)}
          />
        </div>
      </div>

      {#if previewVisible}
        <div class="scale-preview" data-testid="scale-preview-card">
          <div class="scale-preview__top">
            <span class="t-eyebrow">{isEn ? 'CONTENT SCALE PREVIEW' : 'MINH HỌA KÍCH THƯỚC NỘI DUNG'}</span>
            <Button
              variant="ghost"
              size="sm"
              onclick={() => {
                settingsStore.restoreScaleUndo();
                onSettingsChanged?.();
              }}
            >
              {isEn ? 'Revert' : 'Hoàn nguyên'}
            </Button>
          </div>
          <div class="scale-preview__title">{isEn ? 'What is a Prompt?' : 'Prompt là gì?'}</div>
          <div class="scale-preview__body">{isEn ? 'Instructions provided to an AI model.' : 'Chỉ dẫn cung cấp cho mô hình AI.'}</div>
        </div>
      {/if}
    </div>
  </section>

  <section class="set-group">
    <h2 class="set-group__title">{isEn ? 'Experience' : 'Trải nghiệm sử dụng'}</h2>
    <div class="set-accordions">
      <AccordionSection
        title={isEn ? 'Sound' : 'Âm thanh'}
        summary={settingsStore.values['audio.enabled'] ? (isEn ? 'On' : 'Bật') : (isEn ? 'Off' : 'Tắt')}
        expanded={openAccordion === 'sound'}
        ontoggle={() => toggleAccordion('sound')}
      >
        <div class="acc-body">
          <div class="acc-row">
            <span>{isEn ? 'Enable app sounds' : 'Bật âm thanh ứng dụng'}</span>
            <Toggle
              ariaLabel={isEn ? 'Enable app sounds' : 'Bật âm thanh ứng dụng'}
              checked={settingsStore.values['audio.enabled']}
              onchange={(v) => updateSetting('audio.enabled', v)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Volume' : 'Âm lượng'}</span>
            <div class="acc-slider">
              <Slider
                ariaLabel={isEn ? 'Volume' : 'Âm lượng'}
                value={settingsStore.values['audio.volume']}
                min={0}
                max={100}
                step={5}
                onchange={(v) => updateSetting('audio.volume', v)}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Preview' : 'Nghe thử'}</span>
            <Button variant="secondary" size="sm" onclick={onPlaySoundSample}>{isEn ? 'Play sample' : 'Phát âm mẫu'}</Button>
          </div>
          <div class="acc-checks">
            <Checkbox
              label={isEn ? 'Correct answer' : 'Trả lời đúng'}
              checked={settingsStore.values['audio.events.correct']}
              onchange={(v) => updateSetting('audio.events.correct', v)}
            />
            <Checkbox
              label={isEn ? 'Wrong answer' : 'Trả lời sai'}
              checked={settingsStore.values['audio.events.wrong']}
              onchange={(v) => updateSetting('audio.events.wrong', v)}
            />
            <Checkbox
              label={isEn ? 'Flip flashcard' : 'Lật Flashcard'}
              checked={settingsStore.values['audio.events.flip']}
              onchange={(v) => updateSetting('audio.events.flip', v)}
            />
            <Checkbox
              label={isEn ? 'Mini Game interaction' : 'Tương tác Mini Game'}
              checked={settingsStore.values['audio.events.game']}
              onchange={(v) => updateSetting('audio.events.game', v)}
            />
            <Checkbox
              label={isEn ? 'Session complete' : 'Hoàn thành phiên'}
              checked={settingsStore.values['audio.events.complete']}
              onchange={(v) => updateSetting('audio.events.complete', v)}
            />
            <Checkbox
              label={isEn ? 'Task finished' : 'Hoàn tất tác vụ'}
              checked={settingsStore.values['audio.events.task']}
              onchange={(v) => updateSetting('audio.events.task', v)}
            />
          </div>
        </div>
      </AccordionSection>

      <AccordionSection
        title={isEn ? 'Notifications' : 'Thông báo'}
        summary={settingsStore.values['notification.enabled'] ? (isEn ? 'On' : 'Bật') : (isEn ? 'Off' : 'Tắt')}
        expanded={openAccordion === 'notifications'}
        ontoggle={() => toggleAccordion('notifications')}
      >
        <div class="acc-body">
          {#if notificationPermissionDenied}
            <div class="perm-banner" data-testid="notification-permission-denied">
              <div class="perm-banner__text">
                <div class="perm-banner__title">{isEn ? 'Notifications not permitted' : 'Thông báo chưa được cấp quyền'}</div>
                <div class="t-caption t-text-muted">{isEn ? 'Enable permission in macOS System Settings.' : 'Bật quyền trong Cài đặt hệ thống macOS.'}</div>
              </div>
              <Button variant="secondary" size="sm" onclick={onRequestNotificationPerm}>
                {isEn ? 'Open System Settings' : 'Mở Cài đặt hệ thống'}
              </Button>
            </div>
          {/if}
          <div class="acc-row">
            <span>{isEn ? 'macOS notifications' : 'Thông báo macOS'}</span>
            <Toggle
              ariaLabel={isEn ? 'macOS notifications' : 'Thông báo macOS'}
              checked={settingsStore.values['notification.enabled']}
              onchange={(v) => updateSetting('notification.enabled', v)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Daily review reminder' : 'Nhắc ôn tập hằng ngày'}</span>
            <Toggle
              ariaLabel={isEn ? 'Daily review reminder' : 'Nhắc ôn tập hằng ngày'}
              checked={settingsStore.values['notification.daily_review']}
              onchange={(v) => updateSetting('notification.daily_review', v)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Reminder time' : 'Thời gian nhắc'}</span>
            <input
              type="time"
              class="time-input"
              aria-label={isEn ? 'Reminder time' : 'Thời gian nhắc'}
              value={settingsStore.values['notification.reminder_local_time']}
              onchange={(e) => updateSetting('notification.reminder_local_time', e.currentTarget.value)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Task completion alerts' : 'Thông báo hoàn tất tác vụ'}</span>
            <Toggle
              ariaLabel={isEn ? 'Task completion alerts' : 'Thông báo hoàn tất tác vụ'}
              checked={settingsStore.values['notification.task_completion']}
              onchange={(v) => updateSetting('notification.task_completion', v)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Quiet while learning' : 'Không làm phiền khi học'}</span>
            <Toggle
              ariaLabel={isEn ? 'Quiet while learning' : 'Không làm phiền khi học'}
              checked={settingsStore.values['notification.quiet_while_learning']}
              onchange={(v) => updateSetting('notification.quiet_while_learning', v)}
            />
          </div>
        </div>
      </AccordionSection>

      <AccordionSection
        title={isEn ? 'Shortcuts' : 'Phím tắt'}
        summary={isEn ? 'Manage' : 'Quản lý'}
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
                placeholder={isEn ? 'Search shortcuts...' : 'Tìm phím tắt...'}
                aria-label={isEn ? 'Search shortcuts' : 'Tìm phím tắt'}
              />
            </div>
            <Button variant="ghost" size="sm" onclick={onResetShortcuts}>{isEn ? 'Reset defaults' : 'Đặt lại mặc định'}</Button>
          </div>

          <div class="shortcut-list">
            {#each filteredShortcuts as entry (entry.id)}
              {@const boundKeys = settingsStore.values['shortcuts.overrides'][entry.id] ?? entry.defaultKeys}
              <div class="shortcut-row">
                <span class="shortcut-row__label">{getShortcutLabel(entry, settingsStore.values['appearance.locale'])}</span>
                <div class="shortcut-row__right">
                  <kbd class="shortcut-kbd">{boundKeys}</kbd>
                  {#if entry.editable}
                    <Button variant="ghost" size="sm" onclick={() => onEditShortcut?.(entry)}>{isEn ? 'Edit' : 'Sửa'}</Button>
                  {:else}
                    <span class="shortcut-fixed">{isEn ? 'Fixed' : 'Cố định'}</span>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        </div>
      </AccordionSection>

      <AccordionSection
        title={isEn ? 'Advanced' : 'Tùy chọn nâng cao'}
        expanded={openAccordion === 'advanced'}
        ontoggle={() => toggleAccordion('advanced')}
      >
        <div class="acc-body">
          <div class="acc-row">
            <span>{isEn ? 'Performance mode' : 'Chế độ hiệu năng'}</span>
            <div class="set-control-sm">
              <Select
                ariaLabel={isEn ? 'Performance mode' : 'Chế độ hiệu năng'}
                value={settingsStore.values['advanced.performance']}
                options={[
                  { value: 'auto', label: isEn ? 'Auto' : 'Tự động' },
                  { value: 'normal', label: isEn ? 'Standard' : 'Chuẩn' },
                  { value: 'low', label: isEn ? 'Power saver' : 'Tiết kiệm' },
                ]}
                onchange={(v) => updateSetting('advanced.performance', v as 'auto' | 'low' | 'normal')}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Reduce motion' : 'Giảm chuyển động'}</span>
            <div class="set-control-sm">
              <Select
                ariaLabel={isEn ? 'Reduce motion' : 'Giảm chuyển động'}
                value={settingsStore.values['advanced.motion']}
                options={[
                  { value: 'system', label: isEn ? 'Follow system' : 'Theo hệ thống' },
                  { value: 'reduce', label: isEn ? 'Always reduce' : 'Luôn giảm' },
                ]}
                onchange={(v) => updateSetting('advanced.motion', v as 'system' | 'reduce')}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Sidebar' : 'Sidebar'}</span>
            <div class="set-control-sm">
              <Select
                ariaLabel="Sidebar"
                value={settingsStore.values['advanced.sidebar']}
                options={[
                  { value: 'auto', label: isEn ? 'Auto' : 'Tự động' },
                  { value: 'expanded', label: isEn ? 'Always expanded' : 'Luôn mở' },
                  { value: 'collapsed', label: isEn ? 'Collapsed' : 'Thu gọn' },
                ]}
                onchange={(v) => updateSetting('advanced.sidebar', v as SidebarPref)}
              />
            </div>
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Remember window position' : 'Ghi nhớ vị trí cửa sổ'}</span>
            <Toggle
              ariaLabel={isEn ? 'Remember window position' : 'Ghi nhớ vị trí cửa sổ'}
              checked={settingsStore.values['advanced.remember_window']}
              onchange={(v) => updateSetting('advanced.remember_window', v)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Prefer resuming sessions' : 'Ưu tiên học tiếp'}</span>
            <Toggle
              ariaLabel={isEn ? 'Prefer resuming sessions' : 'Ưu tiên học tiếp'}
              checked={settingsStore.values['advanced.prefer_resume']}
              onchange={(v) => updateSetting('advanced.prefer_resume', v)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Focus mode on entry' : 'Chế độ tập trung'}</span>
            <Toggle
              ariaLabel={isEn ? 'Focus mode on entry' : 'Chế độ tập trung'}
              checked={settingsStore.values['advanced.focus_on_entry']}
              onchange={(v) => updateSetting('advanced.focus_on_entry', v)}
            />
          </div>
          <div class="acc-row">
            <span>{isEn ? 'Show Flashcard review intervals' : 'Hiện lịch ôn Flashcard'}</span>
            <Toggle
              ariaLabel={isEn ? 'Show Flashcard review intervals' : 'Hiện lịch ôn Flashcard'}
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
    color: var(--muted);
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
    font-size: var(--text-body);
    color: var(--text);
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
    border-radius: var(--radius-button);
    background: var(--hover);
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
    color: var(--text);
  }

  .scale-preview__body {
    font-size: calc(15px * var(--reading-scale));
    color: var(--muted);
  }

  .set-accordions {
    display: flex;
    flex-direction: column;
    gap: 8px;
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
    font-size: var(--text-body);
    color: var(--text);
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
    color: var(--text);
  }

  .time-input {
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg);
    color: var(--text);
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
    background: var(--bg);
    color: var(--muted);
  }

  .shortcut-search input {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--text);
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
    background: var(--hover);
    border: 1px solid var(--border);
    font-family: var(--font-code);
    font-size: 12px;
    color: var(--text);
  }

  .shortcut-fixed {
    font-size: 12px;
    color: var(--muted);
    padding: 0 8px;
  }
</style>
