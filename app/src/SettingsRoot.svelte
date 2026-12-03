<script lang="ts">
  const uiText = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { onMount } from 'svelte';
  import { translateUi } from './lib/i18n';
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
    openNativeBackupPicker,
    openNativeFolderPicker,
    openNativeSavePicker,
    openNativeImportPicker,
  } from './lib/adapters/tauri-native';
  import { isCurrentDatabaseGeneration, getDatabaseGenerationId, bootstrapApp, formatDomainError, IpcCallError } from './lib/ipc/client';
  import { subscribeDomainEvents } from './lib/ipc/events';
  import { formatBytesLabel, ipcCommands } from './lib/ipc/commands';
  import { playSoundCue } from './lib/ipc/audio';
  import { toastStore } from './lib/stores/toast.svelte';
  import { getShortcutLabel, type ShortcutEntry } from './lib/stores/shortcuts.svelte';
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
  let accordionNonce = $state(0);
  let aiScenario = $state<AiPanelScenario>('default');
  let popupBusy = $state(false);
  let popupEpoch = 0;
  let popupOperation = 0;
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
  const freeDiskLabel = $derived(
    isTauriRuntime() && typeof dataStore.storage?.free_bytes === 'number'
      ? formatBytesLabel(dataStore.storage.free_bytes, settingsStore.values['appearance.locale'])
      : undefined,
  );

  const derivedAiScenario = $derived.by<AiPanelScenario>(() => {
    if (!isTauriRuntime() || aiStore.models.length === 0) return aiScenario;
    const m06 = aiStore.models.find((m) => m.id === 'qwen3-0.6b');
    const m17 = aiStore.models.find((m) => m.id === 'qwen3-1.7b');
    if (
      aiStore.models.some(
        (m) =>
          m.runtime_state === 'loading' ||
          m.runtime_state === 'testing' ||
          m.runtime_state === 'running' ||
          m.runtime_state === 'unloading',
      )
    ) {
      return 'working';
    }
    if (aiStore.activeDownload) {
      if (aiStore.activeDownload.phase === 'verifying') return 'verify';
      if (aiStore.activeDownload.phase === 'paused') return 'paused';
      return 'download';
    }
    if (m17?.transfer_state === 'paused' || m06?.transfer_state === 'paused') return 'paused';
    if (m17?.transfer_state === 'network_error' || m06?.transfer_state === 'network_error') return 'error';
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
      if (isTauriRuntime()) void aiStore.refresh();
    } else if (normalized === 'data') {
      activeGroup = 'data';
      if (isTauriRuntime()) void dataStore.refreshStorage();
    } else if (normalized === 'general:shortcuts') {
      activeGroup = 'general';
      initialAccordion = 'shortcuts';
      accordionNonce += 1;
    } else if (normalized === 'general:notifications') {
      activeGroup = 'general';
      initialAccordion = 'notifications';
      accordionNonce += 1;
    } else if (normalized === 'general:sound') {
      activeGroup = 'general';
      initialAccordion = 'sound';
      accordionNonce += 1;
    } else if (normalized === 'general:advanced') {
      activeGroup = 'general';
      initialAccordion = 'advanced';
      accordionNonce += 1;
    } else {
      activeGroup = 'general';
    }
  }

  function syncOut() {
    if (!isTauriRuntime()) {
      void broadcastSettingsSync({ ...settingsStore.values });
    }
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

    let disposed = false;
    let unlistenSync: () => void = () => {};
    let unlistenDeepLink: () => void = () => {};
    let unlistenEvents: () => void = () => {};

    void (async () => {
      const offEvents = await subscribeDomainEvents({
        onTaskUpdated: (ev) => {
          if (ev.payload?.kind === 'model_download') {
            aiStore.applyDownloadProgress(ev.payload);
          }
        },
        onTaskFinished: (ev) => {
          if (ev.payload?.kind === 'model_download') {
            aiStore.clearDownloadProgress(String(ev.payload.model_id ?? ''));
            void aiStore.refresh();
            void dataStore.refreshStorage();
            if (ev.payload?.ok === true) {
              playSoundCue('task');
            } else if (ev.payload.error_code === 'CANCELLED') {
              toastStore.push({ title: uiText('Đã hủy tải model'), variant: 'info' });
            } else if (ev.payload.error_code && ev.payload.error_code !== 'PAUSED') {
              notifyError(new IpcCallError({
                code: String(ev.payload.error_code), message_key: '', retryable: true,
              }), uiText('Không thể tải model.'));
            }
          }
        },
        onSettingsChanged: () => {
          void settingsStore.hydrateFromBackend();
          void aiStore.refresh();
        },
        onStorageChanged: () => {
          void dataStore.refreshStorage();
        },
        onGenerationReset: () => {
          popupEpoch += 1;
          activePopup = null;
          editingShortcut = null;
          settingsStore.resetAfterGenerationChange();
          dataStore.resetAfterGenerationChange();
          void dataStore.refreshStorage();
          void aiStore.refresh();
        },
      });
      if (disposed) {
        offEvents();
        return;
      }
      unlistenEvents = offEvents;

      if (isTauriRuntime()) {
        try {
          await bootstrapApp();
          if (disposed) return;
          await Promise.all([
            settingsStore.hydrateFromBackend(),
            aiStore.refresh(),
            dataStore.refreshStorage(),
            ipcCommands
              .getNotificationPermissionStatus()
              .then((res) => {
                if (!disposed && res.status === 'ok') notificationDenied = res.data !== 'granted';
              })
              .catch(() => {}),
          ]);
        } catch (err) {
          if (!disposed) notifyError(err, uiText('Không thể tải dữ liệu cài đặt.'));
        }
      }
    })();

    void listenSettingsSync((_payload, generation) => {
      if (!isCurrentDatabaseGeneration(generation)) return;
      void settingsStore.hydrateFromBackend();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenSync = fn;
    });
    void listenSettingsDeepLink((link) => {
      applyDeepLink(link);
    }).then((fn) => {
      if (disposed) fn();
      else unlistenDeepLink = fn;
    });

    return () => {
      disposed = true;
      popupOperation++;
      stopTheme();
      window.removeEventListener('resize', onResize);
      unlistenSync();
      unlistenDeepLink();
      unlistenEvents();
    };
  });

  async function handlePopupConfirm(payload?: string) {
    if (popupBusy || !activePopup) return;
    const current = activePopup;
    const epoch = popupEpoch;
    const operation = ++popupOperation;
    const fromGeneration = getDatabaseGenerationId();
    const ownTransition = (toGeneration: string | null) =>
      operation === popupOperation && Boolean(fromGeneration && toGeneration &&
        fromGeneration !== toGeneration && toGeneration === getDatabaseGenerationId());
    popupBusy = true;
    let succeeded = true;
    try {

    if ((current === 'POP-31' || current === 'POP-31-valid') && editingShortcut && payload) {
      if (isTauriRuntime()) {
        try {
          await settingsStore.saveShortcut(editingShortcut.id, payload);
          if (epoch !== popupEpoch) return;
          toastStore.push({ title: uiText(`Đã lưu phím tắt ${payload}`), variant: 'success' });
        } catch (err) {
          succeeded = false;
          notifyError(err, uiText('Không thể lưu phím tắt.'));
        }
      } else {
        const nextOverrides = {
          ...settingsStore.values['shortcuts.overrides'],
          [editingShortcut.id]: payload,
        };
        settingsStore.update('shortcuts.overrides', nextOverrides);
        syncOut();
        toastStore.push({ title: uiText(`Đã lưu phím tắt ${payload}`), variant: 'success' });
      }
    } else if (current === 'POP-32') {
      const ok = await settingsStore.update('shortcuts.overrides', {});
          if (epoch !== popupEpoch) return;
      syncOut();
      if (ok) {
        toastStore.push({ title: uiText('Đã đặt lại toàn bộ phím tắt mặc định'), variant: 'success' });
      } else {
        succeeded = false;
        toastStore.push({ title: uiText('Không thể đặt lại phím tắt mặc định.'), variant: 'error' });
      }
    } else if (current === 'POP-35') {
      let workerOwnsCancel = false;
      if (isTauriRuntime()) {
        try {
          workerOwnsCancel = await aiStore.cancelDownload(popupModelId);
          if (epoch !== popupEpoch) return;
        } catch (err) {
          succeeded = false;
          notifyError(err, uiText('Không thể hủy tải model.'));
          return;
        }
      }
      aiScenario = 'default';
      toastStore.push({ title: uiText(workerOwnsCancel ? 'Đang hủy tải model…' : 'Đã hủy tải model'), variant: 'info' });
    } else if (current === 'POP-36') {
      if (isTauriRuntime()) {
        const mode = payload === 'safe-cancel' ? 'safe_cancel' : 'finish_then_off';
        try {
          await ipcCommands.requestAiShutdown(mode);
          if (epoch !== popupEpoch) return;
          const ok = await settingsStore.update('ai.enabled', false);
          if (epoch !== popupEpoch) return;
          if (!ok) {
            succeeded = false;
            toastStore.push({ title: uiText('Không thể lưu trạng thái tắt AI.'), variant: 'error' });
            return;
          }
        } catch (err) {
          succeeded = false;
          notifyError(err, uiText('Không thể tắt AI.'));
          return;
        }
      }
      aiScenario = 'installed-off';
      toastStore.push({ title: uiText('Đã tắt AI Offline an toàn'), variant: 'info' });
    } else if (current === 'POP-37') {
      if (isTauriRuntime()) {
        try {
          await aiStore.deleteModel(popupModelId);
          if (epoch !== popupEpoch) return;
          void dataStore.refreshStorage();
        } catch (err) {
          succeeded = false;
          notifyError(err, uiText('Không thể xóa model.'));
          return;
        }
      }
      aiScenario = 'default';
      toastStore.push({ title: uiText(`Đã xóa ${popupModelName}`), variant: 'info' });
    } else if (current === 'POP-41') {
      if (isTauriRuntime()) {
        try {
          const res = await dataStore.confirmRestore();
          succeeded = Boolean(res);
          if (res && ownTransition(res.database_generation_id)) toastStore.push({
            title: uiText('Đã khôi phục dữ liệu thành công (đã tạo bản sao an toàn)'),
            variant: 'success',
          });
        } catch (err) {
          succeeded = false;
          if (epoch === popupEpoch && operation === popupOperation) notifyError(err, uiText('Không thể khôi phục gói sao lưu.'));
        }
      } else {
        toastStore.push({ title: uiText('Đã khôi phục bản sao lưu mẫu'), variant: 'success' });
      }
    } else if (current === 'POP-42') {
      try {
        await settingsStore.resetAll();
          if (epoch !== popupEpoch) return;
        syncOut();
        toastStore.push({ title: uiText('Đã đặt lại toàn bộ cài đặt về mặc định'), variant: 'success' });
      } catch (err) {
          succeeded = false;
        notifyError(err, uiText('Không thể đặt lại cài đặt (AI hoặc tác vụ nền đang bận).'));
      }
    } else if (current === 'POP-43' || current === 'POP-43-confirmed') {
      const confirmPhrase = settingsStore.values['appearance.locale'] === 'en' ? 'DELETE' : 'XÓA';
      if (isTauriRuntime()) {
        try {
          const toGeneration = await dataStore.deleteAll(confirmPhrase);
          succeeded = Boolean(toGeneration);
          if (ownTransition(toGeneration)) toastStore.push({
            title: uiText('Đã xóa toàn bộ kiến thức và đặt lại không gian trống'), variant: 'success',
          });
        } catch (err) {
          succeeded = false;
          if (epoch === popupEpoch && operation === popupOperation) notifyError(err, uiText('Không thể xóa dữ liệu.'));
        }
      } else {
        toastStore.push({ title: uiText('Đã xóa toàn bộ kiến thức mẫu (UI preview)'), variant: 'warning' });
      }
    }
    } finally {
      if (succeeded && epoch === popupEpoch && activePopup === current) activePopup = null;
      if (operation === popupOperation) popupBusy = false;
    }
  }
  $effect(() => {
    if (!embedded && typeof document !== 'undefined') {
      document.title =
        settingsStore.values['appearance.locale'] === 'en'
          ? 'Settings — Knowledge'
          : 'Cài đặt — Knowledge';
    }
  });

  const isEnLocale = $derived(settingsStore.values['appearance.locale'] === 'en');
  const restoreCounts = $derived(dataStore.pendingRestoreReport?.manifest.counts);
  const restoreBytes = $derived(dataStore.pendingRestoreReport?.size_bytes ?? 0);
  const saveStatusLabel = $derived.by(() => {
    if (settingsStore.saveStatus === 'saving') return isEnLocale ? 'Saving settings…' : 'Đang lưu cài đặt…';
    if (settingsStore.saveStatus === 'error') return isEnLocale ? 'Could not save settings' : 'Chưa thể lưu cài đặt';
    return undefined;
  });
