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
  let deleteImpact = $state<DeleteAllImpact | null>(null);
  let lastBackup = $state<BackupCreatedReceipt | null>(null);
  let pendingRestorePath = $state<string | null>(null);
  let pendingRestoreReport = $state<RestorePreflightReport | null>(null);
  let busy = $state(false);

  async function refreshStorage(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      storage = await ipcCommands.getStorageSnapshot();
    } catch {
      // ignore non-fatal storage scan error
    }
  }

  async function refreshDeleteImpact(): Promise<DeleteAllImpact | null> {
    if (!isTauriRuntime()) return null;
    try {
      deleteImpact = await ipcCommands.getDeleteKnowledgeImpact();
      return deleteImpact;
    } catch {
      return null;
    }
  }

  async function cleanCache() {
    if (!isTauriRuntime()) return null;
    busy = true;
    try {
      const res = await ipcCommands.clearCache();
      await refreshStorage();
      return res;
    } finally {
      busy = false;
    }
  }

  async function createBackup(destPath: string, includesModels = false): Promise<BackupCreatedReceipt | null> {
    if (!isTauriRuntime()) return null;
    busy = true;
    try {
      const receipt = await ipcCommands.startBackup(destPath, 'manual', includesModels);
      lastBackup = receipt;
      await refreshStorage();
      return receipt;
    } finally {
      busy = false;
    }
  }

  async function preflightRestore(archivePath: string): Promise<RestorePreflightReport | null> {
    if (!isTauriRuntime()) return null;
    busy = true;
    try {
      const report = await ipcCommands.validateRestorePackage(archivePath);
      pendingRestorePath = archivePath;
      pendingRestoreReport = report;
      return report;
    } finally {
      busy = false;
    }
  }

  async function confirmRestore() {
    if (!isTauriRuntime() || !pendingRestorePath) return null;
    busy = true;
    try {
      const res = await ipcCommands.restoreBackup(pendingRestorePath);
      pendingRestorePath = null;
      pendingRestoreReport = null;
      await refreshStorage();
      return res;
    } finally {
      busy = false;
    }
  }

  async function deleteAll(confirmation: string): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    busy = true;
    try {
      const newGen = await ipcCommands.deleteAllKnowledge(confirmation);
      await refreshStorage();
      return newGen;
    } finally {
      busy = false;
    }
  }

  return {
    get storage() { return storage; },
    get deleteImpact() { return deleteImpact; },
    get lastBackup() { return lastBackup; },
    get pendingRestorePath() { return pendingRestorePath; },
    get pendingRestoreReport() { return pendingRestoreReport; },
    get busy() { return busy; },
    refreshStorage,
    refreshDeleteImpact,
    cleanCache,
    createBackup,
    preflightRestore,
    confirmRestore,
    deleteAll,
  };
}

export const dataStore = createDataStore();
