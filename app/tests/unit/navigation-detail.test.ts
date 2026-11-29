import { beforeEach, afterEach, expect, it, vi } from 'vitest';
import { appStore } from '../../src/lib/stores/app-state.svelte';
import { ipcCommands, type TopicProjection } from '../../src/lib/ipc/commands';

vi.mock('../../src/lib/adapters/tauri-native', () => ({ isTauriRuntime: () => true }));
vi.mock('../../src/lib/ipc/commands', async original => {
 const m=await original<typeof import('../../src/lib/ipc/commands')>();
 return {...m,ipcCommands:{...m.ipcCommands,getTopicDetail:vi.fn(),getLibrarySnapshot:vi.fn(),listFolders:vi.fn(),getDashboardSnapshot:vi.fn(),getTaskSnapshot:vi.fn()}};
});
const projection=(title='Fresh'):TopicProjection=>({id:'target',folder_id:'f',folder_name:'Folder',title,description:'',kind:'standalone_practice',metadata_rev:1,completed_lessons:0,valid_lessons:0,readiness:'ready',open_issue_count:0,entities:[],sources:[],issues:[]});
function deferred<T>() { let resolve!:(value:T)=>void;const promise=new Promise<T>(done=>{resolve=done;});return{promise,resolve}; }
beforeEach(()=>{vi.clearAllMocks();appStore.topics=[];vi.mocked(ipcCommands.listFolders).mockResolvedValue([]);vi.mocked(ipcCommands.getLibrarySnapshot).mockResolvedValue([projection()]);vi.mocked(ipcCommands.getDashboardSnapshot).mockResolvedValue({} as never);vi.mocked(ipcCommands.getTaskSnapshot).mockResolvedValue([]);});
afterEach(()=>vi.useRealTimers());
it('Search detail retries after a same-generation hydration and returns the requested topic',async()=>{
 const first=deferred<TopicProjection>();vi.mocked(ipcCommands.getTopicDetail).mockReturnValueOnce(first.promise).mockResolvedValue(projection());
 const pending=appStore.refreshTopicDetailForNavigation('target',()=>true);
 await appStore.hydrateAll();first.resolve(projection('Old'));
 expect((await pending)?.title).toBe('Fresh');expect(appStore.topics[0].title).toBe('Fresh');expect(ipcCommands.getTopicDetail).toHaveBeenCalledTimes(2);
});
it('a canceled detail response never updates the topic store',async()=>{
 const response=deferred<TopicProjection>();let current=true;vi.mocked(ipcCommands.getTopicDetail).mockReturnValue(response.promise);
 const pending=appStore.refreshTopicDetailForNavigation('target',()=>current);current=false;response.resolve(projection('Canceled'));
 expect(await pending).toBeNull();expect(appStore.topics).toHaveLength(0);
});
it('Search detail has a total deadline and ignores its late response',async()=>{
 vi.useFakeTimers();const response=deferred<TopicProjection>();vi.mocked(ipcCommands.getTopicDetail).mockReturnValue(response.promise);
 const pending=appStore.refreshTopicDetailForNavigation('target',()=>true);const rejected=expect(pending).rejects.toMatchObject({code:'READ_FAILED'});
 await vi.advanceTimersByTimeAsync(10_000);await rejected;response.resolve(projection('Late'));await Promise.resolve();await Promise.resolve();expect(appStore.topics).toHaveLength(0);
});
it('a backend read failure is surfaced without treating the topic as deleted',async()=>{
 vi.mocked(ipcCommands.getTopicDetail).mockRejectedValue(new Error('read failure'));appStore.topics=[{id:'target',title:'Existing'} as never];
 await expect(appStore.refreshTopicDetailForNavigation('target',()=>true)).rejects.toThrow('read failure');expect(appStore.topics[0].title).toBe('Existing');expect(ipcCommands.getTopicDetail).toHaveBeenCalledTimes(1);
});
it('continuous hydration cannot cause more than three detail attempts',async()=>{
 vi.mocked(ipcCommands.getTopicDetail).mockImplementation(async()=>{await appStore.hydrateAll();return projection();});
 await expect(appStore.refreshTopicDetailForNavigation('target',()=>true)).rejects.toMatchObject({code:'READ_FAILED'});expect(ipcCommands.getTopicDetail).toHaveBeenCalledTimes(3);
});
