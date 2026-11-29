import {it,expect,vi,beforeEach} from 'vitest';
vi.mock('../../src/lib/adapters/tauri-native',()=>({isTauriRuntime:()=>true}));
vi.mock('../../src/lib/ipc/commands',async()=>{const actual=await vi.importActual<typeof import('../../src/lib/ipc/commands')>('../../src/lib/ipc/commands');return{...actual,ipcCommands:{...actual.ipcCommands,getStorageSnapshot:vi.fn(),getModelCatalog:vi.fn()}};});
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
