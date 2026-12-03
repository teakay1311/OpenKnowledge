import {it,expect,vi,beforeEach} from 'vitest';
vi.mock('../../src/lib/adapters/tauri-native',()=>({isTauriRuntime:()=>true}));
vi.mock('../../src/lib/ipc/commands',async()=>{const actual=await vi.importActual<typeof import('../../src/lib/ipc/commands')>('../../src/lib/ipc/commands');return{...actual,ipcCommands:{...actual.ipcCommands,getStorageSnapshot:vi.fn(),getModelCatalog:vi.fn(),cancelModelDownload:vi.fn()}};});
import {ipcCommands} from '../../src/lib/ipc/commands';
import {dataStore} from '../../src/lib/stores/data.svelte';
import {aiStore} from '../../src/lib/stores/ai.svelte';
const row={id:'qwen3-0.6b',expected_bytes:100,durable_bytes:40,transfer_state:'downloading'};
beforeEach(()=>{vi.clearAllMocks();dataStore.resetAfterGenerationChange();aiStore.clearDownloadProgress();});
it('REG-B14 storage error is distinct from real zero storage',async()=>{
 vi.mocked(ipcCommands.getStorageSnapshot).mockRejectedValueOnce(new Error('read denied'));
 await dataStore.refreshStorage();expect((dataStore as any).storageState).toBe('error');expect((dataStore as any).storageError).toContain('read denied');expect(dataStore.storage).toBeNull();
 vi.mocked(ipcCommands.getStorageSnapshot).mockResolvedValueOnce({total_bytes:0,sources_bytes:0,models_bytes:0,database_bytes:0,cache_bytes:0} as any);
 await dataStore.refreshStorage();expect((dataStore as any).storageState).toBe('ready');expect(dataStore.storage?.total_bytes).toBe(0);
});
it('REG-B14 catalog failure is observable instead of silently falling back',async()=>{
 vi.mocked(ipcCommands.getModelCatalog).mockRejectedValueOnce(new Error('catalog offline'));
 await aiStore.refresh();expect((aiStore as any).catalogState).toBe('error');expect((aiStore as any).catalogError).toContain('catalog offline');
});
it('REG-B31 reconstructs downloading progress from persisted snapshot',async()=>{
 vi.mocked(ipcCommands.getModelCatalog).mockResolvedValueOnce([row] as any);await aiStore.refresh();
 expect(aiStore.activeDownload).toEqual({modelId:row.id,downloadedBytes:40,expectedBytes:100,phase:'downloading'});
});
it('REG-B31 an older refresh cannot overwrite progress received while reading',async()=>{
 let release!:(v:any)=>void;vi.mocked(ipcCommands.getModelCatalog).mockImplementationOnce(()=>new Promise(r=>{release=r;}));
 const task=aiStore.refresh();aiStore.applyDownloadProgress({model_id:row.id,downloaded_bytes:70,expected_bytes:100,phase:'downloading'});release([row]);await task;
 expect(aiStore.activeDownload?.downloadedBytes).toBe(70);
});

it('P1-01 a worker-owned cancel keeps the row until task.finished reports the outcome',async()=>{
 vi.mocked(ipcCommands.getModelCatalog).mockResolvedValueOnce([row] as any);await aiStore.refresh();
 vi.mocked(ipcCommands.cancelModelDownload).mockResolvedValueOnce(true);
 const workerOwns=await aiStore.cancelDownload(row.id);
 expect(ipcCommands.cancelModelDownload).toHaveBeenCalledWith(row.id);
 expect(workerOwns).toBe(true);
 expect(aiStore.activeDownload?.modelId).toBe(row.id);
 expect(ipcCommands.getModelCatalog).toHaveBeenCalledTimes(1);
 console.log('P1-01 an active worker cancel waits for task.finished instead of clearing the row early');
});
it('P1-01 a paused cancel clears the row and reloads the catalog',async()=>{
 vi.mocked(ipcCommands.getModelCatalog).mockResolvedValueOnce([{...row,transfer_state:'paused'}] as any);await aiStore.refresh();
 vi.mocked(ipcCommands.cancelModelDownload).mockResolvedValueOnce(true);
 vi.mocked(ipcCommands.getModelCatalog).mockResolvedValueOnce([]);
 const workerOwns=await aiStore.cancelDownload(row.id);
 expect(workerOwns).toBe(false);
 expect(aiStore.activeDownload).toBeNull();
 expect(ipcCommands.getModelCatalog).toHaveBeenCalledTimes(2);
 console.log('P1-01 a direct cancel reports completion only after the cleanup and catalog reload');
});

// Audit 03/12/2026 #11: a background refresh must not blank the rendered AI or storage panel.
it('keeps the rendered catalog and storage while a background refresh is in flight',async()=>{
 let release!:(v:any)=>void;
 vi.mocked(ipcCommands.getModelCatalog).mockResolvedValueOnce([row] as any);
 await aiStore.refresh();
 expect((aiStore as any).catalogState).toBe('ready');
 vi.mocked(ipcCommands.getModelCatalog).mockImplementationOnce(()=>new Promise(r=>{release=r;}));
 const pendingCatalog=aiStore.refresh();
 expect((aiStore as any).catalogState).toBe('ready');
 expect(aiStore.models.length).toBe(1);
 release([row]);await pendingCatalog;
 expect((aiStore as any).catalogState).toBe('ready');

 const snapshot={total_bytes:5,sources_bytes:0,models_bytes:5,database_bytes:0,cache_bytes:0};
 vi.mocked(ipcCommands.getStorageSnapshot).mockResolvedValueOnce(snapshot as any);
 await dataStore.refreshStorage();
 expect(dataStore.storage?.total_bytes).toBe(5);
 vi.mocked(ipcCommands.getStorageSnapshot).mockImplementationOnce(()=>new Promise(r=>{release=r;}));
 const pendingStorage=dataStore.refreshStorage();
 expect((dataStore as any).storageState).toBe('ready');
 expect(dataStore.storage?.total_bytes).toBe(5);
 release({...snapshot,total_bytes:9,models_bytes:9});await pendingStorage;
 expect(dataStore.storage?.total_bytes).toBe(9);
 console.log('Audit #11 a background refresh keeps the open catalog and storage panels on screen');
});
