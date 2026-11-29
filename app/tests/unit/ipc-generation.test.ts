import { beforeEach, describe, expect, it, vi } from 'vitest';
import { bootstrapApp, getDatabaseGenerationId, invokeIpc, setDatabaseGenerationId, onDatabaseGenerationChange } from '../../src/lib/ipc/client';
import { DomainEventDispatcher } from '../../src/lib/ipc/events';

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('../../src/lib/adapters/tauri-native', () => ({ isTauriRuntime: () => true }));

function resetEvent(from: string, to: string, id = to) {
  return {
    event_id: id,
    event_type: 'data.restored',
    database_generation_id: to,
    data_revision: 1,
    sequence: 1,
    payload: { previous_generation: from },
  };
}

function response(from: string, to: string) {
  return { status: 'ok', database_generation_id: to, previous_generation: from, data_revision: 1, data: to };
}

describe('IPC generation transitions', () => {
  beforeEach(() => { setDatabaseGenerationId('A'); invoke.mockReset(); });

  it('keeps a reconciliation created re-entrantly by a generation listener', async () => {
    let finish!: (value: unknown) => void;
    let started!: () => void;
    const secondStarted = new Promise<void>(resolve => { started = resolve; });
    invoke.mockResolvedValueOnce({ status: 'ok', database_generation_id: 'B', data: { database_generation_id: 'B', data_revision: 1, data_dir: '/qa' } })
      .mockImplementationOnce(() => { started(); return new Promise(resolve => { finish = resolve; }); });
    let second: ReturnType<typeof bootstrapApp> | undefined;
    const off = onDatabaseGenerationChange(() => { second = bootstrapApp(); });
    try {
      await bootstrapApp(); await secondStarted;
      expect(bootstrapApp()).toBe(second);
      expect(invoke).toHaveBeenCalledTimes(2);
      finish({ status: 'ok', database_generation_id: 'B', data: { database_generation_id: 'B', data_revision: 1, data_dir: '/qa' } });
      await second;
    } finally { off(); }
  });

  it.each([false, true])('notifies each window once with event-first=%s', async (eventFirst) => {
    const resetMain = vi.fn();
    const resetSettings = vi.fn();
    const main = new DomainEventDispatcher({ onGenerationReset: resetMain });
    const settings = new DomainEventDispatcher({ onGenerationReset: resetSettings });
    try {
      let release!: (value: unknown) => void;
      let entered!: () => void;
      const started = new Promise<void>(resolve => { entered = resolve; });
      invoke.mockImplementationOnce(() => { entered(); return new Promise(resolve => { release = resolve; }); });
      const pending = invokeIpc('restore_backup');
      await started;
      if (eventFirst) settings.ingest(resetEvent('A', 'B'));
      release(response('A', 'B'));
      expect((await pending).status).toBe('ok');
      main.ingest(resetEvent('A', 'B'));
      settings.ingest(resetEvent('A', 'B', 'duplicate'));
      expect(getDatabaseGenerationId()).toBe('B');
      expect(resetMain).toHaveBeenCalledTimes(1);
      expect(resetSettings).toHaveBeenCalledTimes(1);
    } finally {
      main.dispose();
      settings.dispose();
    }
  });

  it('discards in-flight snapshot data after a generation reset even without a generation argument', async () => {
    let finish!: (value: unknown) => void;
    let start!: () => void;
    const started = new Promise<void>((resolve) => { start = resolve; });
    invoke.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; start(); }));
    const dispatcher = new DomainEventDispatcher({});
    try {
      const pending = invokeIpc('get_storage_snapshot', {}, { includeGeneration: false });
      await started;
      dispatcher.ingest(resetEvent('A', 'B'));
      finish({ status: 'ok', database_generation_id: 'A', data_revision: 9, data: {} });
      expect(await pending).toMatchObject({ status: 'error', error: { code: 'STALE_GENERATION' } });
      expect(getDatabaseGenerationId()).toBe('B');
    } finally { dispatcher.dispose(); }
  });

  it('releases newly registered handles when their response belongs to a retired generation', async () => {
    let finish!: (value: unknown) => void;
    let started!: () => void;
    const ready = new Promise<void>(resolve => { started = resolve; });
    invoke.mockImplementationOnce(() => { started(); return new Promise(resolve => { finish = resolve; }); })
      .mockResolvedValueOnce({ status: 'ok', database_generation_id: 'B', data: true });
    const pending = invokeIpc('register_import_paths', { paths: ['/qa/doc.md'] });
    await ready; setDatabaseGenerationId('B');
    finish({ status: 'ok', database_generation_id: 'A', data: [{ handle_id: 'retired-handle' }] });
    expect(await pending).toMatchObject({ status: 'error', error: { code: 'STALE_GENERATION' } });
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('release_import_handles', expect.objectContaining({ handleIds: ['retired-handle'] })));
  });

  it('reconciles an out-of-order chain from the live bootstrap and ignores an obsolete reset', async () => {
    const reset = vi.fn();
    const dispatcher = new DomainEventDispatcher({ onGenerationReset: reset });
    invoke.mockResolvedValueOnce({
      status: 'ok', database_generation_id: 'C',
      data: { database_generation_id: 'C', data_revision: 9, data_dir: '/fixture' },
    });
    try {
      dispatcher.ingest(resetEvent('B', 'C'));
      dispatcher.ingest(resetEvent('A', 'B'));
      await bootstrapApp();
      expect(invoke).toHaveBeenCalledTimes(1);
      expect(getDatabaseGenerationId()).toBe('C');
      expect(reset).toHaveBeenCalledTimes(1);
      dispatcher.ingest(resetEvent('A', 'B'));
      expect(getDatabaseGenerationId()).toBe('C');
    } finally { dispatcher.dispose(); }
  });
});