</script>

<div class="settings-root" class:settings-root--embedded={embedded}>
  <SettingsShell
    {activeGroup}
    compact={isCompact}
    saveStatus={settingsStore.saveStatus}
    {saveStatusLabel}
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
        {accordionNonce}
        notificationPermissionDenied={notificationDenied}
        onEditShortcut={(entry) => {
          editingShortcut = entry;
          activePopup = 'POP-31-valid';
        }}
        onResetShortcuts={() => { activePopup = 'POP-32'; }}
        onRequestNotificationPerm={async () => {
          if (isTauriRuntime()) {
            try {
              const res = await ipcCommands.requestNotificationPermission();
              if (res.status !== 'ok') {
                toastStore.push({
                  title: res.error ? formatDomainError(res.error) : uiText('Không thể kiểm tra quyền thông báo.'),
                  variant: 'error',
                });
                return;
              }
              notificationDenied = res.data !== 'granted';
              toastStore.push({
                title:
                  res.data === 'granted'
                    ? uiText('Đã cấp quyền thông báo macOS')
                    : uiText('Mở Cài đặt hệ thống macOS để cấp quyền thông báo'),
                variant: res.data === 'granted' ? 'success' : 'info',
              });
            } catch (err) {
              notifyError(err, uiText('Không thể yêu cầu quyền thông báo.'));
            }
          } else {
            toastStore.push({ title: uiText('Mở Cài đặt hệ thống macOS để cấp quyền thông báo'), variant: 'info' });
          }
        }}
        onPlaySoundSample={() => {
          playSoundCue('sample');
          toastStore.push({ title: uiText('Đã phát âm mẫu'), variant: 'info' });
        }}
        onSettingsChanged={syncOut}
      />
    {:else if activeGroup === 'ai'}
      <AiOfflineSection
        scenario={derivedAiScenario}
        compact={isCompact}
        {freeDiskLabel}
        models={aiStore.models}
        catalogState={isTauriRuntime() ? aiStore.catalogState : undefined}
        catalogError={aiStore.catalogError}
        aiEnabled={isTauriRuntime() ? settingsStore.values['ai.enabled'] : undefined}
        activeDownload={aiStore.activeDownload}
        onToggleAi={async (enabled) => {
          const ok = await settingsStore.update('ai.enabled', enabled);
          if (!ok) toastStore.push({ title: uiText('Không thể lưu cài đặt AI.'), variant: 'error' });
          if (!isTauriRuntime()) syncOut();
          return ok;
        }}
        onSelectModel={async (modelId) => {
          const ok = await settingsStore.update('ai.selected_model_id', modelId);
          if (!isTauriRuntime()) syncOut();
          if (ok) {
            if (isTauriRuntime()) await aiStore.refresh();
            toastStore.push({ title: uiText(`Đã chọn model ${modelId}`), variant: 'success' });
          } else {
            toastStore.push({ title: uiText('Không thể chuyển model AI.'), variant: 'error' });
          }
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
                  title: res?.sample_output || uiText('Kiểm tra model không đạt.'),
                  variant: 'warning',
                });
              }
            } catch (err) {
              notifyError(err, uiText('Không thể kiểm tra model.'));
            }
          } else {
            toastStore.push({ title: uiText(`Kiểm tra ${modelId}: sẵn sàng (UI preview)`), variant: 'success' });
          }
        }}
        onStartDownload={async (modelId) => {
          popupModelId = modelId;
          popupModelName = modelId === 'qwen3-0.6b' ? 'Qwen3 0.6B' : 'Qwen3 1.7B';
          if (isTauriRuntime()) {
            try {
              await aiStore.startDownload(modelId);
              toastStore.push({ title: uiText(`Đang tải ${popupModelName} từ Hugging Face…`), variant: 'info' });
            } catch (err) {
              notifyError(err, uiText('Không thể bắt đầu tải model.'));
            }
          } else {
            aiScenario = 'download';
          }
        }}
        onPauseDownload={async () => {
          if (isTauriRuntime()) {
            try {
              await aiStore.pauseDownload();
            } catch (err) {
              notifyError(err, uiText('Không thể tạm dừng tải model.'));
            }
          }
        }}
        onCancelDownload={(modelId, modelName) => {
          if (!modelId && isTauriRuntime()) return;
          if (modelId) popupModelId = modelId;
          if (modelName) popupModelName = modelName;
          activePopup = 'POP-35';
        }}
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
              notifyError(err, uiText('Không thể mở thư mục model.'));
            }
          } else {
            toastStore.push({ title: uiText('Thư mục model: ~/Library/Application Support/Knowledge/models'), variant: 'info' });
          }
        }}
        onCopyChecksum={(modelId) => {
          const m =
            (modelId ? aiStore.models.find((x) => x.id === modelId) : undefined) ??
            aiStore.models.find((x) => x.is_selected) ??
            aiStore.models[0];
          if (!m && isTauriRuntime()) return;
          const text = m
            ? `${m.repo} @ ${m.revision} | SHA-256: ${m.sha256}`
            : 'bartowski/Qwen_Qwen3-0.6B-GGUF @ 60b85c0e3d8fe0f6474f406922a26d12aca4550d | SHA-256: 9acfc1e001311f34b4252001b626f2e466d592a42065f66571bff3790d4e1b14';
          if (typeof navigator !== 'undefined' && navigator.clipboard) {
            void navigator.clipboard.writeText(text).catch(() => {});
          }
          toastStore.push({ title: uiText('Đã sao chép revision và checksum SHA-256'), variant: 'success' });
        }}
      />
    {:else}
      <DataSection
        compact={isCompact}
        busy={dataStore.busy || popupBusy}
        storage={dataStore.storage}
        storageState={isTauriRuntime() ? dataStore.storageState : undefined}
        storageError={dataStore.storageError}
        onOpenFinder={async () => {
          if (isTauriRuntime()) {
            try {
              await ipcCommands.openDataFolder();
            } catch (err) {
              notifyError(err, uiText('Không thể mở thư mục dữ liệu.'));
            }
          } else {
            toastStore.push({ title: uiText('Thư mục dữ liệu: ~/Library/Application Support/Knowledge'), variant: 'info' });
          }
        }}
        onCleanCache={async () => {
          if (isTauriRuntime()) {
            try {
              const r = await dataStore.cleanCache();
              const freed = r ? formatBytesLabel(r.removed_bytes_logical, settingsStore.values['appearance.locale']) : '0 B';
              toastStore.push({ title: uiText(`Đã dọn bộ nhớ đệm (giải phóng ${freed})`), variant: 'success' });
            } catch (err) {
              notifyError(err, uiText('Không thể dọn bộ nhớ đệm.'));
            }
          } else {
            toastStore.push({ title: uiText('Đã dọn dẹp bộ nhớ đệm'), variant: 'success' });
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
                  title: uiText(`Đã sao lưu ${receipt.counts.topics} chủ đề (${formatBytesLabel(receipt.size_bytes, settingsStore.values['appearance.locale'])})`),
                  variant: 'success',
                });
              }
            } catch (err) {
              notifyError(err, uiText('Không thể tạo bản sao lưu.'));
            }
          } else {
            toastStore.push({
              title: picked ? uiText(`Đã chọn vị trí sao lưu: ${picked}`) : uiText('Mở hộp thoại sao lưu (UI preview)'),
              variant: 'info',
            });
          }
        }}
        onRestoreFile={async () => {
          if (isTauriRuntime()) {
            const picked = await openNativeBackupPicker();
            if (!picked) return;
            try {
              await dataStore.preflightRestore(picked);
              activePopup = 'POP-41';
            } catch (err) {
              notifyError(err, uiText('Gói sao lưu không hợp lệ.'));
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
                notifyError(err, uiText('Thư mục sao lưu không thể ghi hoặc nằm trong thư mục dữ liệu.'));
                return;
              }
            }
            const ok = await settingsStore.update('backup.folder', folder);
            syncOut();
            if (ok) {
              toastStore.push({ title: uiText(`Đã chọn: ${folder}`), variant: 'success' });
            } else {
              toastStore.push({ title: uiText('Không thể lưu thư mục sao lưu.'), variant: 'error' });
            }
          } else if (!isTauriRuntime()) {
            toastStore.push({ title: uiText('Đã chọn thư mục sao lưu mẫu'), variant: 'info' });
          }
        }}
        onResetSettings={() => { activePopup = 'POP-42'; }}
        onDeleteAllData={async () => {
          const epoch = popupEpoch;
          if (isTauriRuntime()) {
            try {
              const impact = await dataStore.refreshDeleteImpact();
              if (epoch !== popupEpoch || !impact || !isCurrentDatabaseGeneration(impact.generation_id)) return;
            } catch (error) {
              if (epoch === popupEpoch) notifyError(error, uiText('Không thể kiểm tra dữ liệu sẽ xóa. Vui lòng thử lại.'));
              return;
            }
          }
          activePopup = 'POP-43';
        }}
        onSettingsChanged={syncOut}
      />
    {/if}
  </SettingsShell>

  <SettingsPopups
    busy={popupBusy || dataStore.busy}
    spec={activePopup}
    shortcutActionId={editingShortcut?.id}
    shortcutActionLabel={editingShortcut ? getShortcutLabel(editingShortcut, settingsStore.values['appearance.locale']) : (isEnLocale ? 'Global search' : 'Tìm kiếm toàn ứng dụng')}
    modelName={popupModelName}
    modelSizeLabel={aiStore.models.find((m) => m.id === popupModelId)?.size_label}
    {freeDiskLabel}
    deleteConfirmWord={isEnLocale ? 'DELETE' : 'XÓA'}
    restoreImpactItems={restoreCounts
      ? (isEnLocale
          ? [
              `${restoreCounts.topics} topics · ${restoreCounts.chapters} chapters · ${restoreCounts.lessons} lessons`,
              `${restoreCounts.flashcards} flashcards and review history`,
              `Settings and source data (${formatBytesLabel(restoreBytes, settingsStore.values['appearance.locale'])})`,
            ]
          : [
              `${restoreCounts.topics} chủ đề · ${restoreCounts.chapters} chương · ${restoreCounts.lessons} bài`,
              `${restoreCounts.flashcards} Flashcard và lịch sử ôn tập`,
              `Cài đặt và dữ liệu nguồn (${formatBytesLabel(restoreBytes, settingsStore.values['appearance.locale'])})`,
            ])
      : undefined}
    deleteImpactItems={dataStore.deleteImpact
      ? (isEnLocale
          ? [
              `${dataStore.deleteImpact.topics} topics · ${dataStore.deleteImpact.chapters} chapters · ${dataStore.deleteImpact.lessons} lessons`,
              `${dataStore.deleteImpact.flashcards} flashcards · ${dataStore.deleteImpact.questions} Q&A questions`,
            ]
          : [
              `${dataStore.deleteImpact.topics} chủ đề · ${dataStore.deleteImpact.chapters} chương · ${dataStore.deleteImpact.lessons} bài`,
              `${dataStore.deleteImpact.flashcards} Flashcard · ${dataStore.deleteImpact.questions} câu hỏi Q&A`,
            ])
      : undefined}
    onClose={() => { if (!popupBusy && !dataStore.busy) activePopup = null; }}
    onConfirm={(p) => void handlePopupConfirm(p)}
  />

  {#if !embedded}<ToastHost />{/if}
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
