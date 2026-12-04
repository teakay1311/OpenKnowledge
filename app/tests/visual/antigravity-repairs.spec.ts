import { expect, test, type Page } from '@playwright/test';
import type { EntityNodeProjection, TopicProjection } from '../../src/lib/ipc/commands';

const definition = 'Tập hợp hữu hạn các bước để giải quyết một bài toán.';

function fixtureEntity(
  id: string,
  parent_id: string | null,
  kind: string,
  title: string,
  sort_order: number,
  template_id?: string,
  payload: Record<string, unknown> = {},
): EntityNodeProjection {
  return { id, parent_id, kind, title, sort_order, template_id, payload,
    completed: false, status: 'valid', current_revision_id: `${id}-revision` };
}

async function openTopic(page: Page, variant: 'default' | 'standalone' | 'last-long' | 'matching' | 'protected' | 'two-chapters' | 'compact' = 'default') {
  const slides = ['Slide dài', 'Slide giữa', 'Slide cuối'].map((title, index) =>
    fixtureEntity(`slide-${index}`, 'lesson', 'slide', title, index, 'S-T02', {
      title,
      definition: index === 0 ? 'Nội dung bài học có nhiều dòng. '.repeat(300) : 'Nội dung ngắn.',
      explanation: '',
    }),
  );
  const editor: TopicProjection = {
    id: 'postfix-topic', folder_id: 'folder', folder_name: 'Chưa phân loại', title: 'Chủ đề hồi quy',
    description: '', kind: 'structured', metadata_rev: 1, completed_lessons: 0, valid_lessons: 1,
    readiness: 'ready', open_issue_count: 0, sources: [], issues: [],
    entities: [
      fixtureEntity('chapter', null, 'chapter', 'Chương A', 0),
      fixtureEntity('lesson', 'chapter', 'lesson', 'Bài A', 0),
      ...slides,
      fixtureEntity('card', 'lesson', 'flashcard', 'Thuật toán', 0, 'F-T02', {
        template_id: 'F-T02', term: 'Thuật toán', definition,
      }),
      fixtureEntity('question', 'lesson', 'question', 'Bài điền từ', 0, 'Q-T04', {
        template_id: 'Q-T04', text: 'Điền {{blank:q}}', blanks: [{ id: 'q', accepted_answers: ['đáp án'] }],
      }),
      fixtureEntity('game', 'lesson', 'game_content', 'Vòng liên kết', 0, 'G-T04', {
        template_id: 'G-T04', cloze_ref: 'question',
      }),
    ],
  };
  if (variant === 'matching') {
    const game = editor.entities.find(entity => entity.id === 'game')!;
    game.template_id = 'G-T01';game.payload = {template_id:'G-T01',pairs:[{id:'a',left:'Alpha',right:'First'},{id:'b',left:'Beta',right:'Second'}]};
  }
  if (variant === 'two-chapters') {
    editor.entities.find(entity => entity.id === 'lesson')!.completed = true;
    const summary = fixtureEntity('summary-a','chapter','summary','Tổng kết A',99,'S-T08',{title:'Tổng kết A',key_points:['A']});
    summary.completed = true;
    editor.entities.push(summary,
      fixtureEntity('chapter-b',null,'chapter','Chương B',1),
      fixtureEntity('lesson-b','chapter-b','lesson','Bài B',0),
      fixtureEntity('slide-b','lesson-b','slide','Nội dung chương B',0,'S-T02',{title:'Nội dung chương B',definition:'B',explanation:''}));
  }
  if (variant === 'protected') editor.sources=[{id:'protected-source',filename:'Protected.pdf',format:'pdf',byte_length:100,page_count:1,is_missing:false}];
  if (variant === 'standalone') {
    editor.kind = 'standalone_practice'; editor.valid_lessons = 0;
    editor.entities = editor.entities.filter(entity => ['flashcard','question','game_content'].includes(entity.kind));
  }
  if (variant === 'last-long') {
    editor.entities = editor.entities.filter(entity => entity.kind !== 'slide' || entity.id === 'slide-2');
    editor.entities.find(entity => entity.id === 'slide-2')!.payload.definition = 'Nội dung dài cần đọc. '.repeat(300);
  }
  await page.addInitScript(({ topic, compact }) => {
    // The public projection has the same locked-answer fields as the Rust detail.
    const publicTopic = structuredClone(topic);
    delete publicTopic.entities.find((entity) => entity.id === 'card')?.payload.definition;
    const otherTopicId = 'compact-topic';
    const otherTopic = { ...structuredClone(publicTopic), id: otherTopicId, title: 'Chủ đề chi tiết' };
    let remainingFailures = 1;
    const calls: Array<[string, Record<string, unknown>]> = [];
    const callbacks:Record<number,(event:unknown)=>void>={};
    const listeners:Record<string,number>={};let callbackId=0;
    Object.assign(window, {
      postfixCallbacks:callbacks, postfixListeners:listeners,
      postfixFixture:{publicTopic,editor:topic},
      postfixCalls: calls,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: (callback:(event:unknown)=>void) => { callbacks[++callbackId]=callback;return callbackId; },
        invoke: async (command: string, args: Record<string, unknown> = {}) => {
          if (command==='plugin:event|listen') { listeners[String(args.event)]=Number(args.handler);return 1; }
          if (command.startsWith('plugin:')) return 1;
          calls.push([command, args]);
          if (command === 'publish_content_revision') {
            const target = topic.entities.find((entity) => entity.id === args.entityId);
            if (target) target.payload = args.payload as Record<string, unknown>;
          }
          if (compact && command === 'get_topic_detail' && args.topicId === otherTopicId && remainingFailures > 0) {
            remainingFailures--;
            return { status: 'error', error: { code: 'READ_FAILED', message_key: 'READ_FAILED', retryable: true } };
          }
          const values: Record<string, unknown> = {
            bootstrap_app: { database_generation_id: 'fixture', data_revision: 1, data_dir: '/fixture' },
            get_settings_snapshot: { values: {}, data_revision: 1 },
            get_library_snapshot: compact
              ? [publicTopic, { ...otherTopic, catalogue_only: true, entities: [] }]
              : [publicTopic],
            get_topic_detail: args.topicId === otherTopicId ? otherTopic : args.forEditor === true ? topic : publicTopic,
            get_dashboard_snapshot: {active_topic_count:1,valid_lessons:topic.valid_lessons,completed_lessons:0,progress_percent:0,due_count:0,due_topic_count:0,reviewed_today_unique:0,daily_review:{action:'none',waiting_only:false},resume:{action:'start_lesson',topic_id:topic.id},recent_topics:[publicTopic],new_topics:[],chapter_flashcard_review:{}},
            get_task_snapshot: [],
            get_search_page: {items:[],next_cursor:null},
            list_folders: [],
            record_topic_access: true,
            load_content_draft: null,
            load_content_editor_draft: null,
            validate_editor_source_selection: null,
            save_content_draft: 'fixture-draft',
            publish_content_revision: true,
            complete_lesson: true,
            start_or_resume_session: {id:'standalone-session',session_key:'topic:postfix-topic:all:flashcard:practice',scope_kind:'topic',topic_id:topic.id,chapter_id:null,mode:'flashcard',submode:'practice',game_type:null,status:'active',session_version:1,lease_id:'lease',cursor_index:0,planned_count:1,active_duration_ms:0,items:[{id:'occurrence',ordinal:0,entity_id:'card',revision_id:'card-revision',item_kind:'F-T02',phase:'front',assisted:false,skip_count:0,first_revealed:false,public_payload:{template_id:'F-T02',term:'Thuật toán'}}]},
          };
          return { status: 'ok', data: values[command], database_generation_id: 'fixture', data_revision: 1 };
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, { topic: editor, compact: variant === "compact" });
  await page.setViewportSize({ width: 1280, height: 650 });
  await page.goto('/index.html');
  await page.getByRole('button', { name: 'Thư viện', exact: true }).click();
  await page.getByRole('button', { name: variant === 'compact' ? /^Chủ đề chi tiết/ : /^Chủ đề hồi quy/ }).click();
}

async function callsFor(page: Page, command: string): Promise<Record<string, unknown>[]> {
  return page.evaluate((name) => {
    const { postfixCalls } = window as unknown as {
      postfixCalls: Array<[string, Record<string, unknown>]>;
    };
    return postfixCalls.filter(([command]) => command === name).map(([, args]) => args);
  }, command);
}

test('antigravity BUG09: Dashboard uses the resumed chapter in the learning heading',async({page})=>{
 await openTopic(page,'two-chapters');
 await page.evaluate(async()=>{const w=window as any,old=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await old(c,a);if(c==='get_dashboard_snapshot')res.data.resume={action:'resume_session',topic_id:'postfix-topic',session_id:'chapter-b-session',mode:'flashcard'};if(c==='start_or_resume_session')res.data={...res.data,id:'chapter-b-session',scope_kind:'chapter',chapter_id:'chapter-b'};return res;};const p='/src/lib/stores/app-state.svelte.ts';const{appStore}=await import(/* @vite-ignore */p);appStore.learningChapterIndex=0;await appStore.hydrateAll();});
 await page.getByRole('button',{name:'Tổng quan',exact:true}).click();await page.getByRole('button',{name:'Tiếp tục ôn →',exact:true}).click();
 await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
 const state=await page.evaluate(async()=>{const p='/src/lib/stores/app-state.svelte.ts';const{appStore}=await import(/* @vite-ignore */p);return{chapter:appStore.activeSession?.chapter_id,index:appStore.learningChapterIndex};});expect(state).toEqual({chapter:'chapter-b',index:1});await expect(page.getByRole('heading',{name:'Flashcard · Chương B',exact:true})).toBeVisible();
});
test('antigravity BUG30: Escape dismisses the menu before the source viewer',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await page.getByRole('button',{name:'Tùy chọn phiên học'}).click();await expect(page.getByRole('menu')).toBeVisible();
 await page.evaluate(async()=>{const p='/src/lib/stores/app-state.svelte.ts';const{appStore}=await import(/* @vite-ignore */p);appStore.openSourceDocument(null,'',1);});
 await expect(page.getByRole('complementary',{name:'Xem tài liệu nguồn',exact:true})).toBeVisible();await page.keyboard.press('Escape');await expect(page.getByRole('complementary',{name:'Xem tài liệu nguồn',exact:true})).toBeVisible();await expect(page.getByRole('menu')).toHaveCount(0);
});
test('antigravity BUG32: does not offer Open External in an unlinked native source viewer',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(async()=>{const p='/src/lib/stores/app-state.svelte.ts';const{appStore}=await import(/* @vite-ignore */p);appStore.openSourceDocument(null,'',1);});
 await expect(page.getByRole('complementary',{name:'Xem tài liệu nguồn',exact:true})).toBeVisible();await expect(page.getByRole('button',{name:'Mở ngoài',exact:true})).toHaveCount(0);expect(await callsFor(page,'open_source_external')).toHaveLength(0);
});
test('antigravity BUG29: lesson completion awaits a fresh chapter during hydration',async({page})=>{
  await openTopic(page);
  await page.evaluate(async () => {
    const w = window as any;
    const original = w.__TAURI_INTERNALS__.invoke;
    const topic = w.postfixFixture.publicTopic;
    topic.entities = topic.entities.filter((item: any) => item.kind !== 'slide' || item.id === 'slide-2');
    topic.entities.push({
      id: 'summary-a', parent_id: 'chapter', kind: 'summary', title: 'Tổng kết A', sort_order: 9,
      completed: false, status: 'valid', current_revision_id: 'summary-rev', template_id: 'S-T08',
      payload: { title: 'Tổng kết A', key_points: [{ id: 'point', text: 'Điểm cần ghi nhớ' }] },
    });
    let completed = false;
    let reads = 0;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: any) => {
      const res = await original(command, args);
      if (command === 'complete_lesson') completed = true;
      if (completed && command === 'get_topic_detail' && !args.forEditor) {
        res.data = structuredClone(topic);
        res.data.entities.find((item: any) => item.id === 'lesson').completed = true;
        if (++reads === 1) return new Promise(resolve => { w.releaseDetail = () => resolve(res); });
      }
      if (completed && command === 'get_library_snapshot') {
        return new Promise(resolve => { w.releaseLibrary = () => resolve(res); });
      }
      return res;
    };
    const storePath = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ storePath);
    await appStore.refreshTopicDetail('postfix-topic');
  });
  await page.getByRole('button', { name: /Học tiếp/ }).click();
  await page.getByRole('button', { name: 'Hoàn thành bài', exact: true }).click();
  await expect.poll(() => page.evaluate(() => Boolean((window as any).releaseDetail))).toBe(true);
  await page.evaluate(async () => {
    const storePath = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ storePath);
    void appStore.hydrateAll();
  });
  await expect.poll(() => page.evaluate(() => Boolean((window as any).releaseLibrary))).toBe(true);
  await page.evaluate(() => (window as any).releaseDetail());
  await page.evaluate(() => (window as any).releaseLibrary());
  await expect(page.getByRole('heading', { name: 'Tổng kết A', exact: true })).toBeVisible();
  expect(await callsFor(page, 'complete_lesson')).toHaveLength(1);
});
test('antigravity BUG06: skipped QA commits assistance before displaying its source',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(async()=>{const w=window as any,old=w.__TAURI_INTERNALS__.invoke;
 w.postfixFixture.publicTopic.sources=[{id:'source-ag',filename:'source.md',format:'markdown',byte_length:100,page_count:1,is_missing:false}];
 w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await old(c,a);if(c==='start_or_resume_session')res.data={...res.data,mode:'qa',items:[{...res.data.items[0],entity_id:'question',item_kind:'Q-T04',phase:'skipped',skip_count:1,public_payload:{template_id:'Q-T04',text:'Điền {{blank:q}}',blanks:[{id:'q'}]}},{...res.data.items[0],id:'next',ordinal:1,entity_id:'question',item_kind:'Q-T04',phase:'front',public_payload:{template_id:'Q-T04',text:'Điền {{blank:q}}',blanks:[{id:'q'}]}}]};if(c==='mark_item_assisted')return new Promise(resolve => { w.releaseMark=()=>resolve({...res,data:true}); });if(c==='render_source_page')res.data={source_version_id:'source-ag',filename:'source.md',format:'markdown',page:1,page_count:1,is_missing:false,text_content:'Nguồn có đáp án kiểm chứng AG06'};return res;};const p='/src/lib/stores/app-state.svelte.ts';const{appStore}=await import(/* @vite-ignore */p);await appStore.refreshTopicDetail('postfix-topic');});
 await page.getByRole('tab',{name:'Q&A',exact:true}).click();await page.getByRole('button',{name:'Bắt đầu Q&A',exact:true}).click();await page.getByTestId('qa-session-view').waitFor();await page.getByRole('button',{name:'Tùy chọn phiên học'}).click();await page.getByRole('menuitem',{name:'Xem nguồn tham chiếu',exact:true}).click();await expect.poll(() => callsFor(page,'mark_item_assisted')).toHaveLength(1);
 await expect(page.getByText('Nguồn có đáp án kiểm chứng AG06',{exact:true})).toHaveCount(0);
 await page.evaluate(() => (window as any).releaseMark());
 await expect(page.getByText('Nguồn có đáp án kiểm chứng AG06',{exact:true})).toBeVisible();
});
test('antigravity BUG15: successful delete transition shows its own success toast',async({page})=>{
 await openTopic(page);await page.addInitScript(()=>{const w=window as any,old=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
 const res=await old(c,a);if(c==='get_model_catalog')res.data=[];if(c==='get_storage_snapshot')res.data={total_bytes:0,sources_bytes:0,models_bytes:0,database_bytes:0,cache_bytes:0};if(c==='get_delete_knowledge_impact')res.data={generation_id:'fixture',topics:1,chapters:0,lessons:0,flashcards:1,questions:0,required_confirmation:'XÓA'};
 if(c==='delete_all_knowledge'){w.agGeneration='after-delete';res.data='after-delete';res.previous_generation='fixture';}
 if(w.agGeneration){res.database_generation_id=w.agGeneration;if(c==='bootstrap_app')res.data.database_generation_id=w.agGeneration;}return res;};});
 await page.goto('/settings.html');await page.getByRole('button',{name:'Dữ liệu',exact:true}).click();await page.getByRole('button',{name:'Xóa toàn bộ kiến thức',exact:true}).click();const dialog=page.getByRole('dialog');await dialog.getByLabel('Nhập XÓA để xác nhận').fill('XÓA');await dialog.getByRole('button',{name:'Xóa dữ liệu',exact:true}).click();await expect.poll(()=>callsFor(page,'delete_all_knowledge')).toHaveLength(1);await expect(dialog).toHaveCount(0);
 const gen=await page.evaluate(async()=>{const p='/src/lib/ipc/client.ts';return(await import(/* @vite-ignore */p)).getDatabaseGenerationId();});expect(gen).toBe('after-delete');await expect(page.getByText('Đã xóa toàn bộ kiến thức và đặt lại không gian trống',{exact:true})).toBeVisible();
});

