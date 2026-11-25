<script lang="ts">
  import { onMount } from 'svelte';
  import { settingsStore, type AppSettings } from './lib/stores/settings.svelte';
  import { computeLayoutMetrics } from './lib/stores/layout';
  import {
    applyNativePlatformAttribute,
    broadcastSettingsSync,
    listenSettingsDeepLink,
    listenSettingsSync,
    openNativeFolderPicker,
    openNativeSavePicker,
    openNativeImportPicker,
  } from './lib/adapters/tauri-native';
  import { toastStore } from './lib/stores/toast.svelte';
  import type { ShortcutEntry } from './lib/stores/shortcuts.svelte';
  import SettingsShell, { type SettingsGroup } from './components/settings/SettingsShell.svelte';
  import GeneralSection, { type GeneralAccordionKey } from './components/settings/GeneralSection.svelte';
  import AiOfflineSection, { type AiPanelScenario } from './components/settings/AiOfflineSection.svelte';
  import DataSection from './components/settings/DataSection.svelte';
  import SettingsPopups, { type SettingsPopupSpec } from './components/settings/SettingsPopups.svelte';
  import ToastHost from './components/primitives/ToastHost.svelte';

  interface Props {
    initialGroup?: SettingsGroup;
    embedded?: boolean;
  }

  let { initialGroup = 'general', embedded = false }: Props = $props();

  let activeGroup = $state<SettingsGroup>('general');
  let initialAccordion = $state<GeneralAccordionKey>('none');
  let aiScenario = $state<AiPanelScenario>('default');
  let activePopup = $state<SettingsPopupSpec | null>(null);
  let editingShortcut = $state<ShortcutEntry | null>(null);
  let popupModelName = $state('Qwen3 1.7B');
  let windowWidth = $state(860);

  const settingsLayout = $derived(
    computeLayoutMetrics(windowWidth, 680, settingsStore.values['appearance.ui_scale'], 'auto', null),
  );
  const isCompact = $derived(settingsLayout.settingsSidebarMode === 'horizontal');

  function applyDeepLink(link: string | null) {
    if (!link) return;
    const normalized = link.replace('.', ':');
    if (normalized === 'ai') {
      activeGroup = 'ai';
    } else if (normalized === 'data') {
      activeGroup = 'data';
    } else if (normalized === 'general:shortcuts') {
      activeGroup = 'general';
      initialAccordion = 'shortcuts';
    } else if (normalized === 'general:notifications') {
      activeGroup = 'general';
      initialAccordion = 'notifications';
    } else if (normalized === 'general:sound') {
      activeGroup = 'general';
      initialAccordion = 'sound';
    } else if (normalized === 'general:advanced') {
      activeGroup = 'general';
      initialAccordion = 'advanced';
    } else {
      activeGroup = 'general';
    }
  }

  function syncOut() {
    broadcastSettingsSync({ ...settingsStore.values });
  }

  onMount(() => {
    applyNativePlatformAttribute();
    activeGroup = initialGroup;
    const params = new URLSearchParams(window.location.search);
    applyDeepLink(params.get('link'));

    const stopTheme = settingsStore.bindSystemThemeListener();
    windowWidth = window.innerWidth;
    const onResize = () => {
      windowWidth = window.innerWidth;
    };
    window.addEventListener('resize', onResize);

    let unlistenSync: () => void = () => {};
    let unlistenDeepLink: () => void = () => {};
    void listenSettingsSync((payload) => {
      for (const [key, val] of Object.entries(payload)) {
        if (key in settingsStore.values) {
          settingsStore.update(key as keyof AppSettings, val as never);
        }
      }
    }).then((fn) => {
      unlistenSync = fn;
    });
    void listenSettingsDeepLink((link) => {
      applyDeepLink(link);
    }).then((fn) => {
      unlistenDeepLink = fn;
    });

    return () => {
      stopTheme();
      window.removeEventListener('resize', onResize);
      unlistenSync();
      unlistenDeepLink();
    };
  });

  function handlePopupConfirm(payload?: string) {
    if ((activePopup === 'POP-31' || activePopup === 'POP-31-valid') && editingShortcut && payload) {
      const nextOverrides = {
        ...settingsStore.values['shortcuts.overrides'],
        [editingShortcut.id]: payload,
      };
      settingsStore.update('shortcuts.overrides', nextOverrides);
      syncOut();
      toastStore.push({ title: `Đã lưu phím tắt ${payload}`, variant: 'success' });
    } else if (activePopup === 'POP-32') {
      settingsStore.update('shortcuts.overrides', {});
      syncOut();
      toastStore.push({ title: 'Đã đặt lại toàn bộ phím tắt mặc định', variant: 'success' });
    } else if (activePopup === 'POP-35') {
      aiScenario = 'default';
      toastStore.push({ title: 'Đã hủy tải model', variant: 'info' });
    } else if (activePopup === 'POP-36') {
      aiScenario = 'installed-off';
      toastStore.push({ title: 'Đã tắt AI Offline an toàn', variant: 'info' });
    } else if (activePopup === 'POP-37') {
      aiScenario = 'default';
      toastStore.push({ title: `Đã xóa ${popupModelName}`, variant: 'info' });
    } else if (activePopup === 'POP-41') {
      toastStore.push({ title: 'Đã khôi phục bản sao lưu mẫu', variant: 'success' });
    } else if (activePopup === 'POP-42') {
      settingsStore.resetAll();
      syncOut();
      toastStore.push({ title: 'Đã đặt lại toàn bộ cài đặt về mặc định', variant: 'success' });
    } else if (activePopup === 'POP-43' || activePopup === 'POP-43-confirmed') {
      toastStore.push({ title: 'Đã xóa toàn bộ kiến thức mẫu (UI preview)', variant: 'warning' });
    }
    activePopup = null;
  }
