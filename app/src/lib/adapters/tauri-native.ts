import { translateUi } from '../i18n';
const nativeText = (text: string) => translateUi(text,typeof document !== 'undefined' && document.documentElement.lang === 'en' ? 'en' : 'vi');
/** Native Tauri 2 bridge — safe fallback when running Vite dev or Playwright harness outside Tauri */

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__ !== 'undefined';
}

export function applyNativePlatformAttribute(): void {
  if (typeof document === 'undefined' || typeof navigator === 'undefined') return;
  if (isTauriRuntime() && /Mac/i.test(navigator.userAgent)) {
    document.documentElement.dataset.platform = 'macos';
  }
}

export async function listenSettingsDeepLink(handler: (link: string) => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  try {
    const { listen } = await import('@tauri-apps/api/event');
    return await listen<string>('knowledge://settings-deeplink', (event) => {
      handler(event.payload);
    });
  } catch {
    return () => {};
  }
}

export async function openSettingsNativeWindow(deepLink?: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('open_settings_window', { deepLink: deepLink ?? null });
    return true;
  } catch {
    return false;
  }
}

export async function closeSettingsNativeWindow(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('close_settings_window');
    return true;
  } catch {
    return false;
  }
}

export async function toggleNativeFullScreen(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    const win = getCurrentWindow();
    const isFs = await win.isFullscreen();
    await win.setFullscreen(!isFs);
    return true;
  } catch {
    return false;
  }
}

export async function openNativeImportPicker(): Promise<string[] | null> {
  if (!isTauriRuntime()) return null;
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({
      multiple: true,
      title: nativeText('Nhập tài liệu'),
      filters: [
        {
          name: nativeText('Tài liệu hỗ trợ'),
          extensions: ['pdf', 'docx', 'md', 'markdown', 'txt', 'json'],
        },
      ],
    });
    if (selected === null) return [];
    return Array.isArray(selected) ? selected : [selected];
  } catch {
    return null;
  }
}

export async function openNativeBackupPicker(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({
      multiple: false,
      title: nativeText('Chọn gói sao lưu để khôi phục'),
      filters: [
        {
          name: nativeText('Gói sao lưu Knowledge'),
          extensions: ['kbackup', 'knowledgebackup'],
        },
      ],
    });
    if (selected === null) return null;
    return Array.isArray(selected) ? (selected[0] ?? null) : selected;
  } catch {
    return null;
  }
}

export async function openNativeSavePicker(defaultPath: string, title: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    const { save } = await import('@tauri-apps/plugin-dialog');
    return await save({ defaultPath, title: nativeText(title) });
  } catch {
    return null;
  }
}

export async function openNativeFolderPicker(title: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({ directory: true, multiple: false, title: nativeText(title) });
    return typeof selected === 'string' ? selected : null;
  } catch {
    return null;
  }
}

export async function listenNativeMenu(handler: (action: string) => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  try {
    const { listen } = await import('@tauri-apps/api/event');
    const unlisten = await listen<string>('knowledge://menu-action', (event) => {
      handler(event.payload);
    });
    return unlisten;
  } catch {
    return () => {};
  }
}

export async function broadcastSettingsSync(payload: Record<string, unknown>, generation?: string | null): Promise<void> {
  if (!isTauriRuntime() || !generation) return;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('sync_settings_broadcast', { payload, generation });
  } catch {
    // non-fatal in UI-only pass
  }
}

export async function listenSettingsSync(
  handler: (payload: Record<string, unknown>, generation: string) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  try {
    const { listen } = await import('@tauri-apps/api/event');
    return await listen<{ values: Record<string, unknown>; generation: string }>('knowledge://settings-sync', (event) => {
      handler(event.payload.values, event.payload.generation);
    });
  } catch {
    return () => {};
  }
}