test('B05 Library Flashcard starts the scheduled queue for a standalone topic', async ({ page }) => {
  await openTopic(page, 'standalone');
  await page.getByRole('tab', { name: 'Flashcard', exact: true }).click();
  await page.getByRole('button', { name: 'Ôn Flashcard', exact: true }).click();
  await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
  expect(await callsFor(page, 'start_or_resume_session')).toMatchObject([
    { mode: 'flashcard', scopeKind: 'topic', submode: 'scheduled', chapterId: null },
  ]);
});

test('B11 opens, saves and publishes the reported summary without reinstating a delayed draft', async ({ page }) => {
  await openTopic(page, 'two-chapters');
  await page.evaluate(async () => {
    const w = window as any;
    const issue = { id: 'summary-issue', target_entity_id: 'summary-a', kind: 'lesson',
      reason_code: 'user_reported', title: 'Lỗi tổng kết A', detail: 'Kiểm tra lại', state: 'open' };
    for (const topic of [w.postfixFixture.publicTopic, w.postfixFixture.editor]) {
      topic.issues = [issue];
      topic.open_issue_count = 1;
      topic.entities.find((item: any) => item.id === 'summary-a').payload.key_points = [
        { id: 'summary-point', text: 'Điểm đã xuất bản', dependency_refs: ['ku-test'] },
      ];
    }
    const invoke = w.__TAURI_INTERNALS__.invoke;
    let delayed = true;
    w.__TAURI_INTERNALS__.invoke = async (name: string, args: Record<string, unknown>) => {
      const response = await invoke(name, args);
      if (name === 'load_content_editor_draft' && delayed) {
        delayed = false;
        return new Promise(resolve => {
          w.releaseSummaryDraft = () => resolve({
            ...response,
            data: { payload: { template_id: 'S-T08', title: 'Nháp cũ', key_points: [{ id: 'old', text: 'Nháp đến muộn' }] }, source_refs: [] },
          });
        });
      }
      if (name === 'publish_content_revision') {
        for (const dto of [w.postfixFixture.publicTopic, w.postfixFixture.editor]) {
          const summary = dto.entities.find((item: any) => item.id === args.entityId);
          summary.payload = args.payload;
          summary.current_revision_id = 'summary-applied';
        }
      }
      return response;
    };
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    await appStore.refreshTopicDetail('postfix-topic');
    appStore.reviewPanelOpen = true;
  });
  await page.getByRole('complementary', { name: 'Phần cần kiểm tra' }).getByRole('button', { name: 'Mở', exact: true }).click();
  const body = page.getByRole('textbox', { name: 'Nội dung / Markdown' });
  await expect(body).toHaveValue(/Điểm đã xuất bản/);
  await expect.poll(() => callsFor(page, 'load_content_editor_draft')).toMatchObject([
    { entityId: 'summary-a', expectedRevisionId: 'summary-a-revision' },
  ]);
  await body.fill('- Điểm đã xuất bản\n- Ý vừa soạn');
  await page.getByRole('button', { name: 'Lưu nháp', exact: true }).click();
  const savedToast = page.getByRole('status').filter({ hasText: 'Đã lưu bản nháp bài học' });
  await expect(savedToast).toBeVisible();
  await savedToast.getByRole('button', { name: 'Đóng thông báo' }).click();
  await expect.poll(() => callsFor(page, 'save_content_draft')).toMatchObject([
    { entityId: 'summary-a', expectedRevisionId: 'summary-a-revision', payload: {
      template_id: 'S-T08',
      key_points: [
        { id: 'summary-point', text: 'Điểm đã xuất bản', dependency_refs: ['ku-test'] },
        { text: 'Ý vừa soạn' },
      ],
    } },
  ]);
  await page.evaluate(async () => {
    (window as any).releaseSummaryDraft();
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
  await expect(body).toHaveValue('- Điểm đã xuất bản\n- Ý vừa soạn');

  await page.getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
  await expect.poll(() => callsFor(page, 'publish_content_revision')).toMatchObject([
    { entityId: 'summary-a', expectedRevisionId: 'summary-a-revision', payload: {
      key_points: [
        { id: 'summary-point', text: 'Điểm đã xuất bản', dependency_refs: ['ku-test'] },
        { text: 'Ý vừa soạn' },
      ],
    } },
  ]);
  await expect(body).toHaveCount(0);
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.reviewPanelOpen = true;
  });
  await page.getByRole('complementary', { name: 'Phần cần kiểm tra' }).getByRole('button', { name: 'Mở', exact: true }).click();
  await expect(body).toHaveValue('- Điểm đã xuất bản\n- Ý vừa soạn');
});