it('refreshes issue state once for duplicate events and rejects retired-generation invalidations',()=>{
 setDatabaseGenerationId('live');
 const refresh=vi.fn();const session=vi.fn();
 const dispatcher=new DomainEventDispatcher({onKnowledgeChanged:refresh,onSessionChanged:session});
 const event={event_id:'issue-commit',event_type:'review_issues.changed',database_generation_id:'live',data_revision:4,sequence:7,payload:{topic_id:'topic',state:'resolved'}};
 try {
  expect(dispatcher.ingest(event)).toBe(true);expect(dispatcher.ingest(event)).toBe(false);dispatcher.flush();expect(refresh).toHaveBeenCalledTimes(1);
  expect(dispatcher.ingest({...event,event_id:'retired',database_generation_id:'old'})).toBe(false);dispatcher.flush();expect(refresh).toHaveBeenCalledTimes(1);
  dispatcher.ingest({...event,event_id:'schedule',event_type:'learning.schedule_changed',sequence:8});dispatcher.flush();expect(session).toHaveBeenCalledTimes(1);
 }finally{dispatcher.dispose();}
});

import { dataStore } from '../../src/lib/stores/data.svelte';
import { ipcCommands } from '../../src/lib/ipc/commands';
it('postrelease: delete impact failure is reported and retires the old confirmation',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();dataStore.resetAfterGenerationChange();
 invoke.mockResolvedValueOnce({status:'ok',database_generation_id:'A',data_revision:1,data:{generation_id:'A',topics:1}});
 expect(await dataStore.refreshDeleteImpact()).toMatchObject({topics:1});
 invoke.mockResolvedValueOnce({status:'error',database_generation_id:'A',error:{code:'READ_FAILED',message_key:'Cannot inspect data',retryable:true}});
 await expect(dataStore.refreshDeleteImpact()).rejects.toMatchObject({code:'READ_FAILED'});
 expect(dataStore.deleteImpact).toBeNull();
});
it('wave5: delete never replaces the confirmation generation with a newer generation',async()=>{
 setDatabaseGenerationId('B');invoke.mockReset();invoke.mockResolvedValueOnce({status:'error',database_generation_id:'B',error:{code:'STALE_GENERATION',message_key:'Old confirmation',retryable:true}});
 await expect(ipcCommands.deleteAllKnowledge('XÓA','A')).rejects.toMatchObject({code:'STALE_GENERATION'});
 expect(invoke).toHaveBeenCalledWith('delete_all_knowledge',expect.objectContaining({generation:'A'}));
});
it('wave5: delayed impact cannot recreate a confirmation after generation reset',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();dataStore.resetAfterGenerationChange();let finish!:(value:unknown)=>void;
 invoke.mockImplementationOnce(()=>new Promise(resolve=>finish=resolve));const pending=dataStore.refreshDeleteImpact();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledTimes(1));setDatabaseGenerationId('B');dataStore.resetAfterGenerationChange();
 finish({status:'ok',database_generation_id:'A',data_revision:1,data:{generation_id:'A',topics:1,chapters:0,lessons:0,flashcards:0,questions:0,required_confirmation:'XÓA'}});
 expect(await pending).toBeNull();expect(dataStore.deleteImpact).toBeNull();await expect(dataStore.deleteAll('XÓA')).rejects.toThrow();expect(invoke).toHaveBeenCalledTimes(1);
});

