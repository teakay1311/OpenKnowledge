import { getDatabaseGenerationId, IpcCallError } from '../ipc/client';
import { isTauriRuntime } from '../adapters/tauri-native';
import {
  ipcCommands,
  type BackupCreatedReceipt,
  type DeleteAllImpact,
  type RestorePreflightReport,
  type StorageSnapshot,
} from '../ipc/commands';

function createDataStore() {
  let storage = $state<StorageSnapshot | null>(null);
  let storageState = $state<'loading' | 'error' | 'ready'>(isTauriRuntime() ? 'loading' : 'ready');
  let storageError = $state<string | null>(null);
  let deleteImpact = $state<DeleteAllImpact | null>(null);
  let lastBackup = $state<BackupCreatedReceipt | null>(null);
  let pendingRestorePath = $state<string | null>(null);
  let pendingRestoreReport = $state<RestorePreflightReport | null>(null);
  let busy = $state(false);
  let storageSeq = 0;
  let impactSeq = 0;
  let operation = 0;
  function beginOperation(): number {
    if (busy) throw new IpcCallError({code:'ACTIVE_JOB_CONFLICT',message_key:'ACTIVE_JOB_CONFLICT',retryable:true});
    busy = true;
    return ++operation;
  }
  function endOperation(token: number) { if (operation === token) busy = false; }


  function resetAfterGenerationChange() {
    storageSeq += 1;
    impactSeq += 1;
    storage = null; storageState = 'loading'; storageError = null;
    deleteImpact = null;
    pendingRestorePath = null;
    pendingRestoreReport = null;
  }

  async function refreshStorage(): Promise<void> {
    if (!isTauriRuntime()) return;
    const seq = ++storageSeq;
    // A background refresh must keep the rendered snapshot so the storage panel stays in place.
    if (!storage || storageState === 'error') storageState = 'loading';
    storageError = null;
    try {
      const next = await ipcCommands.getStorageSnapshot();
      if (seq !== storageSeq) return;
      storage = next; storageState = 'ready';
    } catch (error) {
      if (seq !== storageSeq) return;
      storageState = 'error'; storageError = error instanceof Error ? error.message : 'Không thể đọc dung lượng lưu trữ.';
    }
  }

  async function refreshDeleteImpact(): Promise<DeleteAllImpact | null> {
    if (!isTauriRuntime()) return null;
    const seq = ++impactSeq;
    deleteImpact = null;
    try {
      const next = await ipcCommands.getDeleteKnowledgeImpact();
      if (seq !== impactSeq || next.generation_id !== getDatabaseGenerationId()) return null;
      deleteImpact = next;
      return deleteImpact;
    } catch (error) {
      if (seq !== impactSeq) return null;
      throw error;
    }
  }

  async function cleanCache() {
    if (!isTauriRuntime()) return null;
    const token = beginOperation();
    try {
      const res = await ipcCommands.clearCache();
      await refreshStorage();
      return res;
    } finally {
      endOperation(token);
    }
  }

  async function createBackup(destPath: string, includesModels = false): Promise<BackupCreatedReceipt | null> {
    if (!isTauriRuntime()) return null;
    const token = beginOperation();
    try {
      const receipt = await ipcCommands.startBackup(destPath, 'manual', includesModels);
      lastBackup = receipt;
      await refreshStorage();
      return receipt;
    } finally {
      endOperation(token);
    }
  }

  async function preflightRestore(archivePath: string): Promise<RestorePreflightReport | null> {
    if (!isTauriRuntime()) return null;
    const token = beginOperation();
    try {
      const report = await ipcCommands.validateRestorePackage(archivePath);
      pendingRestorePath = archivePath;
      pendingRestoreReport = report;
      return report;
    } finally {
      endOperation(token);
    }
  }

  async function confirmRestore() {
    if (!isTauriRuntime() || !pendingRestorePath) return null;
    const token = beginOperation();
    try {
      const res = await ipcCommands.restoreBackup(pendingRestorePath);
      pendingRestorePath = null;
      pendingRestoreReport = null;
      return res;
    } finally {
      endOperation(token);
    }
  }

  async function deleteAll(confirmation: string): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const token = beginOperation();
    try {
      const context = deleteImpact;
      if (!context || context.generation_id !== getDatabaseGenerationId()) throw new IpcCallError({code:'STALE_GENERATION',message_key:'STALE_GENERATION',retryable:true});
      return await ipcCommands.deleteAllKnowledge(confirmation, context.generation_id);
    } finally {
      endOperation(token);
    }
  }

  return {
    get storageState() { return storageState; },
    get storageError() { return storageError; },
    get storage() { return storage; },
    get deleteImpact() { return deleteImpact; },
    get lastBackup() { return lastBackup; },
    get pendingRestorePath() { return pendingRestorePath; },
    get pendingRestoreReport() { return pendingRestoreReport; },
    get busy() { return busy; },
    refreshStorage,
    resetAfterGenerationChange,
    refreshDeleteImpact,
    cleanCache,
    createBackup,
    preflightRestore,
    confirmRestore,
    deleteAll,
  };
}

export const dataStore = createDataStore();