const summaryBody = (page: Page) => page.getByRole('textbox', { name: 'Nội dung / Markdown', includeHidden: true });
const saveDraft = (page: Page) => page.getByRole('button', { name: 'Lưu nháp', exact: true });
const applyDraft = (page: Page) => page.getByRole('button', { name: 'Lưu áp dụng', exact: true });

async function openDraftRegressionSummary(page: Page, failWrite = 0) {
  await openTopic(page, 'two-chapters');
  await page.evaluate(async (failWrite) => {
    const w = window as any;
    const issue = { id: 'summary-issue', target_entity_id: 'summary-a', kind: 'lesson',
      reason_code: 'user_reported', title: 'Lỗi tổng kết A', detail: 'Kiểm tra lại', state: 'open' };
    for (const topic of [w.postfixFixture.publicTopic, w.postfixFixture.editor]) {
      topic.issues = [issue];
      topic.open_issue_count = 1;
      topic.entities.find((item: any) => item.id === 'summary-a').payload.key_points = [
        { id: 'summary-point', text: 'Đã công bố', dependency_refs: ['ku-test'] },
      ];
    }
    const invoke = w.__TAURI_INTERNALS__.invoke;
    const state: {
      holdRead: boolean;
      releaseRead: (() => void) | null;
      holdWrite: boolean;
      releaseWrite: (() => void) | null;
      drafts: unknown[];
      stored: unknown;
    } = w.draftRegression = {
      holdRead: false, releaseRead: null, holdWrite: false, releaseWrite: null,
      drafts: [], stored: null,
    };
    w.__TAURI_INTERNALS__.invoke = async (name: string, args: Record<string, unknown>) => {
      if (name === 'get_topic_detail' && args.forEditor && state.holdRead) {
        state.holdRead = false;
        await new Promise<void>(resolve => { state.releaseRead = resolve; });
      }
      if (name === 'save_content_draft') {
        state.drafts.push(args.payload);
        if (state.holdWrite) {
          state.holdWrite = false;
          await new Promise<void>(resolve => { state.releaseWrite = resolve; });
        }
        if (state.drafts.length === failWrite) {
          throw { code: 'COMMIT_FAILED', message_key: 'COMMIT_FAILED', retryable: true };
        }
        state.stored = args.payload;
      }
      if (name === 'publish_content_revision') {
        if (w.failSummaryPublish) throw { code: 'COMMIT_FAILED', message_key: 'COMMIT_FAILED', retryable: true };
        state.stored = null;
        for (const topic of [w.postfixFixture.publicTopic, w.postfixFixture.editor]) {
          const summary = topic.entities.find((item: any) => item.id === args.entityId);
          summary.payload = args.payload;
          summary.current_revision_id = 'summary-applied';
        }
      }
      const response = await invoke(name, args);
      return name === 'load_content_editor_draft' ? { ...response, data: state.stored ? { payload: state.stored, source_refs: [] } : null } : response;
    };
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    await appStore.refreshTopicDetail('postfix-topic');
  }, failWrite);
  await reopenDraftRegressionSummary(page);
}

async function reopenDraftRegressionSummary(page: Page) {
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.reviewPanelOpen = true;
  });
  await page.getByRole('complementary', { name: 'Phần cần kiểm tra' }).getByRole('button', { name: 'Mở', exact: true }).click();
  await expect(summaryBody(page)).toBeVisible();
}

async function holdFirstDraftRead(page: Page) {
  await page.evaluate(() => { (window as any).draftRegression.holdRead = true; });
  await summaryBody(page).fill('- Đã công bố\n- Nháp 1');
  await saveDraft(page).click();
  await expect.poll(() => page.evaluate(() => Boolean((window as any).draftRegression.releaseRead))).toBe(true);
}

async function releaseDraftRead(page: Page) {
  await page.evaluate(() => (window as any).draftRegression.releaseRead());
}

test('native Save Draft reports an unopened lesson without writing a draft', async ({ page }) => {
  await openTopic(page);
  await page.evaluate(() => {
    const runtime = window as any;
    runtime.postfixCallbacks[runtime.postfixListeners['knowledge://menu-action']]({ payload: 'file.save' });
  });
  await expect(page.getByText('Không có bài nào đang mở để lưu bản nháp.', { exact: true })).toBeVisible();
  expect(await callsFor(page, 'save_content_draft')).toHaveLength(0);
});