</script>

<div class="settings-root" class:settings-root--embedded={embedded}>
  <SettingsShell
    {activeGroup}
    compact={isCompact}
    onSelectGroup={(g) => { activeGroup = g; }}
  >
    {#if activeGroup === 'general'}
      <GeneralSection
        compact={isCompact}
        {initialAccordion}
        onEditShortcut={(entry) => {
          editingShortcut = entry;
          activePopup = 'POP-31-valid';
        }}
        onResetShortcuts={() => { activePopup = 'POP-32'; }}
        onRequestNotificationPerm={() => {
          toastStore.push({ title: 'Mở Cài đặt hệ thống macOS để cấp quyền thông báo', variant: 'info' });
        }}
        onPlaySoundSample={() => {
          toastStore.push({ title: 'Đã phát âm mẫu (UI preview)', variant: 'info' });
        }}
        onSettingsChanged={syncOut}
      />
    {:else if activeGroup === 'ai'}
      <AiOfflineSection
        scenario={aiScenario}
        compact={isCompact}
        onCancelDownload={() => { activePopup = 'POP-35'; }}
        onDisableWhileWorking={() => { activePopup = 'POP-36'; }}
        onDeleteModel={(name) => {
          popupModelName = name;
          activePopup = 'POP-37';
        }}
        onOpenModelFolder={() => {
          toastStore.push({ title: 'Thư mục model: ~/Library/Application Support/Knowledge/models', variant: 'info' });
        }}
        onCopyChecksum={() => {
          toastStore.push({ title: 'Đã sao chép revision và checksum SHA-256', variant: 'success' });
        }}
      />
    {:else}
      <DataSection
        compact={isCompact}
        onOpenFinder={() => {
          toastStore.push({ title: 'Thư mục dữ liệu: ~/Library/Application Support/Knowledge', variant: 'info' });
        }}
        onCleanCache={() => {
          toastStore.push({ title: 'Đã dọn dẹp bộ nhớ đệm', variant: 'success' });
        }}
        onBackupNow={async () => {
          const picked = await openNativeSavePicker('Knowledge-Backup.kbackup', 'Tạo bản sao lưu');
          toastStore.push({
            title: picked ? `Đã chọn vị trí sao lưu: ${picked}` : 'Mở hộp thoại sao lưu (UI preview)',
            variant: 'info',
          });
        }}
        onRestoreFile={async () => {
          await openNativeImportPicker();
          activePopup = 'POP-41';
        }}
        onPickBackupFolder={async () => {
          const folder = await openNativeFolderPicker('Chọn thư mục sao lưu');
          if (folder) {
            settingsStore.update('backup.folder', folder);
            syncOut();
          }
          toastStore.push({ title: folder ? `Đã chọn: ${folder}` : 'Đã chọn thư mục sao lưu mẫu', variant: 'info' });
        }}
        onResetSettings={() => { activePopup = 'POP-42'; }}
        onDeleteAllData={() => { activePopup = 'POP-43'; }}
        onSettingsChanged={syncOut}
      />
    {/if}
  </SettingsShell>

  <SettingsPopups
    spec={activePopup}
    shortcutActionLabel={editingShortcut?.label ?? 'Tìm kiếm toàn ứng dụng'}
    modelName={popupModelName}
    onClose={() => { activePopup = null; }}
    onConfirm={handlePopupConfirm}
  />

  <ToastHost />
</div>

<style>
  .settings-root {
    width: 100%;
    height: 100vh;
    overflow: hidden;
  }

  .settings-root--embedded {
    height: 680px;
    border-radius: var(--radius-dialog);
    border: 1px solid var(--border);
    box-shadow: var(--shadow-modal);
  }
</style>
