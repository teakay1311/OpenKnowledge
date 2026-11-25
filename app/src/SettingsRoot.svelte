<script lang="ts">
  import { onMount } from 'svelte';
  import { settingsStore } from './lib/stores/settings.svelte';
  import { aiStore } from './lib/stores/ai.svelte';
  import { dataStore } from './lib/stores/data.svelte';
  import { computeLayoutMetrics } from './lib/stores/layout';
  import {
    applyNativePlatformAttribute,
    broadcastSettingsSync,
    isTauriRuntime,
    listenSettingsDeepLink,
    listenSettingsSync,
    openNativeFolderPicker,
    openNativeSavePicker,
    openNativeImportPicker,
  } from './lib/adapters/tauri-native';
  import { bootstrapApp, IpcCallError } from './lib/ipc/client';
  import { subscribeDomainEvents } from './lib/ipc/events';
  import { formatBytesLabel, ipcCommands } from './lib/ipc/commands';
  import { playSoundCue } from './lib/ipc/audio';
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
  let popupModelId = $state<'qwen3-0.6b' | 'qwen3-1.7b'>('qwen3-1.7b');
  let windowWidth = $state(860);
  let notificationDenied = $state(false);

  const settingsLayout = $derived(
    computeLayoutMetrics(windowWidth, 680, settingsStore.values['appearance.ui_scale'], 'auto', null),
  );
  const isCompact = $derived(settingsLayout.settingsSidebarMode === 'horizontal');

  const derivedAiScenario = $derived.by<AiPanelScenario>(() => {
    if (!isTauriRuntime() || aiStore.models.length === 0) return aiScenario;
    const m06 = aiStore.models.find((m) => m.id === 'qwen3-0.6b');
    const m17 = aiStore.models.find((m) => m.id === 'qwen3-1.7b');
    if (aiStore.activeDownload) {
      if (aiStore.activeDownload.phase === 'verifying') return 'verify';
      if (aiStore.activeDownload.phase === 'paused') return 'paused';
      return 'download';
    }
    if (m17?.transfer_state === 'paused') return 'paused';
    if (m17?.transfer_state === 'network_error') return 'error';
    if (m17?.compatibility_state === 'incompatible' || m06?.compatibility_state === 'incompatible') {
      return 'incompatible';
    }
    const has06 = m06?.installation_state === 'present';
    const has17 = m17?.installation_state === 'present';
    if (has06 && has17) return 'both';
    if (has06 || has17) {
      return settingsStore.values['ai.enabled'] ? 'ready' : 'installed-off';
    }
    return aiScenario;
  });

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
    void broadcastSettingsSync({ ...settingsStore.values });
  }

  function notifyError(err: unknown, fallback: string) {
    const msg = err instanceof IpcCallError ? err.message : fallback;
    toastStore.push({ title: msg, variant: 'error' });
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
    let unlistenEvents: () => void = () => {};

    void (async () => {
      unlistenEvents = await subscribeDomainEvents({
        onTaskUpdated: (ev) => {
          if (ev.payload?.kind === 'model_download') {
            aiStore.applyDownloadProgress(ev.payload);
          }
        },
        onTaskFinished: (ev) => {
          if (ev.payload?.kind === 'model_download') {
            aiStore.clearDownloadProgress();
            void aiStore.refresh();
            void dataStore.refreshStorage();
            playSoundCue('task');
          }
        },
        onSettingsChanged: () => {
          void settingsStore.hydrateFromBackend();
        },
        onStorageChanged: () => {
          void dataStore.refreshStorage();
        },
        onGenerationReset: () => {
          void settingsStore.hydrateFromBackend();
          void dataStore.refreshStorage();
          void aiStore.refresh();
        },
      });

      if (isTauriRuntime()) {
        await bootstrapApp();
        await Promise.all([
          settingsStore.hydrateFromBackend(),
          aiStore.refresh(),
          dataStore.refreshStorage(),
          ipcCommands
            .getNotificationPermissionStatus()
            .then((res) => {
              notificationDenied = res.data !== 'granted';
            })
            .catch(() => {}),
        ]);
      }
    })();

    void listenSettingsSync((payload) => {
      settingsStore.applyRemoteSnapshot(payload);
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
      unlistenEvents();
    };
  });

  async function handlePopupConfirm(payload?: string) {
    const current = activePopup;
    activePopup = null;

    if ((current === 'POP-31' || current === 'POP-31-valid') && editingShortcut && payload) {
      if (isTauriRuntime()) {
        try {
          const full = await ipcCommands.saveShortcut(editingShortcut.id, payload);
          settingsStore.applyRemoteSnapshot(full);
          toastStore.push({ title: `Đã lưu phím tắt ${payload}`, variant: 'success' });
        } catch (err) {
          notifyError(err, 'Không thể lưu phím tắt.');
        }
      } else {
        const nextOverrides = {
          ...settingsStore.values['shortcuts.overrides'],
          [editingShortcut.id]: payload,
        };
        settingsStore.update('shortcuts.overrides', nextOverrides);
        syncOut();
        toastStore.push({ title: `Đã lưu phím tắt ${payload}`, variant: 'success' });
      }
    } else if (current === 'POP-32') {
      settingsStore.update('shortcuts.overrides', {});
      syncOut();
      toastStore.push({ title: 'Đã đặt lại toàn bộ phím tắt mặc định', variant: 'success' });
    } else if (current === 'POP-35') {
      if (isTauriRuntime()) {
        try {
          await aiStore.cancelDownload();
        } catch (err) {
          notifyError(err, 'Không thể hủy tải model.');
        }
      }
      aiScenario = 'default';
      toastStore.push({ title: 'Đã hủy tải model', variant: 'info' });
    } else if (current === 'POP-36') {
      if (isTauriRuntime()) {
        const mode = payload === 'safe-cancel' ? 'safe_cancel' : 'finish_then_off';
        try {
          await ipcCommands.requestAiShutdown(mode);
          settingsStore.update('ai.enabled', false);
        } catch (err) {
          notifyError(err, 'Không thể tắt AI.');
        }
      }
      aiScenario = 'installed-off';
      toastStore.push({ title: 'Đã tắt AI Offline an toàn', variant: 'info' });
    } else if (current === 'POP-37') {
      if (isTauriRuntime()) {
        try {
          await aiStore.deleteModel(popupModelId);
          void dataStore.refreshStorage();
        } catch (err) {
          notifyError(err, 'Không thể xóa model.');
          return;
        }
      }
      aiScenario = 'default';
      toastStore.push({ title: `Đã xóa ${popupModelName}`, variant: 'info' });
    } else if (current === 'POP-41') {
      if (isTauriRuntime()) {
        try {
          const res = await dataStore.confirmRestore();
          if (res) {
            toastStore.push({
              title: 'Đã khôi phục dữ liệu thành công (đã tạo bản sao an toàn)',
              variant: 'success',
            });
          }
        } catch (err) {
          notifyError(err, 'Không thể khôi phục gói sao lưu.');
        }
      } else {
        toastStore.push({ title: 'Đã khôi phục bản sao lưu mẫu', variant: 'success' });
      }
    } else if (current === 'POP-42') {
      try {
        await settingsStore.resetAll();
        syncOut();
        toastStore.push({ title: 'Đã đặt lại toàn bộ cài đặt về mặc định', variant: 'success' });
      } catch (err) {
        notifyError(err, 'Không thể đặt lại cài đặt (AI hoặc tác vụ nền đang bận).');
      }
    } else if (current === 'POP-43' || current === 'POP-43-confirmed') {
      const confirmPhrase = settingsStore.values['appearance.locale'] === 'en' ? 'DELETE' : 'XÓA';
      if (isTauriRuntime()) {
        try {
          await dataStore.deleteAll(confirmPhrase);
          toastStore.push({ title: 'Đã xóa toàn bộ kiến thức và đặt lại không gian trống', variant: 'warning' });
        } catch (err) {
          notifyError(err, 'Không thể xóa dữ liệu.');
        }
      } else {
        toastStore.push({ title: 'Đã xóa toàn bộ kiến thức mẫu (UI preview)', variant: 'warning' });
      }
    }
  }