for (const failWrite of [0, 1, 2]) {
  test(`REG-DRAFT-ORDER keeps the latest confirmed draft (failed write ${failWrite})`, async ({ page }) => {
    await openDraftRegressionSummary(page, failWrite);
    await holdFirstDraftRead(page);
    await summaryBody(page).fill('- Đã công bố\n- Nháp 2');
    await page.evaluate(async () => {
      const runtime = window as any;
      runtime.postfixCallbacks[runtime.postfixListeners['knowledge://menu-action']]({ payload: 'file.save' });
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    });
    if (failWrite !== 2) await summaryBody(page).fill('- Đã công bố\n- Chưa lưu');
    await releaseDraftRead(page);

    await expect.poll(() => page.evaluate(() => (window as any).draftRegression.drafts.map(
      (payload: any) => payload.key_points.at(-1).text,
    ))).toEqual(['Nháp 1', 'Nháp 2']);
    if (failWrite === 2) {
      await expect(page.getByRole('alert')).toBeVisible();
      await expect(summaryBody(page)).toHaveValue(/Nháp 2/);
      expect(await page.evaluate(() => (window as any).draftRegression.stored.key_points.at(-1).text)).toBe('Nháp 1');
      await page.getByRole('button', { name: /Quay lại/ }).click();
      await page.getByRole('dialog').getByRole('button', { name: 'Ở lại', exact: true }).click();
      await saveDraft(page).click();
      await expect.poll(() => page.evaluate(() => (window as any).draftRegression.stored.key_points.at(-1).text)).toBe('Nháp 2');
    }
    const writes = await callsFor(page, 'save_content_draft');
    expect(writes.map(write => write.expectedRevisionId)).toEqual(writes.map(() => 'summary-a-revision'));
    await page.getByRole('button', { name: /Quay lại/ }).click();
    if (failWrite !== 2) {
      await expect(page.getByRole('dialog')).toBeVisible();
      await page.getByRole('dialog').getByRole('button', { name: 'Bỏ', exact: true }).click();
    }
    await reopenDraftRegressionSummary(page);
    await expect(summaryBody(page)).toHaveValue('- Đã công bố\n- Nháp 2');
  });
}

test('REG-DRAFT-ORDER reopening waits for an in-flight write and skips retired queued saves', async ({ page }) => {
  await openDraftRegressionSummary(page);
  await page.evaluate(() => { (window as any).draftRegression.holdWrite = true; });
  await summaryBody(page).fill('- Đã công bố\n- Đã gửi lưu');
  await saveDraft(page).click();
  await expect.poll(() => page.evaluate(() => Boolean((window as any).draftRegression.releaseWrite))).toBe(true);
  await summaryBody(page).fill('- Đã công bố\n- Bản bỏ');
  await saveDraft(page).click();
  await page.getByRole('button', { name: /Quay lại/ }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Bỏ', exact: true }).click();
  await reopenDraftRegressionSummary(page);
  await expect(summaryBody(page)).toHaveValue('- Đã công bố');
  expect(await callsFor(page, 'load_content_editor_draft')).toHaveLength(1);
  await page.evaluate(() => (window as any).draftRegression.releaseWrite());
  await expect(summaryBody(page)).toHaveValue('- Đã công bố\n- Đã gửi lưu');
  expect(await callsFor(page, 'save_content_draft')).toHaveLength(1);
  await expect(page.getByText('Đã lưu bản nháp bài học', { exact: true })).toHaveCount(0);
});

test('REG-DRAFT-ORDER reopening skips a retired read that never reached IPC write', async ({ page }) => {
  await openDraftRegressionSummary(page);
  await holdFirstDraftRead(page);
  await page.getByRole('button', { name: /Quay lại/ }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Bỏ', exact: true }).click();
  await reopenDraftRegressionSummary(page);
  await expect.poll(() => callsFor(page, 'load_content_editor_draft')).toHaveLength(2);
  await summaryBody(page).fill('- Đã công bố\n- Nháp phiên mới');
  await saveDraft(page).click();
  await expect.poll(() => callsFor(page, 'save_content_draft')).toHaveLength(1);
  await releaseDraftRead(page);
  await expect(summaryBody(page)).toHaveValue('- Đã công bố\n- Nháp phiên mới');
  expect(await callsFor(page, 'save_content_draft')).toHaveLength(1);
});

test('REG-DRAFT-ORDER restoring data retires old writes without blocking the new editor', async ({ page }) => {
  await openDraftRegressionSummary(page);
  await holdFirstDraftRead(page);
  await summaryBody(page).fill('- Đã công bố\n- Bản cũ đang chờ');
  await saveDraft(page).click();
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: Record<string, unknown>) => {
      const response = await invoke(command, args);
      response.database_generation_id = 'restored';
      if (command === 'bootstrap_app') response.data.database_generation_id = 'restored';
      return response;
    };
    w.postfixCallbacks[w.postfixListeners['knowledge://domain-event']]({
      payload: { event_id: 'restored-draft', event_type: 'data.restored', database_generation_id: 'restored',
        data_revision: 0, sequence: 0, payload: { previous_generation: 'fixture' } },
    });
  });
  await expect(summaryBody(page)).toHaveCount(0);
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    await appStore.openTopicDetail('postfix-topic');
  });
  await reopenDraftRegressionSummary(page);
  await summaryBody(page).fill('- Đã công bố\n- Nháp sau khôi phục');
  await saveDraft(page).click();
  await expect.poll(() => callsFor(page, 'save_content_draft')).toMatchObject([{ generation: 'restored' }]);
  await releaseDraftRead(page);
  await expect(summaryBody(page)).toHaveValue('- Đã công bố\n- Nháp sau khôi phục');
  expect(await callsFor(page, 'save_content_draft')).toHaveLength(1);
});

for (const publish of [false, true]) {
  test(`REG-DRAFT-ORDER ${publish ? 'publish' : 'save and leave'} waits for an earlier save and stays open on failure`, async ({ page }) => {
    await openDraftRegressionSummary(page, publish ? 0 : 2);
    await holdFirstDraftRead(page);
    await summaryBody(page).fill('- Đã công bố\n- Bản xác nhận');
    if (publish) {
      await page.evaluate(() => { (window as any).failSummaryPublish = true; });
      await applyDraft(page).click();
    } else {
      await page.getByRole('button', { name: /Quay lại/ }).click();
    }
    const confirm = page.getByRole('dialog').getByRole('button', {
      name: publish ? 'Lưu áp dụng' : 'Lưu nháp và thoát', exact: true,
    });
    await confirm.click();
    await expect(confirm).toBeDisabled();
    expect(await callsFor(page, 'save_content_draft')).toHaveLength(0);
    expect(await callsFor(page, 'publish_content_revision')).toHaveLength(0);
    await releaseDraftRead(page);
    await expect(page.getByRole('alert')).toBeVisible();
    await expect(summaryBody(page)).toHaveValue(/Bản xác nhận/);
    expect(await page.evaluate(() => (window as any).draftRegression.stored.key_points.at(-1).text)).toBe('Nháp 1');

    if (publish) await page.evaluate(() => { (window as any).failSummaryPublish = false; });
    await confirm.click();
    await expect(summaryBody(page)).toHaveCount(0);
    const writes = await callsFor(page, publish ? 'publish_content_revision' : 'save_content_draft');
    expect(writes.at(-1)).toMatchObject({
      expectedRevisionId: 'summary-a-revision',
      payload: { key_points: [
        { id: 'summary-point', text: 'Đã công bố', dependency_refs: ['ku-test'] },
        { text: 'Bản xác nhận' },
      ] },
    });
    if (publish) expect(await page.evaluate(() => (window as any).draftRegression.stored)).toBeNull();
    await reopenDraftRegressionSummary(page);
    await expect(summaryBody(page)).toHaveValue('- Đã công bố\n- Bản xác nhận');
  });
}