import { invokeUnwrap, getCurrentDataRevision } from '../../src/lib/ipc/client';
import { appStore } from '../../src/lib/stores/app-state.svelte';
import { tasksStore } from '../../src/lib/stores/tasks.svelte';
import { mapTopicProjectionToTopicItem, type TopicProjection } from '../../src/lib/ipc/commands';
// Svelte async tracking can resolve the real Tauri module; keep the external transport double identical.
Object.defineProperty(window,'__TAURI_INTERNALS__',{configurable:true,value:{invoke}});
const wave6Topic=(title:string):TopicProjection=>({id:'w6-topic',folder_id:'f',folder_name:'F',title,description:'',kind:'standalone_practice',metadata_rev:1,completed_lessons:0,valid_lessons:0,readiness:'ready',open_issue_count:0,sources:[],issues:[],entities:[]});
function wave6Ok(data:unknown,revision=1){return{status:'ok',database_generation_id:'A',data_revision:revision,data};}
it('wave6: resync during bootstrap discards the outstanding generation snapshot',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();let finish!:(v:unknown)=>void;
 invoke.mockImplementationOnce(()=>new Promise(resolve=>finish=resolve)).mockResolvedValueOnce({status:'ok',database_generation_id:'B',data:{database_generation_id:'B',data_revision:8,data_dir:'/fixture'}});
 const first=bootstrapApp();await vi.waitFor(()=>expect(invoke).toHaveBeenCalledTimes(1));const second=bootstrapApp(true);finish({status:'ok',database_generation_id:'A',data:{database_generation_id:'A',data_revision:1,data_dir:'/fixture'}});await Promise.all([first,second]);expect(getDatabaseGenerationId()).toBe('B');expect(invoke).toHaveBeenCalledTimes(2);
});
it.each(['transport rejected',new Error('transport rejected'),{reason:'transport rejected'}])('wave6: raw transport rejection becomes a typed error (%s)',async reason=>{
 setDatabaseGenerationId('A');invoke.mockReset();invoke.mockRejectedValueOnce(reason);await expect(invokeUnwrap('get_storage_snapshot')).rejects.toMatchObject({name:'IpcCallError',code:'INTERNAL_ERROR',raw:{details:{transport:true}}});
});
it('wave6: backup retains exclusive data operation ownership until it finishes',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();dataStore.resetAfterGenerationChange();let finish!:(v:unknown)=>void;
 invoke.mockImplementation((c:string)=>c==='start_backup'?new Promise(resolve=>finish=resolve):Promise.resolve(wave6Ok({})));
 const backup=dataStore.createBackup('/outside/backup.zip');await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('start_backup',expect.anything()));
 try{await expect(dataStore.cleanCache()).rejects.toMatchObject({code:'ACTIVE_JOB_CONFLICT'});expect(dataStore.busy).toBe(true);expect(invoke.mock.calls.filter(([c])=>c==='clear_cache')).toHaveLength(0);}
 finally{finish(wave6Ok({path:'/outside/backup.zip'}));await backup;}
 expect(dataStore.busy).toBe(false);
});
it('wave6: the latest detail response wins for the same topic',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();appStore.topics=[mapTopicProjectionToTopicItem(wave6Topic('Initial'))];const finishes:Array<(v:unknown)=>void>=[];
 invoke.mockImplementation(()=>new Promise(resolve=>finishes.push(resolve)));const old=appStore.refreshTopicDetail('w6-topic'),fresh=appStore.refreshTopicDetail('w6-topic');await vi.waitFor(()=>expect(finishes,JSON.stringify(invoke.mock.calls)).toHaveLength(2));finishes[1](wave6Ok(wave6Topic('Fresh'),3));await fresh;finishes[0](wave6Ok(wave6Topic('Old'),2));await old;expect(appStore.topics[0].title).toBe('Fresh');expect(getCurrentDataRevision()).toBe(3);
});
it('wave6: an older hydration cannot overwrite a detail already applied after hydration started',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();appStore.topics=[mapTopicProjectionToTopicItem(wave6Topic('Initial'))];let library!:(v:unknown)=>void;
 invoke.mockImplementation((c:string)=>c==='get_library_snapshot'?new Promise(resolve=>library=resolve):Promise.resolve(wave6Ok(c==='get_topic_detail'?wave6Topic('New detail'):c==='get_dashboard_snapshot'?{}:[])));
 const hydrate=appStore.hydrateAll();await vi.waitFor(()=>expect(typeof library).toBe('function'));await appStore.refreshTopicDetail('w6-topic');library(wave6Ok([wave6Topic('Old hydration')]));await hydrate;expect(appStore.topics[0].title).toBe('New detail');
});
it('wave6: retry without an explicit version sends the known job version',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();tasksStore.resetAfterGenerationChange();tasksStore.setJobs([{id:'retry-v3',filename:'x.md',status:'error',stageLabel:'Failed',jobVersion:3,progressPercent:null}]);invoke.mockImplementation((c:string)=>Promise.resolve(wave6Ok(c==='get_task_snapshot'?[]:true)));tasksStore.retryJob('retry-v3');await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('retry_import_job',expect.objectContaining({expectedJobVersion:3})));
});
it('wave6 review: an older empty hydration retains a topic opened after its snapshot started',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();appStore.topics=[];let library!:(v:unknown)=>void;
 invoke.mockImplementation((c:string)=>c==='get_library_snapshot'?new Promise(resolve=>library=resolve):Promise.resolve(wave6Ok(c==='get_topic_detail'?wave6Topic('Just imported'):c==='get_dashboard_snapshot'?{}:[])));
 const hydrate=appStore.hydrateAll();await vi.waitFor(()=>expect(typeof library).toBe('function'));appStore.openTopicDetail('w6-topic');await vi.waitFor(()=>expect(appStore.topics.map(t=>t.id)).toContain('w6-topic'));library(wave6Ok([]));await hydrate;
 expect(appStore.topics.map(t=>t.id)).toContain('w6-topic');expect(appStore.selectedTopicId).toBe('w6-topic');
 invoke.mockImplementation((c:string)=>Promise.resolve(wave6Ok(c==='get_dashboard_snapshot'?{}:[])));await appStore.hydrateAll();expect(appStore.topics).toHaveLength(0);expect(appStore.selectedTopicId).toBeNull();
});
it('rv6: timed report replay preserves request generation and timing payload',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();invoke.mockResolvedValue(wave6Ok('issue-id'));
 const params={entityId:'entity',reasonCode:'user_reported',note:'note',sessionId:'session',itemId:'item',skipCurrent:true,timeContext:{activeSegmentMs:5000,durationBaseMs:2000,leaseId:'lease',expectedSessionVersion:4}};
 await ipcCommands.reportContentIssue(params,{requestId:'rv6-stable-report',generation:'A'});await ipcCommands.reportContentIssue(params,{requestId:'rv6-stable-report',generation:'A'});
 expect(invoke.mock.calls).toHaveLength(2);expect(invoke.mock.calls[0][1]).toMatchObject({requestId:'rv6-stable-report',generation:'A',timeContext:params.timeContext});expect(invoke.mock.calls[1][1]).toEqual(invoke.mock.calls[0][1]);
});

