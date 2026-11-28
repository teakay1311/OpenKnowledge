import { isTauriRuntime } from '../adapters/tauri-native';
import { ipcCommands, type ModelRowSnapshot } from '../ipc/commands';

export interface ModelDownloadProgress {
  modelId: string;
  downloadedBytes: number;
  expectedBytes: number;
  phase: 'downloading' | 'verifying' | 'paused' | 'error';
}

function createAiStore() {
  let models = $state<ModelRowSnapshot[]>([]);
  let loading = $state(false);
  let activeDownload = $state<ModelDownloadProgress | null>(null);
  let refreshSeq = 0;

  async function refresh(): Promise<void> {
    if (!isTauriRuntime()) return;
    const seq = ++refreshSeq;
    loading = true;
    try {
      const catalog = await ipcCommands.getModelCatalog();
      if (seq !== refreshSeq) return;
      models = catalog;
    } catch {
      // non-fatal
    } finally {
      if (seq === refreshSeq) loading = false;
    }
  }

  function applyDownloadProgress(payload: Record<string, unknown>): void {
    const modelId = String(payload.model_id ?? '');
    if (!modelId) return;
    const downloadedBytes = Number(payload.downloaded_bytes ?? 0);
    const expectedBytes = Number(payload.expected_bytes ?? 0);
    const phase = String(payload.phase ?? 'downloading') as ModelDownloadProgress['phase'];
    activeDownload = { modelId, downloadedBytes, expectedBytes, phase };
  }

  function clearDownloadProgress(): void {
    activeDownload = null;
  }

  async function startDownload(modelId: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await ipcCommands.startModelDownload(modelId);
    await refresh();
  }

  async function pauseDownload(): Promise<void> {
    if (!isTauriRuntime()) return;
    await ipcCommands.pauseModelDownload();
  }

  async function cancelDownload(): Promise<void> {
    if (!isTauriRuntime()) return;
    await ipcCommands.cancelModelDownload();
    activeDownload = null;
    await refresh();
  }

  async function deleteModel(modelId: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await ipcCommands.deleteInstalledModel(modelId);
    await refresh();
  }

  async function testModel(modelId: string) {
    if (!isTauriRuntime()) return null;
    const res = await ipcCommands.testInstalledModel(modelId);
    await refresh();
    return res;
  }

  return {
    get models() { return models; },
    get loading() { return loading; },
    get activeDownload() { return activeDownload; },
    refresh,
    applyDownloadProgress,
    clearDownloadProgress,
    startDownload,
    pauseDownload,
    cancelDownload,
    deleteModel,
    testModel,
  };
}

export const aiStore = createAiStore();