for (const width of [1280, 760]) {
  test(`REG-TOAST lets Apply receive a real click under two notifications at width ${width}`, async ({ page }) => {
    await openDraftRegressionSummary(page);
    await page.setViewportSize({ width, height: width === 1280 ? 650 : 520 });
    await summaryBody(page).fill('- Đã công bố\n- Bản mới');
    await saveDraft(page).click();
    const toast = page.getByRole('status').filter({ hasText: 'Đã lưu bản nháp bài học' });
    await expect(toast).toBeVisible();
    await page.evaluate(async () => {
      const path = '/src/lib/stores/toast.svelte.ts';
      const { toastStore } = await import(/* @vite-ignore */ path);
      toastStore.push({ title: 'Có thể hoàn tác', variant: 'info', actionLabel: 'Hoàn tác',
        onAction: () => { document.body.dataset.toastAction = 'worked'; } });
    });
    const action = page.getByRole('button', { name: 'Hoàn tác', exact: true });
    await expect(action).toBeVisible();
    const overlap = await applyDraft(page).evaluate(button => {
      const target = button.getBoundingClientRect();
      return Array.from(document.querySelectorAll('.k-toast-host button')).some(control => {
        const rect = control.getBoundingClientRect();
        return rect.left < target.right && rect.right > target.left && rect.top < target.bottom && rect.bottom > target.top;
      });
    });
    expect(overlap).toBe(false);
    await applyDraft(page).click({ timeout: 1200 });
    await expect(page.getByRole('dialog')).toBeVisible();
    await expect(toast).toBeVisible();
    await page.getByRole('dialog').getByRole('button', { name: 'Hủy', exact: true }).click();
    await action.click();
    await expect(page.locator('body')).toHaveAttribute('data-toast-action', 'worked');
    await page.locator('.k-toast').filter({ has: action }).getByRole('button', { name: 'Đóng thông báo' }).click();
    await expect(action).toHaveCount(0);
  });
}

test('REG-TOAST combines mouse hover with keyboard focus before resuming the timer', async ({ page }) => {
  await openDraftRegressionSummary(page);
  await page.clock.install();
  await page.evaluate(async () => {
    const path = '/src/lib/stores/toast.svelte.ts';
    const { toastStore } = await import(/* @vite-ignore */ path);
    toastStore.push({ title: 'Kiểm tra thời lượng', variant: 'success', actionLabel: 'Thao tác',
      onAction: () => { document.body.dataset.toastAction = 'worked'; } });
  });
  const toast = page.getByRole('status').filter({ hasText: 'Kiểm tra thời lượng' });
  const action = toast.getByRole('button', { name: 'Thao tác', exact: true });
  const title = await toast.getByText('Kiểm tra thời lượng', { exact: true }).boundingBox();
  expect(title).not.toBeNull();
  await page.mouse.move(title!.x + title!.width / 2, title!.y + title!.height / 2);
  await page.clock.fastForward(3100);
  await expect(toast).toBeVisible();
  await action.focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('body')).toHaveAttribute('data-toast-action', 'worked');
  await page.mouse.move(0, 0);
  await page.clock.fastForward(3100);
  await expect(toast).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(toast.getByRole('button', { name: 'Đóng thông báo' })).toBeFocused();
  await summaryBody(page).focus();
  await page.clock.fastForward(3100);
  await expect(toast).toHaveCount(0);
});

test('B16 last Flashcard skip displays a partial committed result', async ({ page }) => {
  await openTopic(page, 'standalone');
  await page.evaluate(() => {
    const w = window as any;
    const original = w.__TAURI_INTERNALS__.invoke;
    let session: any;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: any) => {
      const res = await original(command, args);
      if (command === 'start_or_resume_session') session = res.data;
      if (command === 'skip_session_item') res.data = { ...session, status: 'completed_partial',
        items: session.items.map((item: any) => ({ ...item, phase: 'skipped' })),
        result_summary: { planned_count: 1, processed_count: 0, skipped_count: 1, completed_full: false },
      };
      return res;
    };
  });
  await page.getByRole('button', { name: /Học tiếp/ }).click();
  await page.getByRole('button', { name: 'Bỏ qua', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Kết quả phần đã học' })).toBeVisible();
  expect(await callsFor(page, 'finish_or_pause_session')).toHaveLength(0);
});

test('B10/B17 Flashcard details filter unique Again/Hard cards without starting another session', async ({ page }) => {
  await openTopic(page, 'standalone');
  await page.evaluate(() => {
    const w = window as any;
    const original = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: any) => {
      const res = await original(command, args);
      if (command === 'start_or_resume_session') {
        const base = res.data.items[0];
        res.data = { ...res.data, status: 'completed_full', planned_count: 3, items: [
          { ...base, phase: 'resolved', latest_outcome: 'again' },
          { ...base, id: 'repeat', ordinal: 1, phase: 'resolved', latest_outcome: 'good' },
          { ...base, id: 'hard', entity_id: 'hard-card', ordinal: 2, phase: 'resolved', latest_outcome: 'hard',
            public_payload: { template_id: 'F-T02', term: 'Thẻ cần ôn' } },
          { ...base, id: 'practice', entity_id: 'practice-card', ordinal: 3, phase: 'resolved', latest_outcome: 'assisted',
            assisted: true, public_payload: { template_id: 'F-T02', term: 'Thẻ trợ giúp' } },
        ], result_summary: { planned_count: 3, processed_count: 3, can_undo_last: false, completed_full: true,
          flashcard_counts: { graded_unique: 2, good_easy: 1, again_hard: 1, practiced_unique: 1 } } };
      }
      return res;
    };
  });
  await page.getByRole('button', { name: /Học tiếp/ }).click();
  const result = page.getByTestId('result-session-view');
  await expect(result.locator('.res-stat').filter({ hasText: 'Thẻ đã đánh giá' })).toHaveText(/2/);
  await expect(result.locator('.res-stat').filter({ hasText: 'Thẻ đã luyện' })).toHaveText(/1/);
  await result.getByRole('button', { name: 'Xem thẻ cần luyện thêm' }).click();
  const details = page.getByTestId('result-detail-panel');
  await expect(details.getByText('Thẻ cần ôn')).toBeVisible();
  await expect(details.getByText('Thuật toán')).toHaveCount(0);
  await expect(details.getByText('Thẻ trợ giúp')).toHaveCount(0);
  await details.getByRole('button', { name: 'Tất cả', exact: true }).click();
  await expect(details.getByText('Thuật toán')).toHaveCount(1);
  expect(await callsFor(page, 'start_or_resume_session')).toHaveLength(1);
});

test('B19 preserves an unsent answer when jumping away and back', async ({ page }) => {
  await openTopic(page, 'standalone');
  await page.evaluate(() => {
    const w = window as any;
    const original = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: any) => {
      const res = await original(command, args);
      if (command === 'start_or_resume_session') {
        const base = res.data.items[0];
        res.data = { ...res.data, mode: 'qa', planned_count: 2,
          items: ['Câu tự luận thứ nhất', 'Câu tự luận thứ hai'].map((question, index) => ({
            ...base, id: `answer-${index}`, item_kind: 'Q-T03', ordinal: index, phase: 'front',
            public_payload: { template_id: 'Q-T03', question },
          })),
        };
      }
      return res;
    };
  });
  await page.getByRole('tab', { name: 'Q&A', exact: true }).click();
  await page.getByRole('button', { name: 'Bắt đầu Q&A', exact: true }).click();
  const answer = page.getByRole('textbox', { name: 'Câu trả lời của bạn' });
  await answer.fill('Nội dung đang viết');
  await expect(page.getByRole('button', { name: 'Câu trước' })).toBeDisabled();
  await page.getByRole('button', { name: 'Mở danh sách câu hỏi' }).click();
  await page.getByRole('button', { name: /^Câu 2:/ }).click();
  await expect(answer).toBeEmpty();
  await page.getByRole('button', { name: 'Câu trước' }).click();
  await expect(answer).toHaveValue('Nội dung đang viết');
});