it('rv7: strict recovery preserves its request while legacy start payload omits the flag',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();invoke.mockResolvedValue(wave6Ok({id:'session',status:'active'}));
 const legacy={scopeKind:'topic',topicId:'topic',mode:'flashcard',submode:'practice',resumeSessionId:'session'};
 await ipcCommands.startOrResumeSession(legacy);expect(invoke.mock.calls[0][1]).not.toHaveProperty('resumeOnly');
 const strict={...legacy,resumeOnly:true};const context={requestId:'rv7-refresh',generation:'A'};
 await ipcCommands.startOrResumeSession(strict,context);await ipcCommands.startOrResumeSession(strict,context);
 expect(invoke.mock.calls[1][1]).toMatchObject({resumeOnly:true,requestId:'rv7-refresh',generation:'A',resumeSessionId:'session'});expect(invoke.mock.calls[2][1]).toEqual(invoke.mock.calls[1][1]);
});

it('REG-B15 transition receipt cannot claim an unrelated generation change',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();
 invoke.mockResolvedValueOnce({status:'ok',database_generation_id:'B',previous_generation:'foreign',data_revision:1,data:'B'});
 const result=await invokeIpc('delete_all_knowledge');
 expect(result.status).toBe('error');expect(getDatabaseGenerationId()).toBe('A');
});
it('REG-B15 rejects a foreign receipt even when its destination is already current',async()=>{
 setDatabaseGenerationId('A');invoke.mockReset();let release!:(v:unknown)=>void;let started!:()=>void;const entered=new Promise<void>(r=>{started=r;});
 invoke.mockImplementationOnce(()=>{started();return new Promise(r=>{release=r;});});const task=invokeIpc('delete_all_knowledge');await entered;setDatabaseGenerationId('B');release({status:'ok',database_generation_id:'B',previous_generation:'foreign',data_revision:1,data:'B'});
 expect((await task).status).toBe('error');expect(getDatabaseGenerationId()).toBe('B');
});