</script>

<div class="settings-root" class:settings-root--embedded={embedded}>
  <SettingsShell
    {activeGroup}
    compact={isCompact}
    onSelectGroup={(g) => {
      activeGroup = g;
      if (isTauriRuntime()) {
        if (g === 'ai') void aiStore.refresh();
        if (g === 'data') void dataStore.refreshStorage();
      }
    }}
  >
    {#if activeGroup === 'general'}
      <GeneralSection
        compact={isCompact}
        {initialAccordion}
        notificationPermissionDenied={notificationDenied}
        onEditShortcut={(entry) => {
          editingShortcut = entry;
          activePopup = 'POP-31-valid';
        }}
        onResetShortcuts={() => { activePopup = 'POP-32'; }}
        onRequestNotificationPerm={async () => {
          if (isTauriRuntime()) {
            const res = await ipcCommands.requestNotificationPermission();
            notificationDenied = res.data !== 'granted';
            toastStore.push({
              title:
                res.data === 'granted'
                  ? 'Đã cấp quyền thông báo macOS'
                  : 'Mở Cài đặt hệ thống macOS để cấp quyền thông báo',
              variant: res.data === 'granted' ? 'success' : 'info',
            });
          } else {
            toastStore.push({ title: 'Mở Cài đặt hệ thống macOS để cấp quyền thông báo', variant: 'info' });
          }
        }}
        onPlaySoundSample={() => {
          playSoundCue('sample');
          toastStore.push({ title: 'Đã phát âm mẫu', variant: 'info' });
        }}
        onSettingsChanged={syncOut}
      />
    {:else if activeGroup === 'ai'}
      <AiOfflineSection
        scenario={derivedAiScenario}
        compact={isCompact}
        models={aiStore.models}
        activeDownload={aiStore.activeDownload}
        onToggleAi={(enabled) => {
          settingsStore.update('ai.enabled', enabled);
          syncOut();
        }}
        onSelectModel={(modelId) => {
          settingsStore.update('ai.selected_model_id', modelId);
          syncOut();
          toastStore.push({ title: `Đã chọn model ${modelId}`, variant: 'success' });
        }}
        onTestModel={async (modelId) => {
          if (isTauriRuntime()) {
            try {
              const res = await aiStore.testModel(modelId);
              if (res?.passed) {
                toastStore.push({
                  title: `Model OK · ${res.backend_label} · ${res.latency_ms}ms`,
                  variant: 'success',
                });
              } else {
                toastStore.push({
                  title: res?.sample_output || 'Kiểm tra model không đạt.',
                  variant: 'warning',
                });
              }
            } catch (err) {
              notifyError(err, 'Không thể kiểm tra model.');
            }
          } else {
            toastStore.push({ title: `Kiểm tra ${modelId}: sẵn sàng (UI preview)`, variant: 'success' });
          }
        }}
        onStartDownload={async (modelId) => {
          popupModelId = modelId;
          popupModelName = modelId === 'qwen3-0.6b' ? 'Qwen3 0.6B' : 'Qwen3 1.7B';
          if (isTauriRuntime()) {
            try {
              await aiStore.startDownload(modelId);
              toastStore.push({ title: `Đang tải ${popupModelName} từ Hugging Face…`, variant: 'info' });
            } catch (err) {
              notifyError(err, 'Không thể bắt đầu tải model.');
            }
          } else {
            aiScenario = 'download';
          }
        }}
        onPauseDownload={() => {
          if (isTauriRuntime()) void aiStore.pauseDownload();
        }}
        onCancelDownload={() => { activePopup = 'POP-35'; }}
        onDisableWhileWorking={() => { activePopup = 'POP-36'; }}
        onDeleteModel={(name) => {
          popupModelName = name;
          popupModelId = name.includes('0.6B') ? 'qwen3-0.6b' : 'qwen3-1.7b';
          activePopup = 'POP-37';
        }}
        onOpenModelFolder={async () => {
          if (isTauriRuntime()) {
            try {
              await ipcCommands.openModelFolder();
            } catch (err) {
              notifyError(err, 'Không thể mở thư mục model.');
            }
          } else {
            toastStore.push({ title: 'Thư mục model: ~/Library/Application Support/Knowledge/models', variant: 'info' });
          }
        }}
        onCopyChecksum={() => {
          const m = aiStore.models.find((x) => x.is_selected) ?? aiStore.models[0];
          const text = m
            ? `${m.repo} @ ${m.revision} | SHA-256: ${m.sha256}`
            : 'bartowski/Qwen_Qwen3-0.6B-GGUF @ 60b85c0e3d8fe0f6474f406922a26d12aca4550d | SHA-256: 9acfc1e001311f34b4252001b626f2e466d592a42065f66571bff3790d4e1b14';
          if (typeof navigator !== 'undefined' && navigator.clipboard) {
            void navigator.clipboard.writeText(text).catch(() => {});
          }
          toastStore.push({ title: 'Đã sao chép revision và checksum SHA-256', variant: 'success' });
        }}
      />
    {:else}
      <DataSection
        compact={isCompact}
        storage={dataStore.storage}
        onOpenFinder={async () => {
          if (isTauriRuntime()) {
            try {
              await ipcCommands.openDataFolder();
            } catch (err) {
              notifyError(err, 'Không thể mở thư mục dữ liệu.');
            }
          } else {
            toastStore.push({ title: 'Thư mục dữ liệu: ~/Library/Application Support/Knowledge', variant: 'info' });
          }
        }}
        onCleanCache={async () => {
          if (isTauriRuntime()) {
            try {
              const r = await dataStore.cleanCache();
              const freed = r ? formatBytesLabel(r.removed_bytes_logical) : '0 B';
              toastStore.push({ title: `Đã dọn bộ nhớ đệm (giải phóng ${freed})`, variant: 'success' });
            } catch (err) {
              notifyError(err, 'Không thể dọn bộ nhớ đệm.');
            }
          } else {
            toastStore.push({ title: 'Đã dọn dẹp bộ nhớ đệm', variant: 'success' });
          }
        }}
        onBackupNow={async () => {
          const picked = await openNativeSavePicker('Knowledge-Backup.kbackup', 'Tạo bản sao lưu');
          if (isTauriRuntime()) {
            if (!picked) return;
            try {
              const receipt = await dataStore.createBackup(picked, false);
              if (receipt) {
                toastStore.push({
                  title: `Đã sao lưu ${receipt.counts.topics} chủ đề (${formatBytesLabel(receipt.size_bytes)})`,
                  variant: 'success',
                });
              }
            } catch (err) {
              notifyError(err, 'Không thể tạo bản sao lưu.');
            }
          } else {
            toastStore.push({
              title: picked ? `Đã chọn vị trí sao lưu: ${picked}` : 'Mở hộp thoại sao lưu (UI preview)',
              variant: 'info',
            });
          }
        }}
        onRestoreFile={async () => {
          if (isTauriRuntime()) {
            const picked = await openNativeImportPicker();
            const first = picked?.[0];
            if (!first) return;
            try {
              await dataStore.preflightRestore(first);
              activePopup = 'POP-41';
            } catch (err) {
              notifyError(err, 'Gói sao lưu không hợp lệ.');
            }
          } else {
            await openNativeImportPicker();
            activePopup = 'POP-41';
          }
        }}
        onPickBackupFolder={async () => {
          const folder = await openNativeFolderPicker('Chọn thư mục sao lưu');
          if (folder) {
            if (isTauriRuntime()) {
              try {
                await ipcCommands.validateBackupFolder(folder);
              } catch (err) {
                notifyError(err, 'Thư mục sao lưu không thể ghi hoặc nằm trong thư mục dữ liệu.');
                return;
              }
            }
            settingsStore.update('backup.folder', folder);
            syncOut();
            toastStore.push({ title: `Đã chọn: ${folder}`, variant: 'success' });
          } else if (!isTauriRuntime()) {
            toastStore.push({ title: 'Đã chọn thư mục sao lưu mẫu', variant: 'info' });
          }
        }}
        onResetSettings={() => { activePopup = 'POP-42'; }}
        onDeleteAllData={async () => {
          if (isTauriRuntime()) {
            await dataStore.refreshDeleteImpact();
          }
          activePopup = 'POP-43';
        }}
        onSettingsChanged={syncOut}
      />
    {/if}
  </SettingsShell>

  <SettingsPopups
    spec={activePopup}
    shortcutActionLabel={editingShortcut?.label ?? 'Tìm kiếm toàn ứng dụng'}
    modelName={popupModelName}
    deleteConfirmWord={settingsStore.values['appearance.locale'] === 'en' ? 'DELETE' : 'XÓA'}
    onClose={() => { activePopup = null; }}
    onConfirm={(p) => void handlePopupConfirm(p)}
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