test('P03 zooms text locally while rerendering a PDF page', async ({ page }) => {
  await openTopic(page);
  await page.evaluate(async () => {
    const w = window as any;
    const original = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: any) => {
      const res = await original(command, args);
      if (command === 'render_source_page') {
        res.data = { source_version_id: args.sourceVersionId, filename: args.sourceVersionId,
          format: args.sourceVersionId.endsWith('.pdf') ? 'pdf' : 'markdown', page: args.page,
          total_pages: 2, is_missing: false, text_content: `Trang kiểm tra ${args.sourceVersionId}` };
      }
      return res;
    };
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.openSourceDocument('source.md', 'source.md', 1);
  });
  await expect(page.getByText('Trang kiểm tra source.md', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Phóng to', exact: true }).click();
  await expect(page.locator('pre.sv__doc-pre')).toHaveCSS('font-size', '15px');
  expect(await callsFor(page, 'render_source_page')).toHaveLength(1);
  await page.getByRole('button', { name: 'Trang sau', exact: true }).click();
  await expect.poll(() => callsFor(page, 'render_source_page')).toHaveLength(2);
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.openSourceDocument('source.pdf', 'source.pdf', 1);
  });
  await expect(page.getByText('Trang kiểm tra source.pdf', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Phóng to', exact: true }).click();
  await expect.poll(async () => (await callsFor(page, 'render_source_page')).at(-1)).toMatchObject({
    sourceVersionId: 'source.pdf', page: 1, scalePercent: 110,
  });
});

for (const route of ['publish', 'draft', 'shortcut', 'leave'] as const) {
  test(`REG-B11 a dirty summary never adopts a later revision when saving via ${route}`, async ({ page }) => {
    await openTopic(page, 'two-chapters');
    await page.evaluate(async () => {
      const w = window as any;
      const issue = { id: 'summary-issue', target_entity_id: 'summary-a', kind: 'lesson',
        reason_code: 'user_reported', title: 'Lỗi tổng kết A', detail: 'Kiểm tra lại', state: 'open' };
      for (const dto of [w.postfixFixture.publicTopic, w.postfixFixture.editor]) {
        dto.issues = [issue];
        dto.open_issue_count = 1;
        const summary = dto.entities.find((item: any) => item.id === 'summary-a');
        summary.payload.key_points = [{ id: 'point', text: 'Bản ban đầu', dependency_refs: [] }];
      }
      const path = '/src/lib/stores/app-state.svelte.ts';
      const { appStore } = await import(/* @vite-ignore */ path);
      await appStore.refreshTopicDetail('postfix-topic');
      appStore.reviewPanelOpen = true;
    });
    await page.getByRole('complementary', { name: 'Phần cần kiểm tra' }).getByRole('button', { name: 'Mở', exact: true }).click();
    const body = page.getByRole('textbox', { name: 'Nội dung / Markdown' });
    await expect(body).toHaveValue(/Bản ban đầu/);
    await body.fill('- Chỉnh từ bản ban đầu');
    const revision = await page.evaluate(async () => {
      const w = window as any;
      const next = 'summary-revision-committed-elsewhere';
      for (const dto of [w.postfixFixture.publicTopic, w.postfixFixture.editor]) {
        const summary = dto.entities.find((item: any) => item.id === 'summary-a');
        summary.current_revision_id = next;
        summary.payload.key_points = [{ id: 'point', text: 'Bản mới đã công bố', dependency_refs: [] }];
      }
      const path = '/src/lib/stores/app-state.svelte.ts';
      const { appStore } = await import(/* @vite-ignore */ path);
      await appStore.refreshTopicDetail('postfix-topic');
      return appStore.selectedTopic?.chapters[0]?.summaryRevisionId;
    });
    expect(revision).toBe('summary-revision-committed-elsewhere');
    await expect(body).toHaveValue('- Chỉnh từ bản ban đầu');
    if (route === 'publish') {
      await page.getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
      await page.getByRole('dialog').getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
    } else if (route === 'leave') {
      await page.getByRole('button', { name: /Quay lại/ }).click();
      await page.getByRole('dialog').getByRole('button', { name: 'Lưu nháp và thoát' }).click();
    } else if (route === 'shortcut') {
      await page.evaluate(() => {
        const runtime = window as any;
        runtime.postfixCallbacks[runtime.postfixListeners['knowledge://menu-action']]({ payload: 'file.save' });
      });
    } else {
      await page.getByRole('button', { name: 'Lưu nháp', exact: true }).click();
    }
    await expect(page.getByRole('alert')).toContainText(/đã được cập nhật ở nơi khác/i);
    await expect(body).toHaveValue('- Chỉnh từ bản ban đầu');
    expect(await callsFor(page, 'publish_content_revision')).toEqual([]);
    expect(await callsFor(page, 'save_content_draft')).toEqual([]);
  });
}

for (const compact of [false, true]) {
  test(`REG-B04 an incomplete table stays editable in the ${compact ? 'compact' : 'desktop'} preview`, async ({ page }) => {
    const runtimeErrors: string[] = [];
    page.on('pageerror', err => runtimeErrors.push(err.message));
    await openTopic(page);
    await page.setViewportSize({ width: compact ? 800 : 1500, height: 900 });
    await page.evaluate(async()=>{
      const w=window as any;
      const tbl={id:'table',kind:'slide',parent_id:'lesson',sort_order:0,template_id:'S-T06',
        status:'valid',completed:false,title:'Bảng QA',current_revision_id:'table-revision',
        payload:{template_id:'S-T06',title:'Bảng QA',columns:['A','B'],rows:[['Dữ liệu A','Dữ liệu B']]}};
      const issue={id:'table-issue',kind:'lesson',target_entity_id:'table',reason_code:'user_reported',
        title:'Bảng cần kiểm tra',detail:'Sửa một dòng',state:'open'};
      for(const dto of [w.postfixFixture.editor,w.postfixFixture.publicTopic]){
        dto.entities.push(tbl);
        dto.issues=[issue];
        dto.open_issue_count=1;
      }
      const path='/src/lib/stores/app-state.svelte.ts';
      const {appStore}=await import(/* @vite-ignore */ path);
      await appStore.refreshTopicDetail('postfix-topic');
      appStore.reviewPanelOpen=true;
    });
    await page.getByRole('complementary', { name: 'Phần cần kiểm tra' }).getByRole('button', { name: 'Mở', exact: true }).click();
    const body=page.getByRole('textbox',{name:'Nội dung / Markdown'});
    await expect(body).toHaveValue(/Dữ liệu A \| Dữ liệu B/);
    if (!compact) await expect(page.getByRole('table')).toBeVisible();
    const incomplete = '| A | B |\n| --- | --- |\n| Dữ liệu A |';
    await body.fill(incomplete);
    await expect(body).toHaveValue(incomplete);
    if (compact) await page.getByRole('radio', { name: 'Xem trước', exact: true }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Bảng phải có số ô bằng số cột.' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Lưu nháp', exact: true })).toBeDisabled();
    await expect(page.getByRole('button', { name: 'Lưu áp dụng', exact: true })).toBeDisabled();
    expect(await callsFor(page, 'save_content_draft')).toEqual([]);
    expect(await callsFor(page, 'publish_content_revision')).toEqual([]);
    if (compact) await page.getByRole('radio', { name: 'Soạn', exact: true }).click();
    await body.fill('| A | B |\n| --- | --- |\n| Dữ liệu A | Đã sửa |');
    if (compact) await page.getByRole('radio', { name: 'Xem trước', exact: true }).click();
    await expect(page.getByRole('table')).toContainText('Đã sửa');
    await page.getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
    await expect.poll(() => callsFor(page, 'publish_content_revision')).toMatchObject([
      { entityId: 'table', expectedRevisionId: 'table-revision', payload: { rows: [['Dữ liệu A','Đã sửa']] } },
    ]);
    expect(runtimeErrors).toEqual([]);
  });
}

test('REG-B11 resolves a newly added slide when its first detail snapshot is delayed', async ({ page }) => {
  await openTopic(page);
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.libraryEditorLessonId = 'new-slide';
  });
  const body = page.getByRole('textbox', { name: 'Nội dung / Markdown' });
  await expect(body).toBeVisible();
  await page.evaluate(async () => {
    const runtime = window as any;
    for (const projection of [runtime.postfixFixture.editor, runtime.postfixFixture.publicTopic]) {
      projection.entities.push({
        id: 'new-slide', parent_id: 'lesson', kind: 'slide', template_id: 'S-T02',
        title: 'Slide mới', current_revision_id: 'new-slide-first', sort_order: 3,
        completed: false, status: 'valid', payload: { title: 'Slide mới', definition: 'Chi tiết tới sau' },
      });
    }
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    await appStore.refreshTopicDetail('postfix-topic');
  });
  await expect(body).toHaveValue('Chi tiết tới sau');
  await page.getByRole('button', { name: 'Lưu nháp', exact: true }).click();
  await expect.poll(() => callsFor(page, 'save_content_draft')).toMatchObject([
    { entityId: 'new-slide', expectedRevisionId: 'new-slide-first' },
  ]);
});

test('P2-09 compare, apply, then save draft in the same editor',async({page})=>{
 await openTopic(page,'two-chapters');
 await page.setViewportSize({ width: 840, height: 900 });
 await page.evaluate(async()=>{
   const w=window as any;
   for(const dto of [w.postfixFixture.publicTopic,w.postfixFixture.editor]){
     dto.issues=[{id:'qa-proposal',target_entity_id:'summary-a',topic_id:dto.id,kind:'proposal',reason_code:'reprocess_proposal',title:'Đề xuất thử',detail:'QA',state:'open',old_text:'Old',proposed_text:'New'}];
     dto.open_issue_count=1;
     dto.entities.find((e:any)=>e.id==='summary-a').payload.key_points=[{id:'point',text:'Bản ban đầu',dependency_refs:[]}];
   }
   const invoke=w.__TAURI_INTERNALS__.invoke;
   w.__TAURI_INTERNALS__.invoke=async(name:string,args:Record<string,unknown>)=>{
     const reply=await invoke(name,args);
     if(name==='resolve_review_issue'){
       for(const dto of [w.postfixFixture.publicTopic,w.postfixFixture.editor]){
         const summary=dto.entities.find((e:any)=>e.id==='summary-a');
         summary.current_revision_id='summary-after-apply';
         summary.payload.key_points=[{id:'point',text:'Bản vừa áp dụng',dependency_refs:[]}];
         dto.issues=[];dto.open_issue_count=0;
       }
       reply.data=true;
     }
     return reply;
   };
   const path='/src/lib/stores/app-state.svelte.ts';
   const {appStore}=await import(/* @vite-ignore */ path);
   await appStore.refreshTopicDetail('postfix-topic');
   appStore.libraryEditorLessonId='summary-a';
 });
 const input=page.getByRole('textbox',{name:'Nội dung / Markdown'});
 await expect(input).toHaveValue(/Bản ban đầu/);
 await input.fill('Nội dung từng thử ở bản cũ');
 await page.getByRole('button', { name: 'Hoàn tác soạn thảo' }).click();
 await expect(input).toHaveValue(/Bản ban đầu/);
 const redo = page.getByRole('button', { name: 'Làm lại soạn thảo' });
 await expect(redo).toBeEnabled();
 const preview = page.getByRole('radio', { name: 'Xem trước', exact: true });
 await preview.click();
 await page.getByRole('button',{name:'So sánh phiên bản',exact:true}).click();
 const review=page.getByRole('complementary',{name:'Phần cần kiểm tra'});
 await review.getByRole('checkbox',{name:'Chọn Đề xuất thử',exact:true}).click();
 await review.getByRole('button',{name:'Áp dụng mục hợp lệ',exact:true}).click();
 await expect.poll(()=>callsFor(page,'resolve_review_issue')).toMatchObject([{issueId:'qa-proposal',action:'apply'}]);
 await expect(page.getByText('Đã áp dụng 1 đề xuất',{exact:true})).toBeVisible();
 await expect(preview).toBeChecked();
 await page.getByRole('radio', { name: 'Soạn', exact: true }).click();
 await expect(input).toHaveValue(/Bản vừa áp dụng/);
 await expect(redo).toBeDisabled();
 await input.fill('- Chỉnh tiếp sau khi áp dụng');
 await page.getByRole('button',{name:'Lưu nháp',exact:true}).click();
 await expect.poll(()=>callsFor(page,'save_content_draft')).toMatchObject([{entityId:'summary-a',expectedRevisionId:'summary-after-apply'}]);
 await expect(input).toHaveValue('- Chỉnh tiếp sau khi áp dụng');

});

test('P2-13 snapshot after double Undo keeps the next card on its back',async({page})=>{
 const {readFileSync}=await import('node:fs');
 const fixture = process.env.QA_FLASHCARD_DTO;
 const dto = fixture ? JSON.parse(readFileSync(fixture,'utf8')) : null;
 await openTopic(page,'two-chapters');
 await page.evaluate(async(dto)=>{
   const runtime=window as any;
   const invoke=runtime.__TAURI_INTERNALS__.invoke;
   const projection = dto ?? {
     undone: {id:'double-undo',session_key:'topic:postfix-topic:all:flashcard:new',scope_kind:'topic',
       topic_id:'postfix-topic',chapter_id:null,mode:'flashcard',submode:'new',status:'active',
       session_version:6,lease_id:'lease',cursor_index:0,planned_count:2,active_duration_ms:0,items:[
         {id:'a',ordinal:0,entity_id:'card',revision_id:'card-revision',item_kind:'F-T02',phase:'back',
           assisted:false,skip_count:0,first_revealed:true,public_payload:{term:'A',definition:'First'}},
         {id:'b',ordinal:1,entity_id:'card-b',revision_id:'card-b-revision',item_kind:'F-T02',phase:'back',
           assisted:false,skip_count:0,first_revealed:true,public_payload:{term:'B',definition:'Second'}},
       ]},
     graded: null,
   };
   if (!projection.graded) projection.graded={...projection.undone,cursor_index:1,session_version:7,
     items:projection.undone.items.map((item:any,index:number)=>index===0?{...item,phase:'resolved'}:item)};
   runtime.__TAURI_INTERNALS__.invoke=async(name:string,args:any)=>{
     const reply=await invoke(name,args);
     if(name==='start_or_resume_session') reply.data=projection.undone;
     if(name==='grade_flashcard') reply.data=projection.graded;
     if(name==='get_dashboard_snapshot') reply.data.resume={action:'resume_session',topic_id:'postfix-topic',session_id:projection.undone.id,mode:'flashcard'};
     return reply;
   };
   const path='/src/lib/stores/app-state.svelte.ts';
   const {appStore}=await import(/* @vite-ignore */ path);
   await appStore.hydrateAll();
 },dto);
 await page.getByRole('button',{name:'Tổng quan',exact:true}).click();
 await page.getByRole('button',{name:'Tiếp tục ôn →',exact:true}).click();
 await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
 await expect(page.getByRole('button',{name:'Xem câu hỏi mặt trước'})).toBeVisible();
 await page.getByRole('button',{name:/^Tốt/}).click();
 await expect.poll(()=>callsFor(page,'grade_flashcard')).toHaveLength(1);
 await expect(page.getByRole('button',{name:'Xem câu hỏi mặt trước'})).toBeVisible();
 if (dto) expect(dto.graded.items[dto.graded.cursor_index].phase).toBe('back');
 // Hold the undo reply until a newer snapshot for the same session has arrived.
 await page.evaluate(async () => {
   const runtime = window as any;
   const path = '/src/lib/stores/app-state.svelte.ts';
   const { appStore } = await import(/* @vite-ignore */ path);
   const active = appStore.activeSession!;
   appStore.activeSession = { ...active, result_summary: { ...active.result_summary, can_undo_last: true } };
   const invoke = runtime.__TAURI_INTERNALS__.invoke;
   runtime.__TAURI_INTERNALS__.invoke = async (name: string, args: Record<string, unknown>) => {
     const reply = await invoke(name, args);
     if (name === 'undo_flashcard_grade') {
       const old = { ...appStore.activeSession!, session_version: 8, cursor_index: 0 };
       await new Promise<void>((resolve) => { runtime.releaseOldUndo = resolve; });
       reply.data = old;
     }
     return reply;
   };
 });
 const undo = page.getByRole('button', { name: 'Hoàn tác', exact: true });
 await undo.click();
 await expect.poll(() => page.evaluate(() => typeof (window as any).releaseOldUndo)).toBe('function');
 await page.evaluate(async () => {
   const path = '/src/lib/stores/app-state.svelte.ts';
   const { appStore } = await import(/* @vite-ignore */ path);
   appStore.activeSession = { ...appStore.activeSession!, session_version: 9, cursor_index: 1 };
   (window as any).releaseOldUndo();
 });
 await expect(undo).toBeEnabled();
 const current = await page.evaluate(async () => {
   const path = '/src/lib/stores/app-state.svelte.ts';
   const { appStore } = await import(/* @vite-ignore */ path);
   return [appStore.activeSession?.session_version, appStore.activeSession?.cursor_index];
 });
 expect(current).toEqual([9, 1]);
});

test('P2-15: a failed compact topic read offers a retry and recovers the detail', async ({ page }) => {
  await openTopic(page, 'compact');
  await expect(page.getByRole('heading', { name: 'Không thể đọc dữ liệu' })).toBeVisible();
  await page.getByRole('button', { name: 'Thử lại', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Chủ đề chi tiết' })).toBeVisible();
  const reads = (await callsFor(page, 'get_topic_detail')).filter(call => call.topicId === 'compact-topic');
  expect(reads).toHaveLength(2);
});

test('P2-14 stacked dialogs close from the top when Escape is pressed', async ({ page }) => {
  await openTopic(page);
  await page.keyboard.press('Control+k');
  const search = page.getByPlaceholder(/Tìm trong kiến thức/);
  await expect(search).toBeVisible();
  // Stack the browser-only settings dialog above the search overlay through the app's own store
  // instance, so the flagged layer and the modal layer are both live.
  await page.evaluate(async () => {
    const w = window as any;
    w.__TAURI_INTERNALS_SAVED__ = w.__TAURI_INTERNALS__;
    w.__TAURI_INTERNALS__ = undefined;
    const loaded = performance.getEntriesByType('resource').map(entry => entry.name)
      .find(name => name.includes('/stores/app-state.svelte'));
    const path = loaded ?? '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.fallbackSettingsOpen = true;
  });
  const settings = page.getByRole('dialog', { name: 'Cài đặt' });
  await expect(settings).toBeVisible();
  await page.waitForTimeout(200);
  console.log('P2-14 popIds ' + JSON.stringify(await page.evaluate(() =>
    [...document.querySelectorAll('[role="dialog"]')].map(d => d.getAttribute('data-pop-id')))));
  await page.keyboard.press('Escape');
  console.log('P2-14 first Escape: settings=' + (await settings.count()) + ' search=' + (await search.count()));
  await expect(settings).toHaveCount(0);
  await expect(search).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(search).toHaveCount(0);
});

test('POP-17 keeps the draft on cancel and publishes references only on Apply', async ({ page }) => {
  test.setTimeout(25_000);
  page.setDefaultTimeout(6_000);
  await openTopic(page, 'protected');
  await page.getByRole('button', { name: /Chỉnh sửa nâng cao/ }).click();
  await page.getByRole('button', { name: 'Sửa bài', exact: true }).click();
  const body = page.getByRole('textbox', { name: 'Nội dung / Markdown' });
  const addReference = page.getByRole('button', { name: '+ Tham chiếu nguồn', exact: true });
  await expect(body).toBeVisible();
  const before = await body.inputValue();
  await addReference.click();
  let popup = page.getByRole('dialog', { name: 'Tham chiếu nguồn' });
  const confirm = popup.getByRole('button', { name: 'Chọn tham chiếu', exact: true });
  await expect(confirm).toBeEnabled();
  await confirm.click();
  await expect(popup).toHaveCount(0);
  await expect(page.getByText('Protected.pdf · Trang 1', { exact: true })).toBeVisible();

  await addReference.click();
  popup = page.getByRole('dialog', { name: 'Tham chiếu nguồn' });
  await popup.getByRole('textbox', { name: 'Đoạn trích (không bắt buộc)' }).fill('Bỏ phần đang nhập');
  await popup.getByRole('button', { name: 'Hủy', exact: true }).click();
  await expect(popup).toHaveCount(0);
  await expect(body).toHaveValue(before);
  await expect(page.getByText('Protected.pdf · Trang 1', { exact: true })).toBeVisible();
  await expect(page.getByRole('complementary', { name: 'Xem tài liệu nguồn', exact: true })).toHaveCount(0);
  expect(await callsFor(page, 'validate_editor_source_selection')).toHaveLength(1);
  expect(await callsFor(page, 'save_content_draft')).toHaveLength(0);
  expect(await callsFor(page, 'publish_content_revision')).toHaveLength(0);

  await page.getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Lưu áp dụng', exact: true }).click();
  await expect.poll(() => callsFor(page, 'publish_content_revision')).toMatchObject([{
    entityId: 'slide-0',
    expectedRevisionId: 'slide-0-revision',
    payload: { explanation: '' },
    sourceSelections: [{ source_version_id: 'protected-source', locator: { kind: 'pdf_page', page: 1, rects: [] }, quote: null }],
  }]);
});

test('audit POP-11 confirms topic deletion in browser preview', async ({ page }) => {
  await page.goto('/index.html');
  await page.getByRole('button', { name: 'Thư viện', exact: true }).click();
  await page.getByText('AI & Prompt', { exact: true }).first().click();
  await page.getByRole('button', { name: 'Menu chủ đề' }).click();
  await page.getByRole('menuitem', { name: 'Xóa chủ đề' }).click();
  const dialog = page.getByRole('dialog', { name: 'Xóa chủ đề?' });
  await expect(dialog.getByRole('button', { name: 'Xóa chủ đề', exact: true })).toBeEnabled();
  await dialog.getByRole('button', { name: 'Xóa chủ đề', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText('Đã lưu thay đổi (UI preview)', { exact: true })).toBeVisible();
});

test('audit POP-23 continues to the first incomplete chapter with real slides', async ({ page }) => {
  await openTopic(page, 'two-chapters');
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: Record<string, unknown>) => {
      if (command === 'start_or_resume_session') {
        return { status: 'error', error: { code: 'LEARNING_GATE_LOCKED', message_key: 'Locked', retryable: false } };
      }
      return invoke(command, args);
    };
  });
  await page.getByRole('tab', { name: 'Q&A', exact: true }).click();
  await page.getByRole('button', { name: 'Bắt đầu Q&A', exact: true }).click();
  await expect(page.getByTestId('popup-pop-23').locator('.lp-checklist')).toHaveCount(0);
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.learningChapterIndex = -1;
  });
  await page.getByRole('button', { name: 'Tiếp tục học', exact: true }).click();
  await expect(page.getByTestId('slide-session-view').getByText('Nội dung chương B', { exact: true }).first()).toBeVisible();
});

test('audit POP-11 requires confirmation with the refreshed impact token', async ({ page }) => {
  await openTopic(page);
  await page.evaluate(() => {
    const w = window as any;
    const original = w.__TAURI_INTERNALS__.invoke;
    let impactReads = 0;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: Record<string, unknown>) => {
      const response = await original(command, args);
      if (command === 'get_delete_topics_impact') {
        impactReads++;
        return { ...response, data: {
          token: `impact-${impactReads}`, affected_ids: ['postfix-topic'],
          counts: { chapters: 1, lessons: impactReads, flashcards: 1 }, history_policy: 'preserved',
        } };
      }
      if (command === 'delete_topics') {
        return args.impactToken === 'impact-1'
          ? { status: 'error', error: { code: 'STALE_IMPACT', message_key: 'STALE_IMPACT', retryable: true } }
          : { ...response, data: ['postfix-topic'] };
      }
      return response;
    };
  });
  await page.getByRole('button', { name: 'Menu chủ đề' }).click();
  await page.getByRole('menuitem', { name: 'Xóa chủ đề' }).click();
  const dialog = page.getByRole('dialog', { name: 'Xóa chủ đề?' });
  const remove = dialog.getByRole('button', { name: 'Xóa chủ đề', exact: true });
  await expect(dialog.getByText(/1 bài học/)).toBeVisible();
  await remove.click();
  await expect(dialog.getByText(/2 bài học/)).toBeVisible();
  expect(await callsFor(page, 'get_delete_topics_impact')).toHaveLength(2);
  expect(await callsFor(page, 'delete_topics')).toMatchObject([{ topicIds: ['postfix-topic'], impactToken: 'impact-1' }]);
  await remove.click();
  await expect(dialog).toHaveCount(0);
  expect(await callsFor(page, 'delete_topics')).toMatchObject([
    { topicIds: ['postfix-topic'], impactToken: 'impact-1' },
    { topicIds: ['postfix-topic'], impactToken: 'impact-2' },
  ]);
});

test('audit POP-28 starts a new Q&A session from results with its original scope', async ({ page }) => {
  await openTopic(page, 'standalone');
  await page.evaluate(async () => {
    const w = window as any;
    const original = w.__TAURI_INTERNALS__.invoke;
    const question = w.postfixFixture.publicTopic.entities.find((item: any) => item.id === 'question');
    question.practice_eligible = true;
    w.__TAURI_INTERNALS__.invoke = async (command: string, args: Record<string, unknown>) => {
      const response = await original(command, args);
      if (command === 'start_or_resume_session') {
        return { ...response, data: {
          ...response.data, id: args.forceNew ? 'second-qa' : 'first-qa', mode: 'qa',
          status: args.forceNew ? 'active' : 'completed_full', submode: 'practice',
          items: [{ ...response.data.items[0], entity_id: 'question', revision_id: 'question-revision',
            item_kind: 'Q-T04', phase: args.forceNew ? 'front' : 'resolved', public_payload: question.payload }],
        } };
      }
      return response;
    };
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    await appStore.hydrateAll();
  });
  await page.getByRole('tab', { name: 'Q&A', exact: true }).click();
  await page.getByRole('button', { name: 'Bắt đầu Q&A', exact: true }).click();
  await page.getByRole('button', { name: 'Bắt đầu phiên mới', exact: true }).click();
  const popup = page.getByTestId('popup-pop-28');
  await expect(popup.getByText('Chủ đề hồi quy · Q&A', { exact: true })).toBeVisible();
  await expect(popup.getByRole('combobox', { name: 'Phạm vi kiến thức' })).toHaveValue('topic');
  await popup.getByRole('combobox', { name: 'Loại câu hỏi' }).selectOption('cloze');
  await page.getByRole('button', { name: 'Bắt đầu mới', exact: true }).click();
  await expect.poll(() => callsFor(page, 'start_or_resume_session')).toMatchObject([
    { mode: 'qa', topicId: 'postfix-topic' },
    { mode: 'qa', topicId: 'postfix-topic', scopeKind: 'topic', chapterId: null,
      gameType: 'Q-T04', forceNew: true },
  ]);
  await expect(popup).toHaveCount(0);
});
