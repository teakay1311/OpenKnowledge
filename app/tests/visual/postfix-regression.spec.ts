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

async function openTopic(page: Page, variant: 'default' | 'standalone' | 'last-long' | 'matching' | 'protected' | 'two-chapters' = 'default') {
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
  await page.addInitScript((topic) => {
    // The public projection has the same locked-answer fields as the Rust detail.
    const publicTopic = structuredClone(topic);
    delete publicTopic.entities.find((entity) => entity.id === 'card')?.payload.definition;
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
          const values: Record<string, unknown> = {
            bootstrap_app: { database_generation_id: 'fixture', data_revision: 1, data_dir: '/fixture' },
            get_settings_snapshot: { values: {}, data_revision: 1 },
            get_library_snapshot: [publicTopic],
            get_topic_detail: args.forEditor === true ? topic : publicTopic,
            get_dashboard_snapshot: {active_topic_count:1,valid_lessons:topic.valid_lessons,completed_lessons:0,progress_percent:0,due_count:0,due_topic_count:0,reviewed_today_unique:0,daily_review:{action:'none',waiting_only:false},resume:{action:'start_lesson',topic_id:topic.id},recent_topics:[publicTopic],new_topics:[],chapter_flashcard_review:{}},
            get_task_snapshot: [],
            list_folders: [],
            record_topic_access: true,
            load_content_draft: null,
            publish_content_revision: true,
            complete_lesson: true,
            start_or_resume_session: {id:'standalone-session',session_key:'topic:postfix-topic:all:flashcard:practice',scope_kind:'topic',topic_id:topic.id,chapter_id:null,mode:'flashcard',submode:'practice',game_type:null,status:'active',session_version:1,lease_id:'lease',cursor_index:0,planned_count:1,active_duration_ms:0,items:[{id:'occurrence',ordinal:0,entity_id:'card',revision_id:'card-revision',item_kind:'F-T02',phase:'front',assisted:false,skip_count:0,first_revealed:false,public_payload:{template_id:'F-T02',term:'Thuật toán'}}]},
          };
          return { status: 'ok', data: values[command], database_generation_id: 'fixture', data_revision: 1 };
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, editor);
  await page.setViewportSize({ width: 1280, height: 650 });
  await page.goto('/index.html');
  await page.getByRole('button', { name: 'Thư viện', exact: true }).click();
  await page.getByRole('button', { name: /^Chủ đề hồi quy/ }).click();
}

async function callsFor(page: Page, command: string): Promise<Record<string, unknown>[]> {
  return page.evaluate((name) => {
    const { postfixCalls } = window as unknown as {
      postfixCalls: Array<[string, Record<string, unknown>]>;
    };
    return postfixCalls.filter(([command]) => command === name).map(([, args]) => args);
  }, command);
}

test('long slide must reach its bottom before the app submits lesson completion', async ({ page }) => {
  await openTopic(page);
  await page.getByRole('button', { name: /Học tiếp/ }).click();
  const long = page.getByRole('heading', { name: 'Slide dài' });
  await expect(long).toBeVisible();
  const stage = page.locator('.session-shell__stage');
  expect(await stage.evaluate((node) => node.scrollHeight - node.clientHeight)).toBeGreaterThan(2);
  for (const title of ['Slide giữa', 'Slide cuối']) {
    await page.keyboard.press('ArrowRight');
    await expect(page.getByRole('heading', { name: title })).toBeVisible();
  }
  await page.getByRole('button', { name: 'Hoàn thành bài' }).click();
  await expect(long).toBeVisible();
  expect(await callsFor(page, 'complete_lesson')).toEqual([]);

  await stage.evaluate((node) => { node.scrollTop = node.scrollHeight; });
  for (const title of ['Slide giữa', 'Slide cuối']) {
    await page.keyboard.press('ArrowRight');
    await expect(page.getByRole('heading', { name: title })).toBeVisible();
  }
  await page.getByRole('button', { name: 'Hoàn thành bài' }).click();
  await expect.poll(() => callsFor(page, 'complete_lesson')).toMatchObject([{
    lessonId: 'lesson',
    expectedLessonRevisionId: 'lesson-revision',
    seenSlideRevisions: ['slide-0', 'slide-1', 'slide-2'].map((slideId) => ({
      slideId, revisionId: `${slideId}-revision`,
    })),
  }]);
});

test('advanced editing saves the full card and preserves an unchanged linked game', async ({ page }) => {
  await openTopic(page);
  await page.getByRole('button', { name: /Chỉnh sửa nâng cao/ }).click();
  await page.getByRole('tab', { name: 'Flashcard' }).click();
  const row = page.locator('.ct-row').filter({ hasText: 'F-T02' });
  await expect(row).toContainText(definition);
  await row.getByRole('button', { name: 'Chỉnh sửa' }).click();
  await expect(page.getByLabel('Định nghĩa')).toHaveValue(definition);
  await page.getByLabel('Thuật ngữ').fill('Thuật toán QA');
  await page.getByRole('button', { name: 'Áp dụng' }).click();
  await expect.poll(() => callsFor(page, 'publish_content_revision')).toMatchObject([{
    entityId: 'card',
    payload: { term: 'Thuật toán QA', definition },
  }]);
  await expect(row).toContainText('Thuật toán QA');
  await row.getByRole('button', { name: 'Chỉnh sửa' }).click();
  await expect(page.getByLabel('Định nghĩa')).toHaveValue(definition);
  await page.getByRole('button', { name: 'Hủy', exact: true }).click();

  await page.getByRole('tab', { name: 'Mini Game' }).click();
  await page.locator('.ct-row').filter({ hasText: 'Hoàn thiện' })
    .getByRole('button', { name: 'Chỉnh sửa dữ liệu' }).click();
  await page.getByRole('button', { name: 'Lưu', exact: true }).click();
  await expect.poll(async () => (await callsFor(page, 'publish_content_revision'))[1]?.payload)
    .toEqual({ template_id: 'G-T04', cloze_ref: 'question' });
});

test('ContextMenu outside click preserves focus, Escape resets import target, partial result resets for Q&A, and Offline AI localizes English', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/index.html');

  // 1. ContextMenu outside click onto search box keeps search box focused
  await page.getByRole('button', { name: 'Thư viện', exact: true }).click();
  await page.locator('.lib__row .lib__menu-btn, [aria-haspopup="menu"]').first().click();
  await expect(page.getByRole('menu')).toBeVisible();
  const libSearch = page.getByRole('searchbox').first();
  await libSearch.click();
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(libSearch).toBeFocused();

  // 2. TopicDetail -> Thêm tài liệu -> Escape -> header Nhập tài liệu resets target to 'auto'
  await page.getByRole('button', { name: /AI & Prompt/ }).first().click();
  await page.getByRole('button', { name: 'Thêm tài liệu' }).click();
  await expect(page.getByLabel('Đích nhập')).toHaveValue(/^existing:/);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Nhập tài liệu' }).first().click();
  await expect(page.getByLabel('Đích nhập')).toHaveValue('auto');
  await page.keyboard.press('Escape');

  // 3. Partial exit ('Quay về Học tập') returns to LearningHomePage & subsequent Game skip resets resultIsPartial
  await page.getByRole('button', { name: 'Học tập', exact: true }).click();
  await expect(page.getByTestId('learning-home-page')).toBeVisible();
  await page.getByRole('button', { name: 'Học tiếp' }).first().click();
  await page.getByRole('button', { name: /Tổng kết chương/ }).click();
  await page.getByRole('button', { name: 'Hoàn thành nội dung' }).click();
  await page.getByRole('button', { name: 'Bắt đầu' }).first().click();
  await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
  await page.getByRole('button', { name: 'Tùy chọn phiên học' }).click();
  await page.getByRole('menuitem', { name: 'Kết thúc phiên…' }).click();
  await page.getByRole('button', { name: /^Kết thúc phiên/ }).click();
  await expect(page.getByRole('heading', { name: 'Kết quả phần đã học' })).toBeVisible();
  await page.getByRole('button', { name: 'Quay về Học tập' }).click();
  await expect(page.getByTestId('learning-home-page')).toBeVisible();

  await page.getByRole('button', { name: 'Học tiếp' }).first().click();
  await page.getByRole('button', { name: /Tổng kết chương/ }).click();
  await page.getByRole('button', { name: 'Hoàn thành nội dung' }).click();
  await page.getByRole('button', { name: /Mini Game/ }).first().click();
  await expect(page.getByTestId('game-selector-view')).toBeVisible();
  await page.getByRole('button', { name: 'Bắt đầu chơi' }).first().click();
  await expect(page.getByTestId('game-play-view')).toBeVisible();
  await page.locator('[data-action-id="GAME.finish"]').click();
  await expect(page.getByRole('heading', { name: 'Hoàn thành trò chơi' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Kết quả phần đã học' })).toHaveCount(0);

  // 4. Settings English locale localizes Offline AI fallback cards & POP-34 free disk label
  await page.goto('/settings.html', { waitUntil: 'networkidle' });
  await page.getByLabel('Ngôn ngữ').selectOption('en');
  await page.getByRole('button', { name: 'Offline AI' }).click();
  await expect(page.getByText('484 MB · Light · Q4_K_M')).toBeVisible();
  const dlButtons = page.getByRole('button', { name: 'Download' });
  await expect(dlButtons.nth(1)).toBeVisible();
  await dlButtons.nth(1).click();
  await expect(page.getByText(/Free disk space: 18 GB \(sample\)/)).toBeVisible();
});

test('Q-T03 self-rating locks duplicate writes and subsequent navigation while pending',async({page})=>{
 await openTopic(page);
 await page.evaluate(()=>{
  const w=window as any;const original=w.__TAURI_INTERNALS__.invoke;
  const session={id:'qa-self-rate',session_key:'qa',scope_kind:'chapter',topic_id:'postfix-topic',chapter_id:'chapter',mode:'qa',submode:'practice',status:'active',session_version:1,lease_id:'lease',cursor_index:0,planned_count:1,active_duration_ms:0,result_summary:null,items:[{id:'self-item',ordinal:0,entity_id:'question',revision_id:'question-revision',item_kind:'Q-T03',phase:'self_compare',assisted:false,first_revealed:false,skip_count:0,public_payload:{template_id:'Q-T03',question:'Giải thích CAS?',reference_answer:'So sánh phiên bản trước khi ghi',criteria:['Đúng ý chính']}}]};
  w.__TAURI_INTERNALS__.invoke=async(command:string,args:Record<string,unknown>)=>{
   if(command==='start_or_resume_session')return {status:'ok',data:session,database_generation_id:'fixture',data_revision:1};
   if(command==='submit_self_assessment'){w.postfixCalls.push([command,args]);return new Promise(resolve=>{w.resolveSelfRate=()=>resolve({status:'ok',data:{...session,session_version:2,items:[{...session.items[0],phase:'self_assessed',latest_outcome:'self_correct'}]},database_generation_id:'fixture',data_revision:2});});}
   return original(command,args);
  };
 });
 await page.getByRole('tab',{name:'Q&A',exact:true}).click();await page.getByRole('button',{name:'Bắt đầu Q&A',exact:true}).click();
 const right=page.getByRole('button',{name:'Đúng',exact:true});await right.click();await expect(right).toBeDisabled();
 const wrong=page.getByRole('button',{name:'Chưa đúng',exact:true});await expect(wrong).toBeDisabled();await wrong.evaluate((el:HTMLButtonElement)=>el.click());
 await expect.poll(async()=> (await callsFor(page,'submit_self_assessment')).length).toBe(1);
 await page.evaluate(()=>(window as any).resolveSelfRate());await expect(right).toBeEnabled();
});

test('resuming a resolved game shows feedback and moves to the next playable round',async({page})=>{
 await openTopic(page);await page.evaluate(()=>{
 const w=window as any,original=w.__TAURI_INTERNALS__.invoke;
 const item=(id:string,phase:string)=>({id,entity_id:'game',revision_id:'game-revision',item_kind:'G-T02',phase,assisted:false,first_revealed:false,ordinal:0,skip_count:0,public_payload:{template_id:'G-T02',title:'Ordering',ordered_steps:[{id:'a',text:'First'},{id:'b',text:'Second'}]}});
 const session={id:'game-resume',scope_kind:'chapter',topic_id:'postfix-topic',chapter_id:'chapter',mode:'game',submode:'practice',game_type:'G-T02',status:'active',session_version:1,lease_id:'lease',cursor_index:0,planned_count:2,result_summary:null,items:[item('resolved','resolved'),item('ready','ready')]};
 w.__TAURI_INTERNALS__.invoke=async(c:string,a:Record<string,unknown>)=>c==='start_or_resume_session'?{status:'ok',data:session,database_generation_id:'fixture',data_revision:1}:original(c,a);
 });
 await page.getByRole('tab',{name:'Mini Game',exact:true}).click();await page.getByRole('button',{name:'Mở trong Học tập',exact:true}).first().click();
 await expect(page.getByRole('button',{name:'Vòng tiếp theo',exact:true})).toBeVisible();
 expect(await callsFor(page,'submit_game_action')).toHaveLength(0);
 await page.getByRole('button',{name:'Vòng tiếp theo',exact:true}).click();await expect(page.getByRole('button',{name:'Kiểm tra',exact:true})).toBeVisible();
});

test('total-review game selection preserves topic scope in the actual IPC request',async({page})=>{
 await openTopic(page);
 await page.evaluate(async()=>{
  // Prepare an unlocked topic as fixture state; user actions below exercise the real App handlers.
  // @ts-expect-error Vite URL for browser-only fixture setup.
  const {appStore}=await import('/src/lib/stores/app-state.svelte.ts');
  const chapter=appStore.topics[0].chapters[0];chapter.practiceUnlocked=true;chapter.summaryCompleted=true;
  for(const lesson of chapter.lessons) lesson.completed=true;
  for(const item of [...appStore.topics[0].flashcards,...appStore.topics[0].questions,...(appStore.topics[0].games??[])]) item.practiceEligible=true;
  appStore.startLearningMode('total-review','postfix-topic');
 });
 await page.getByRole('button',{name:/Mini Game tổng hợp/}).click();
 await expect(page.getByTestId('game-selector-view')).toBeVisible();
 await page.getByRole('button',{name:/Hoàn thiện kiến thức.*Bắt đầu chơi/}).click();
 await expect.poll(async()=> (await callsFor(page,'start_or_resume_session'))[0]?.scopeKind).toBe('topic');
});


test('committed summary events refresh the actual UI; duplicate and retired events do not overwrite it',async({page})=>{
 await openTopic(page);
 await expect(page.getByText('Chưa hoàn thành',{exact:true})).toBeVisible();
 await page.evaluate(()=>{
  // Controlled IPC fixture, invoking the real Tauri event listener registered by App.
  const w=window as any;const topic=w.postfixFixture.publicTopic;
  topic.entities.find((e:any)=>e.id==='lesson').completed=true;
  topic.entities.push({id:'summary',parent_id:'chapter',kind:'summary',title:'Summary',sort_order:10,template_id:'S-T08',payload:{template_id:'S-T08',title:'Summary',key_points:[{id:'kp',text:'Point'}]},completed:true,status:'valid',current_revision_id:'summary-rev'});
  w.postfixEvent=(id:string,generation:string,revision:number)=>w.postfixCallbacks[w.postfixListeners['knowledge://domain-event']]({event:'knowledge://domain-event',id:1,payload:{event_id:id,event_type:'review_issues.changed',database_generation_id:generation,data_revision:revision,sequence:revision,payload:{topic_id:'postfix-topic'}}});
  w.postfixEvent('complete','fixture',2);
 });
 await expect(page.getByText('Đã hoàn thành',{exact:true})).toBeVisible();
 await page.evaluate(()=>{const w=window as any;const sum=w.postfixFixture.publicTopic.entities.find((e:any)=>e.id==='summary');sum.status='suspended';sum.completed=false;w.postfixEvent('block','fixture',3);});
 await expect(page.getByText('Chưa hoàn thành',{exact:true})).toBeVisible();
 const before=(await callsFor(page,'get_library_snapshot')).length;
 await page.evaluate(()=>{const w=window as any;w.postfixEvent('block','fixture',3);w.postfixEvent('old','retired',4);});
 // A live event is the synchronization barrier; stale/duplicate events must not schedule an extra refresh.
 await page.evaluate(()=>{const w=window as any;const sum=w.postfixFixture.publicTopic.entities.find((e:any)=>e.id==='summary');sum.status='valid';sum.completed=true;w.postfixEvent('unblock','fixture',5);});
 await expect(page.getByText('Đã hoàn thành',{exact:true})).toBeVisible();
 expect((await callsFor(page,'get_library_snapshot')).length).toBe(before+1);
});


test('wave4 standalone Continue enters real practice IPC rather than an empty slide',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();
 await expect.poll(()=>callsFor(page,'start_or_resume_session')).toMatchObject([{scopeKind:'topic',mode:'flashcard',topicId:'postfix-topic'}]);
 await expect(page.getByTestId('flashcard-session-view')).toBeVisible();await expect(page.getByTestId('slide-session-view')).toHaveCount(0);
});

test('wave4 native Settings rejection leaves no invisible overlay or shortcut lock',async({page})=>{
 await openTopic(page);
 await page.evaluate(()=>{const w=window as any;const invoke=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=(command:string,args:unknown)=>command==='open_settings_window'?Promise.reject(new Error('QA native open failure')):invoke(command,args);});
 await page.getByRole('button',{name:'Cài đặt',exact:true}).click();await expect(page.getByText('Không thể mở cửa sổ Cài đặt.',{exact:true})).toBeVisible();
 await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();
});

test('wave4 long final slide requires scrolling and a real pointer click reaches completion',async({page})=>{
 await openTopic(page,'last-long');await page.getByRole('button',{name:/Học tiếp/}).click();
 await expect(page.getByRole('heading',{name:'Slide cuối'})).toBeVisible();
 const stage=page.locator('.session-shell__stage');
 const geometry=await stage.evaluate(node=>({top:node.scrollTop,height:node.clientHeight,scroll:node.scrollHeight}));
 const button=page.getByRole('button',{name:'Hoàn thành bài'});const bounds=await button.boundingBox();
 expect(geometry.top).toBe(0);expect(bounds!.y).toBeGreaterThan(650);expect(await callsFor(page,'complete_lesson')).toEqual([]);
 // The button is below the long content. A real pointer click scrolls it into view.
 await button.click();await expect.poll(()=>callsFor(page,'complete_lesson')).toHaveLength(1);
 console.log('BUG14_REAL_POINTER',geometry,bounds);
});


test('wave4 matching UI submits opaque pair ids and preserves wrong count through reveal',async({page})=>{
 await openTopic(page,'matching');
 await page.evaluate(()=>{
  const w=window as any,original=w.__TAURI_INTERNALS__.invoke;
  const payload={template_id:'G-T01',left_items:[{id:'left-x',text:'Alpha'},{id:'left-y',text:'Beta'}],right_items:[{id:'right-k',text:'Second'},{id:'right-z',text:'First'}],matched_pairs:{},miss_count:0,last_correct:null};
  const session={id:'match-session',scope_kind:'topic',topic_id:'postfix-topic',chapter_id:null,mode:'game',submode:'practice',game_type:'G-T01',status:'active',session_version:1,lease_id:'lease',cursor_index:0,planned_count:1,active_duration_ms:0,result_summary:null,items:[{id:'match-item',ordinal:0,entity_id:'game',revision_id:'game-revision',item_kind:'G-T01',phase:'front',assisted:false,first_revealed:false,skip_count:0,public_payload:payload}]};
  w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
   if(c==='submit_game_action') {w.postfixCalls.push([c,a]);const item=session.items[0];const p:any=item.public_payload;
    if(a.action.reveal_answer){p.matched_pairs={'left-x':'right-z','left-y':'right-k'};p.last_correct=true;item.phase='resolved';}
    else {p.last_correct=a.action.match_pair.left_id==='left-x' && a.action.match_pair.right_id==='right-z';if(p.last_correct)p.matched_pairs={'left-x':'right-z'};else p.miss_count++;}
    session.session_version++;
   }
   if(c==='start_or_resume_session'||c==='submit_game_action')return {status:'ok',data:structuredClone(session),database_generation_id:'fixture',data_revision:1};
   return original(c,a);
  };
 });
 await page.getByRole('tab',{name:'Mini Game',exact:true}).click();await page.getByRole('button',{name:'Mở trong Học tập',exact:true}).first().click();
 await page.getByRole('button',{name:'Alpha',exact:true}).click();await page.getByRole('button',{name:'Second',exact:true}).click();
 await expect(page.getByText(/Số lần ghép sai: 1/)).toBeVisible();
 await page.getByRole('button',{name:'First',exact:true}).click();await expect(page.getByRole('button',{name:'Alpha',exact:true})).toBeDisabled();
 await page.getByRole('button',{name:'Hiện đáp án',exact:true}).click();await expect(page.getByRole('button',{name:'Vòng tiếp theo',exact:true})).toBeEnabled();await expect(page.getByText(/Số lần ghép sai: 1/)).toBeVisible();
 const calls=await callsFor(page,'submit_game_action');expect(calls[0].action).toEqual({match_pair:{left_id:'left-x',right_id:'right-k'}});expect(calls[2].action).toEqual({reveal_answer:true});
 expect(await callsFor(page,'mark_item_assisted')).toHaveLength(0);
});

test('wave4 reprocess requests a PDF password, retries wrong input, and retains the source context',async({page})=>{
 await openTopic(page,'protected');
 await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
  if(c==='reprocess_document'){w.postfixCalls.push([c,a]);return a.password==='qa-secret'?{status:'ok',data:[],database_generation_id:'fixture',data_revision:1}:{status:'error',database_generation_id:'fixture',error:{code:a.password?'PDF_PASSWORD_INVALID':'PDF_PASSWORD_REQUIRED',message_key:'PDF password',retryable:false}};}
  return original(c,a);
 };});
 await page.getByRole('button',{name:'Menu chủ đề'}).click();await page.getByRole('menuitem',{name:'Tổng hợp lại',exact:true}).click();await page.getByRole('button',{name:'Bắt đầu',exact:true}).click();
 const password=page.getByRole('dialog',{name:'PDF được bảo vệ'});await expect(password).toBeVisible();await password.getByLabel('Mật khẩu tài liệu').fill('wrong');await password.locator('[data-action-id="POP-04.confirm"]').click();
 await expect(password).toContainText('Mật khẩu không đúng');await password.getByLabel('Mật khẩu tài liệu').fill('qa-secret');await password.locator('[data-action-id="POP-04.confirm"]').click();await expect(password).toHaveCount(0);
 await expect.poll(()=>callsFor(page,'reprocess_document')).toHaveLength(3);
 const calls=await callsFor(page,'reprocess_document');expect(calls.every(call=>call.topicId==='postfix-topic'&&call.sourceVersionId==='protected-source')).toBe(true);
});

test('wave4 blocked global session offers explicit finish without silently creating another queue',async({page})=>{
 await openTopic(page);
 await page.evaluate(()=>{
  const w=window as any,original=w.__TAURI_INTERNALS__.invoke;
  const session={id:'blocked-global',session_key:'global:all:all:flashcard:due',scope_kind:'global',topic_id:null,chapter_id:null,mode:'flashcard',submode:'due',game_type:null,status:'paused',session_version:4,lease_id:null,cursor_index:0,planned_count:1,active_duration_ms:0,result_summary:{processed_count:0,planned_count:1},items:[{id:'blocked-card',ordinal:0,entity_id:'card',revision_id:'card-revision',item_kind:'F-T02',phase:'front',assisted:false,first_revealed:false,skip_count:0,public_payload:{template_id:'F-T02',term:'Thuật toán'}}]};
  w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
   if(c==='get_dashboard_snapshot')return {status:'ok',data:{active_topic_count:1,valid_lessons:1,completed_lessons:0,progress_percent:0,due_count:1,due_topic_count:1,reviewed_today_unique:0,daily_review:{action:'resume_due',session_id:session.id,waiting_only:false,reason:'session_temporarily_blocked'},resume:{action:'start_lesson',topic_id:'postfix-topic'},recent_topics:[],new_topics:[],chapter_flashcard_review:{}},database_generation_id:'fixture',data_revision:2};
   if(c==='start_or_resume_session'){w.postfixCalls.push([c,a]);return {status:'error',database_generation_id:'fixture',error:{code:'LEARNING_GATE_LOCKED',message_key:'Blocked',retryable:false,details:{blocked_session:session}}};}
   if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);return {status:'ok',data:{...session,status:a.finish?'completed_partial':'paused'},database_generation_id:'fixture',data_revision:3};}
   return original(c,a);
  };
  w.postfixCallbacks[w.postfixListeners['knowledge://domain-event']]({event:'knowledge://domain-event',id:1,payload:{event_id:'blocked',event_type:'learning.schedule_changed',database_generation_id:'fixture',data_revision:2,sequence:2,payload:{}}});
 });
 await page.getByRole('button',{name:'Tổng quan',exact:true}).click();
 await page.getByRole('button',{name:'Xem phiên tạm khóa',exact:true}).click();
 const popup=page.getByRole('dialog',{name:'Kết thúc phiên học?'});await expect(popup).toBeVisible();expect(await callsFor(page,'finish_or_pause_session')).toHaveLength(0);expect(await callsFor(page,'start_or_resume_session')).toHaveLength(1);
 await popup.getByRole('button',{name:/Kết thúc phiên Chốt kết quả/}).click();
 await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toMatchObject([{sessionId:'blocked-global',finish:true,expectedSessionVersion:4}]);expect(await callsFor(page,'start_or_resume_session')).toHaveLength(1);
});

test('wave5 delayed pause keeps the source opened from global search',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
 await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
  if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);return new Promise(resolve=>{w.releaseOldPause=()=>resolve({status:'ok',data:{id:a.sessionId,status:'paused'},database_generation_id:'fixture',data_revision:2});});}
  if(c==='get_search_results')return{status:'ok',data:[{entity_id:'qa-source',topic_id:'postfix-topic',group_kind:'source',title:'QA source document',subtitle:'Source'}],database_generation_id:'fixture',data_revision:1};
  if(c==='render_source_page')return{status:'ok',data:{source_version_id:'qa-source',filename:'QA source document',format:'pdf',page:1,total_pages:1,is_missing:true},database_generation_id:'fixture',data_revision:1};return original(c,a);
 };});
 await page.keyboard.press('Control+k');await page.getByPlaceholder(/Tìm trong kiến thức/).fill('qa source');await page.getByRole('button',{name:/QA source document/}).click();await expect(page.locator('.sv')).toBeVisible();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(1);await page.evaluate(()=>(window as any).releaseOldPause());await expect(page.locator('.sv')).toBeVisible();await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);
});
test('wave5 search clear restores focus and Escape',async({page})=>{
 await openTopic(page);await page.keyboard.press('Control+k');const input=page.getByPlaceholder(/Tìm trong kiến thức/);await input.fill('xyz');await page.locator('[data-action-id="POP-01.clear-search"]').click();await expect(input).toBeFocused();await page.keyboard.press('Escape');await expect(input).toHaveCount(0);
});
test('wave5 generation reset cancels the old reprocess password',async({page})=>{
 await openTopic(page,'protected');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='reprocess_document'){w.postfixCalls.push([c,a]);return{status:'error',database_generation_id:'fixture',error:{code:'PDF_PASSWORD_REQUIRED',message_key:'Password',retryable:false}};}return original(c,a);};});
 await page.getByRole('button',{name:'Menu chủ đề'}).click();await page.getByRole('menuitem',{name:'Tổng hợp lại',exact:true}).click();await page.getByRole('button',{name:'Bắt đầu',exact:true}).click();await expect(page.getByRole('dialog',{name:'PDF được bảo vệ'})).toBeVisible();
 await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await original(c,a);res.database_generation_id='fixture2';if(c==='bootstrap_app')res.data.database_generation_id='fixture2';return res;};w.postfixCallbacks[w.postfixListeners['knowledge://domain-event']]({payload:{event_id:'reset-password',event_type:'data.restored',database_generation_id:'fixture2',data_revision:0,sequence:0,payload:{previous_generation:'fixture'}}});});
 await expect(page.getByRole('dialog',{name:'PDF được bảo vệ'})).toHaveCount(0);expect(await callsFor(page,'reprocess_document')).toHaveLength(1);await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();
});
test('wave5 SourceViewer password waits for render',async({page})=>{
 await openTopic(page,'protected');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='render_source_page'){w.postfixCalls.push([c,a]);if(!a.password)return{status:'error',database_generation_id:'fixture',error:{code:'PDF_PASSWORD_REQUIRED',message_key:'Password',retryable:false}};return new Promise(resolve=>{w.unlockSource=()=>resolve({status:'ok',data:{source_version_id:'protected-source',filename:'Protected.pdf',format:'pdf',page:1,total_pages:1,is_missing:false,text_content:'Decoded QA PDF'},database_generation_id:'fixture',data_revision:1});});}return original(c,a);};});
 await page.locator('[data-action-id="TOP-06"]').click();const dialog=page.getByRole('dialog',{name:'PDF được bảo vệ'});await expect(dialog).toBeVisible();await dialog.getByLabel('Mật khẩu tài liệu').fill('qa-secret');await dialog.locator('[data-action-id="POP-04.confirm"]').click();await expect(dialog.locator('[data-action-id="POP-04.confirm"]')).toBeDisabled();await expect(dialog.getByLabel('Mật khẩu tài liệu')).toHaveValue('qa-secret');await expect.poll(()=>callsFor(page,'render_source_page')).toHaveLength(2);await page.evaluate(()=>(window as any).unlockSource());await expect(page.getByText('Decoded QA PDF',{exact:true})).toBeVisible();expect(await callsFor(page,'render_source_page')).toHaveLength(2);
});

test('wave5 stale flashcard Finish cannot reopen results after navigation',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
  if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);if(a.finish)return new Promise(resolve=>{w.releaseOldFinish=()=>resolve({status:'ok',data:{id:a.sessionId,status:'completed_partial'},database_generation_id:'fixture',data_revision:2});});return {status:'ok',data:{id:a.sessionId,status:'paused'},database_generation_id:'fixture',data_revision:2};}
  const result=await original(c,a);if(c==='start_or_resume_session'){result.data.items[0].phase='waiting';result.data.items[0].waiting_until=Date.now()+600000;}return result;
 };});
 await page.getByRole('button',{name:/Học tiếp/}).click();await page.getByRole('button',{name:'Kết thúc phiên',exact:true}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(1);await page.keyboard.press('Control+2');await page.evaluate(()=>(window as any).releaseOldFinish());await expect(page.getByRole('button',{name:/Học tiếp/})).toBeVisible();await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);
});
test('wave5 SourceViewer Library action pauses the current practice session',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await page.evaluate(async()=>{
  const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='render_source_page')return{status:'ok',data:{source_version_id:'missing-source',filename:'Missing.pdf',format:'pdf',page:1,total_pages:1,is_missing:true},database_generation_id:'fixture',data_revision:1};if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);return{status:'ok',data:{id:a.sessionId,status:'paused'},database_generation_id:'fixture',data_revision:2};}return original(c,a);};
  // Load the same live store used by App to open its existing missing-source state.
  const storePath='/src/lib/stores/app-state.svelte.ts';const {appStore}=await import(/* @vite-ignore */ storePath);appStore.openSourceDocument('missing-source','Missing.pdf',1);
 });
 await page.getByRole('button',{name:'Mở Thư viện',exact:true}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toMatchObject([{sessionId:'standalone-session',finish:false}]);await expect(page.getByRole('button',{name:/Học tiếp/})).toBeVisible();
});


test('wave5 locked chapter cancel preserves current session and Continue pauses before switching',async({page})=>{
 await openTopic(page,'two-chapters');await page.getByRole('button',{name:/Học tiếp/}).click();
 await page.evaluate(async()=>{const storePath='/src/lib/stores/app-state.svelte.ts';const {appStore}=await import(/* @vite-ignore */ storePath);appStore.learningChapterIndex=0;appStore.startLearningMode('slide');});
 const chapterA=page.locator('.toc-ch').filter({has:page.locator('.toc-ch__title',{hasText:'Chương A'})});
 await chapterA.getByRole('button',{name:/Flashcard/}).click();await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
 const chapterB=page.locator('.toc-ch').filter({has:page.locator('.toc-ch__title',{hasText:'Chương B'})});
 if(await chapterB.locator('.toc-ch__toggle').getAttribute('aria-expanded')==='false')await chapterB.locator('.toc-ch__toggle').click();await chapterB.getByRole('button',{name:/Flashcard/}).click();
 const popup=page.getByRole('dialog',{name:'Học xong chương để mở ôn luyện'});await expect(popup).toBeVisible();await expect(page.getByRole('heading',{name:'Flashcard · Chương A',exact:true})).toBeVisible();await expect(popup).toContainText('chương b');await expect(popup).toContainText('Bài B');await popup.getByRole('button',{name:'Đóng',exact:true}).last().click();
 expect(await callsFor(page,'finish_or_pause_session')).toHaveLength(0);await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
 expect(await page.evaluate(async()=>{const path='/src/lib/stores/app-state.svelte.ts';return (await import(/* @vite-ignore */ path)).appStore.learningChapterIndex;})).toBe(0);
 await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);return new Promise(resolve=>{w.releaseChapterPause=()=>resolve({status:'ok',data:{id:a.sessionId,status:'paused'},database_generation_id:'fixture',data_revision:2});});}return original(c,a);};});
 await chapterB.getByRole('button',{name:/Flashcard/}).click();await popup.getByRole('button',{name:'Tiếp tục học',exact:true}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toMatchObject([{sessionId:'standalone-session',finish:false}]);
 expect(await page.evaluate(async()=>{const path='/src/lib/stores/app-state.svelte.ts';return (await import(/* @vite-ignore */ path)).appStore.learningChapterIndex;})).toBe(0);
 await page.evaluate(()=>(window as any).releaseChapterPause());await expect(page.getByRole('heading',{name:'Nội dung chương B'})).toBeVisible();await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);expect(await callsFor(page,'start_or_resume_session')).toHaveLength(1);
});

test('wave6 composition Enter does not select a global search result',async({page})=>{
 await openTopic(page);await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>c==='get_search_results'?{status:'ok',data:[{entity_id:'postfix-topic',topic_id:'postfix-topic',group_kind:'topic',title:'IME result',subtitle:'Topic'}],database_generation_id:'fixture',data_revision:1}:original(c,a);});
 await page.keyboard.press('Control+k');const input=page.getByPlaceholder(/Tìm trong kiến thức/);await input.fill('IME');await expect(page.getByRole('button',{name:/IME result/})).toBeVisible();await input.dispatchEvent('keydown',{key:'Enter',isComposing:true,bubbles:true});await expect(input).toBeVisible();await page.keyboard.press('Enter');await expect(input).toHaveCount(0);
});
test('wave6 child comparison modal blocks global shortcuts until closed',async({page})=>{
 await openTopic(page);await page.evaluate(async()=>{const path='/src/lib/stores/app-state.svelte.ts';const{appStore}=await import(/* @vite-ignore */ path);appStore.libraryEditorLessonId='lesson';});await page.getByRole('button',{name:'So sánh phiên bản',exact:true}).click();const modal=page.getByRole('dialog',{name:'So sánh thay đổi hiện tại'});await expect(modal).toBeVisible();await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toHaveCount(0);await expect(modal).toBeVisible();await page.keyboard.press('Escape');await expect(modal).toHaveCount(0);await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();
});
async function wave6OpenSessionMenu(page:Page,item:RegExp){await page.getByRole('button',{name:'Tùy chọn phiên học',exact:true}).click();await page.getByRole('menuitem',{name:item}).click();}
test('wave6 report popup keeps the learning controls locked until report refresh completes',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='report_content_issue'){w.postfixCalls.push([c,a]);return new Promise(resolve=>{w.releaseReport=()=>resolve({status:'ok',data:'issue-qa',database_generation_id:'fixture',data_revision:2});});}return original(c,a);};});
 await wave6OpenSessionMenu(page,/Đánh dấu nội dung cần kiểm tra/);const modal=page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'});await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect.poll(()=>callsFor(page,'report_content_issue')).toHaveLength(1);await expect(modal).toBeVisible();await expect(modal.getByRole('button',{name:'Lưu đánh dấu',exact:true})).toBeDisabled();await page.evaluate(()=>(window as any).releaseReport());await expect(modal).toHaveCount(0);
});
test('wave6 failed Finish returns the consumed foreground segment exactly once',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;let attempts=0;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);if(++attempts===1)return{status:'error',database_generation_id:'fixture',error:{code:'COMMIT_FAILED',message_key:'Could not save',retryable:true}};return{status:'ok',data:{...w.w6Session,status:'completed_partial',active_duration_ms:a.activeSegmentMs,result_summary:{planned_count:1,processed_count:0,completed_full:false}},database_generation_id:'fixture',data_revision:2};}const result=await original(c,a);if(c==='start_or_resume_session')w.w6Session=result.data;return result;};});
 await page.getByRole('button',{name:/Học tiếp/}).click();await page.getByTestId('flashcard-session-view').waitFor();await page.evaluate(()=>{const w=window as any;w.w6Now=Date.now()+5000;Date.now=()=>w.w6Now;});await wave6OpenSessionMenu(page,/Kết thúc phiên/);const modal=page.getByRole('dialog',{name:'Kết thúc phiên học?'});await modal.getByRole('button',{name:/Kết thúc phiên Chốt kết quả/}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(1);await expect(modal).toBeVisible();await modal.getByRole('button',{name:/Kết thúc phiên Chốt kết quả/}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(2);const calls=await callsFor(page,'finish_or_pause_session');expect(Number(calls[0].activeSegmentMs)).toBeGreaterThanOrEqual(5000);expect(calls[1].activeSegmentMs).toBe(calls[0].activeSegmentMs);await expect(modal).toHaveCount(0);
});
test('wave6 transport loss replays Finish using the same request and segment',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;let attempts=0;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);if(++attempts===1)throw new Error('Lost reply after commit');return{status:'ok',data:{...w.w6Session,status:'completed_partial',result_summary:{planned_count:1,processed_count:0,completed_full:false}},database_generation_id:'fixture',data_revision:2};}const result=await original(c,a);if(c==='start_or_resume_session')w.w6Session=result.data;return result;};});await page.getByRole('button',{name:/Học tiếp/}).click();await wave6OpenSessionMenu(page,/Kết thúc phiên/);const modal=page.getByRole('dialog',{name:'Kết thúc phiên học?'});await modal.getByRole('button',{name:/Kết thúc phiên Chốt kết quả/}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(2);const calls=await callsFor(page,'finish_or_pause_session');expect(calls[1]).toEqual(calls[0]);await expect(modal).toHaveCount(0);
});

test('wave6 locale changes refresh mapped metadata without translating the topic title',async({page})=>{
 await openTopic(page);await page.evaluate(async()=>{const path='/src/lib/stores/settings.svelte.ts';const{settingsStore}=await import(/* @vite-ignore */ path);settingsStore.values['appearance.locale']='en';});await expect(page.getByRole('button',{name:'Library',exact:true})).toBeVisible();await expect.poll(()=>page.evaluate(async()=>{const path='/src/lib/stores/app-state.svelte.ts';return(await import(/* @vite-ignore */ path)).appStore.topics[0]?.quickActionLabel;})).toBe('Start learning');await expect(page.getByRole('heading',{name:'Chủ đề hồi quy',exact:true})).toBeVisible();
 await page.evaluate(async()=>{const path='/src/lib/stores/settings.svelte.ts';const{settingsStore}=await import(/* @vite-ignore */ path);settingsStore.values['appearance.locale']='vi';});await expect(page.getByRole('button',{name:'Thư viện',exact:true})).toBeVisible();await expect.poll(()=>page.evaluate(async()=>{const path='/src/lib/stores/app-state.svelte.ts';return(await import(/* @vite-ignore */ path)).appStore.topics[0]?.quickActionLabel;})).toBe('Bắt đầu học');
});

test('wave6 uncertain Finish keeps its operation until an explicit retry confirms the receipt',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;let attempts=0;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);if(++attempts<=2)throw new Error('Transport unavailable');return{status:'ok',data:{...w.w6Session,status:'completed_partial',result_summary:{planned_count:1,processed_count:0,completed_full:false}},database_generation_id:'fixture',data_revision:2};}const result=await original(c,a);if(c==='start_or_resume_session')w.w6Session=result.data;return result;};});await page.getByRole('button',{name:/Học tiếp/}).click();await wave6OpenSessionMenu(page,/Kết thúc phiên/);const modal=page.getByRole('dialog',{name:'Kết thúc phiên học?'});const finish=modal.getByRole('button',{name:/Kết thúc phiên Chốt kết quả/});await finish.click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(2);await expect(modal).toBeVisible();await expect(modal.getByRole('button',{name:/Lưu và học tiếp sau/})).toBeDisabled();await expect(modal.getByRole('button',{name:'Đóng',exact:true})).toBeDisabled();await expect(finish).toBeEnabled();await finish.click();await expect(modal).toHaveCount(0);const calls=await callsFor(page,'finish_or_pause_session');expect(calls).toHaveLength(3);expect(calls[2]).toEqual(calls[0]);
});
test('wave6 generation reset retires a pending Finish without applying its late result',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);return new Promise(resolve=>{w.releaseResetFinish=()=>resolve({status:'ok',data:{id:a.sessionId,status:'completed_partial'},database_generation_id:'fixture',data_revision:2});});}return original(c,a);};});await page.getByRole('button',{name:/Học tiếp/}).click();await wave6OpenSessionMenu(page,/Kết thúc phiên/);const modal=page.getByRole('dialog',{name:'Kết thúc phiên học?'});await modal.getByRole('button',{name:/Kết thúc phiên Chốt kết quả/}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(1);
 await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await original(c,a);res.database_generation_id='fixture2';if(c==='bootstrap_app')res.data.database_generation_id='fixture2';return res;};w.postfixCallbacks[w.postfixListeners['knowledge://domain-event']]({payload:{event_id:'reset-finish',event_type:'data.restored',database_generation_id:'fixture2',data_revision:0,sequence:0,payload:{previous_generation:'fixture'}}});w.releaseResetFinish();});await expect(modal).toHaveCount(0);await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);expect(await callsFor(page,'finish_or_pause_session')).toHaveLength(1);await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();await page.keyboard.press('Escape');await page.evaluate(async()=>{const p='/src/lib/stores/app-state.svelte.ts';(await import(/* @vite-ignore */ p)).appStore.openTopicDetail('postfix-topic');});await page.getByRole('button',{name:/Học tiếp/}).click();await expect(page.getByRole('button',{name:'Hiện đáp án mặt sau',exact:true})).toBeEnabled();
});


test('wave6 review: committed report with failed session refresh cannot unlock the obsolete session',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await page.getByTestId('flashcard-session-view').waitFor();await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='report_content_issue'){w.postfixCalls.push([c,a]);return{status:'ok',data:'reported',database_generation_id:'fixture',data_revision:2};}if(c==='start_or_resume_session')throw new Error('Refresh unavailable');return original(c,a);};});await wave6OpenSessionMenu(page,/Đánh dấu nội dung cần kiểm tra/);await page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'}).getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect.poll(()=>callsFor(page,'report_content_issue')).toHaveLength(1);await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);await expect(page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'})).toHaveCount(0);expect(await callsFor(page,'report_content_issue')).toHaveLength(1);
});

test('wave6 review: generation reset during a report allows a new session to flip',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='report_content_issue'){w.postfixCalls.push([c,a]);return new Promise(resolve=>{w.releaseResetReport=()=>resolve({status:'ok',data:'old-report',database_generation_id:'fixture',data_revision:2});});}return original(c,a);};});await wave6OpenSessionMenu(page,/Đánh dấu nội dung cần kiểm tra/);await page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'}).getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect.poll(()=>callsFor(page,'report_content_issue')).toHaveLength(1);
 await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await original(c,a);res.database_generation_id='fixture2';if(c==='bootstrap_app')res.data.database_generation_id='fixture2';return res;};w.postfixCallbacks[w.postfixListeners['knowledge://domain-event']]({payload:{event_id:'reset-report',event_type:'data.restored',database_generation_id:'fixture2',data_revision:0,sequence:0,payload:{previous_generation:'fixture'}}});w.releaseResetReport();});await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);await page.evaluate(async()=>{const p='/src/lib/stores/app-state.svelte.ts';(await import(/* @vite-ignore */ p)).appStore.openTopicDetail('postfix-topic');});await page.getByRole('button',{name:/Học tiếp/}).click();await expect(page.getByRole('button',{name:'Hiện đáp án mặt sau',exact:true})).toBeEnabled();
});


test('rv6 invalid topic queue offers Finish rather than creating another session',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,original=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const result=await original(c,a);if(c==='start_or_resume_session'){w.rv6Blocked={...result.data,items:result.data.items.map((i:any)=>({...i,phase:'invalidated',public_payload:{template_id:'G-T04',unavailable_reason:'invalid_completion_payload'}}))};return{status:'error',database_generation_id:'fixture',error:{code:'NO_ELIGIBLE_CONTENT',message_key:'Blocked',retryable:false,details:{blocked_session:w.rv6Blocked}}};}if(c==='finish_or_pause_session')return{status:'ok',database_generation_id:'fixture',data_revision:2,data:{...w.rv6Blocked,status:'completed_partial',result_summary:{planned_count:1,processed_count:0,completed_full:false}}};return result;};});
 await page.getByRole('button',{name:/Học tiếp/}).click();const modal=page.getByRole('dialog',{name:'Kết thúc phiên học?'});await expect(modal).toBeVisible();await modal.getByRole('button',{name:/Kết thúc phiên Chốt kết quả/}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(1);expect(await callsFor(page,'start_or_resume_session')).toHaveLength(1);
});

async function rv6TimedReport(page:Page,options:{lost?:number;failRefresh?:boolean;failReport?:boolean;conflict?:boolean}={}) {
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await page.getByTestId('flashcard-session-view').waitFor();
 await page.evaluate((options)=>{
  const w=window as any,original=w.__TAURI_INTERNALS__.invoke;const now=Date.now()+5000;Date.now=()=>now;let attempts=0,refreshFailed=false;
  w.rv6Durable=0;w.rv6IssueCount=0;const receipts=new Map<string,string>();
  w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
   if(c==='report_content_issue'){
    w.postfixCalls.push([c,a]);attempts++;
    if(options.conflict&&attempts===1)return{status:'error',database_generation_id:'fixture',error:{code:'SESSION_VERSION_CONFLICT',message_key:'Version changed',retryable:true}};
    if(options.failReport&&attempts===1)return{status:'error',database_generation_id:'fixture',error:{code:'COMMIT_FAILED',message_key:'Not committed',retryable:true}};
    if(!receipts.has(a.requestId)){w.rv6IssueCount++;if(a.timeContext)w.rv6Durable=Math.max(w.rv6Durable,a.timeContext.durationBaseMs+a.timeContext.activeSegmentMs);receipts.set(a.requestId,'issue-timed');}
    if(attempts<=(options.lost??0))throw new Error('Lost report response');
    return{status:'ok',data:receipts.get(a.requestId),database_generation_id:'fixture',data_revision:2};
   }
   if(c==='start_or_resume_session'){
    if(options.failRefresh&&!refreshFailed){refreshFailed=true;throw new Error('Refresh failed after commit');}
    const result=await original(c,a);result.data.active_duration_ms=w.rv6Durable;result.data.session_version=3;return result;
   }
   if(c==='finish_or_pause_session'){w.postfixCalls.push([c,a]);w.rv6Durable+=a.activeSegmentMs;return{status:'ok',data:{id:a.sessionId,status:'completed_partial',active_duration_ms:w.rv6Durable,result_summary:{planned_count:1,processed_count:0,completed_full:false}},database_generation_id:'fixture',data_revision:3};}
   return original(c,a);
  };
 },options);
 await wave6OpenSessionMenu(page,/Đánh dấu nội dung cần kiểm tra/);return page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'});
}
async function rv6Finish(page:Page){await wave6OpenSessionMenu(page,/Kết thúc phiên/);await page.getByRole('dialog',{name:'Kết thúc phiên học?'}).getByRole('button',{name:/Kết thúc phiên Chốt kết quả/}).click();await expect.poll(()=>callsFor(page,'finish_or_pause_session')).toHaveLength(1);}
test('rv6 report time survives a failed refresh and same-session resume',async({page})=>{
 const modal=await rv6TimedReport(page,{failRefresh:true});await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);
 await page.evaluate(async()=>{const p='/src/lib/stores/app-state.svelte.ts';(await import(/* @vite-ignore */ p)).appStore.openTopicDetail('postfix-topic');});await page.getByRole('button',{name:/Học tiếp/}).click();await page.getByTestId('flashcard-session-view').waitFor();await rv6Finish(page);
 expect(await page.evaluate(()=>(window as any).rv6Durable)).toBeGreaterThanOrEqual(5000);expect(await callsFor(page,'report_content_issue')).toHaveLength(1);
});
test('rv6 report followed by Finish bills the segment once',async({page})=>{
 const modal=await rv6TimedReport(page);await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal).toHaveCount(0);await rv6Finish(page);const duration=await page.evaluate(()=>(window as any).rv6Durable);expect(duration).toBeGreaterThanOrEqual(5000);expect(duration).toBeLessThan(6000);
});
test('rv6 uncertain report retries its frozen receipt without unlocking learning',async({page})=>{
 const modal=await rv6TimedReport(page,{lost:2});await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect.poll(()=>callsFor(page,'report_content_issue')).toHaveLength(2);await expect(modal).toBeVisible();await expect(modal.getByRole('button',{name:'Đóng',exact:true})).toBeDisabled();await expect(modal.getByRole('checkbox')).toBeDisabled();await modal.getByRole('button',{name:'Thử lại',exact:true}).click();await expect(modal).toHaveCount(0);
 const calls=await callsFor(page,'report_content_issue');expect(calls).toHaveLength(3);expect(calls[1]).toEqual(calls[0]);expect(calls[2]).toEqual(calls[0]);expect(await page.evaluate(()=>(window as any).rv6IssueCount)).toBe(1);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBeGreaterThanOrEqual(5000);
});
test('rv6 definitive report failure restores the consumed segment for retry',async({page})=>{
 const modal=await rv6TimedReport(page,{failReport:true});await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect.poll(()=>callsFor(page,'report_content_issue')).toHaveLength(1);await expect(modal.getByRole('button',{name:'Lưu đánh dấu',exact:true})).toBeEnabled();await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal).toHaveCount(0);
 const calls=await callsFor(page,'report_content_issue');expect(calls).toHaveLength(2);expect(calls[0].requestId).not.toBe(calls[1].requestId);expect((calls[1].timeContext as any)?.activeSegmentMs).toBe((calls[0].timeContext as any)?.activeSegmentMs);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBeGreaterThanOrEqual(5000);expect(await page.evaluate(()=>(window as any).rv6IssueCount)).toBe(1);
});


test('rv6 report conflict refreshes the same session but waits for an explicit retry',async({page})=>{
 const modal=await rv6TimedReport(page,{conflict:true});await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal.getByRole('button',{name:'Thử lại',exact:true})).toBeEnabled();expect(await callsFor(page,'report_content_issue')).toHaveLength(1);await modal.getByRole('button',{name:'Thử lại',exact:true}).click();await expect(modal).toHaveCount(0);const calls=await callsFor(page,'report_content_issue');expect(calls).toHaveLength(2);expect(calls[0].requestId).not.toBe(calls[1].requestId);expect((calls[1].timeContext as any).expectedSessionVersion).toBe(3);expect((calls[1].timeContext as any).activeSegmentMs).toBe((calls[0].timeContext as any).activeSegmentMs);expect(await page.evaluate(()=>(window as any).rv6IssueCount)).toBe(1);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBeGreaterThanOrEqual(5000);
});

test('rv6 review: terminal CAS conflict retires the report operation',async({page})=>{
 const modal=await rv6TimedReport(page,{conflict:true});
 await page.evaluate(()=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await previous(c,a);if(c==='start_or_resume_session'){res.data.status='completed_partial';res.data.lease_id=null;}return res;};});
 await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();
 await expect(modal).toHaveCount(0);await expect(page.getByRole('heading',{name:'Hoàn thành phiên ghi nhớ'})).toBeVisible();await expect(page.getByRole('button',{name:'Học tập',exact:true})).toBeEnabled();expect(await callsFor(page,'report_content_issue')).toHaveLength(1);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBe(0);
});

test('rv6 review: neutral report without skip preserves the back face',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await previous(c,a);if(c==='start_or_resume_session'){res.data.items[0].phase='back';res.data.items[0].public_payload.definition='Visible definition';}if(c==='report_content_issue')res.data='issue';return res;};});
 await page.getByRole('button',{name:/Học tiếp/}).click();const reveal=page.getByRole('button',{name:'Hiện đáp án mặt sau',exact:true});await expect(reveal).toHaveCount(0);
 await wave6OpenSessionMenu(page,/Đánh dấu nội dung cần kiểm tra/);const modal=page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'});
 await modal.getByRole('checkbox').uncheck();await modal.getByText('Lỗi hiển thị',{exact:true}).click();await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal).toHaveCount(0);
 await expect(reveal).toHaveCount(0);await expect(page.getByRole('button',{name:'Xem câu hỏi mặt trước',exact:true})).toBeVisible();
});

test('rv6 review: Reveal retires capped idle before the next timed report',async({page})=>{
 await openTopic(page,'standalone');await page.getByRole('button',{name:/Học tiếp/}).click();await page.getByTestId('flashcard-session-view').waitFor();
 await page.evaluate(async()=>{const w=window as any,p='/src/lib/stores/app-state.svelte.ts';const{appStore}=await import(/* @vite-ignore */ p);const snapshot=JSON.parse(JSON.stringify(appStore.activeSession));w.rv6Now=Date.now()+600000;Date.now=()=>w.rv6Now;w.rv6Durable=0;const original=w.__TAURI_INTERNALS__.invoke;
  w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
   if(c==='reveal_flashcard'){w.postfixCalls.push([c,a]);w.rv6Durable=300000;snapshot.active_duration_ms=300000;snapshot.session_version=2;snapshot.items[0].phase='back';snapshot.items[0].public_payload.definition='Definition';return{status:'ok',data:snapshot,database_generation_id:'fixture',data_revision:2};}
   if(c==='report_content_issue'){w.postfixCalls.push([c,a]);const timing=a.timeContext;w.rv6Durable+=Math.min(300000,Math.max(0,timing.durationBaseMs+timing.activeSegmentMs-w.rv6Durable));return{status:'ok',data:'issue',database_generation_id:'fixture',data_revision:3};}
   if(c==='start_or_resume_session')return{status:'ok',data:{...snapshot,active_duration_ms:w.rv6Durable,session_version:4},database_generation_id:'fixture',data_revision:4};return original(c,a);
  };
 });await page.getByRole('button',{name:'Hiện đáp án mặt sau',exact:true}).click();await expect(page.getByRole('button',{name:'Xem câu hỏi mặt trước',exact:true})).toBeVisible();await page.evaluate(()=>(window as any).rv6Now+=1000);
 await wave6OpenSessionMenu(page,/Đánh dấu nội dung cần kiểm tra/);const modal=page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'});await modal.getByRole('checkbox').uncheck();await modal.getByText('Lỗi hiển thị',{exact:true}).click();await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal).toHaveCount(0);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBe(301000);
});


for(const outcome of ['invalidated','archived','replacement','missing','blocked','revision','phase','entity','unavailable','unknown-error']) {
 test(`rv7 recovery: ${outcome} retires the rejected report safely`,async({page})=>{
  const modal=await rv6TimedReport(page,{conflict:true});
  await page.evaluate((outcome)=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
   const res=await previous(c,a);if(c!=='start_or_resume_session')return res;
   if(outcome==='missing'||outcome==='unknown-error')return{status:'error',database_generation_id:'fixture',error:{code:outcome==='missing'?'SESSION_NOT_FOUND':'UNEXPECTED_PROTOCOL_ERROR',message_key:'Unavailable recovery',retryable:outcome!=='missing'}};
   if(outcome==='blocked')return{status:'error',database_generation_id:'fixture',error:{code:'NO_ELIGIBLE_CONTENT',message_key:'Blocked',retryable:false,details:{blocked_session:{...res.data,status:'paused',lease_id:null}}}};
   if(outcome==='invalidated'||outcome==='archived'){res.data.status=outcome;res.data.lease_id=null;}
   if(outcome==='replacement')res.data.id='different-session';
   if(outcome==='revision')res.data.items[0].revision_id='changed-revision';
   if(outcome==='phase')res.data.items[0].phase='resolved';
   if(outcome==='entity')res.data.items[0].entity_id='different-entity';
   if(outcome==='unavailable')res.data.items[0].public_payload={unavailable_reason:'invalid_completion_payload'};
   return res;
  };},outcome);
  await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal).toHaveCount(0);await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);expect(await callsFor(page,'report_content_issue')).toHaveLength(1);expect(await callsFor(page,'finish_or_pause_session')).toHaveLength(0);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBe(0);
  await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();
 });
}
for(const failure of ['READ_FAILED','COMMIT_FAILED','INTERNAL_LOCK_ERROR','ACTIVE_JOB_CONFLICT','READ_ONLY_MODE','STORAGE_UNAVAILABLE','INTERNAL_ERROR','transport']) {
 test(`rv7 recovery: temporary ${failure} retains the exact refresh receipt and study segment`,async({page})=>{
  const modal=await rv6TimedReport(page,{conflict:true});
  await page.evaluate((failure)=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;let count=0;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
   const res=await previous(c,a);if(c==='start_or_resume_session'&&++count===1){if(failure==='transport')throw new Error('Refresh unavailable');return{status:'error',database_generation_id:'fixture',error:{code:failure,message_key:'Temporary refresh failure',retryable:true}};}return res;
  };},failure);
  await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal.getByRole('button',{name:'Thử lại',exact:true})).toBeEnabled();await expect(modal.getByRole('button',{name:'Hủy',exact:true})).toBeDisabled();expect(await callsFor(page,'report_content_issue')).toHaveLength(1);
  await modal.getByRole('button',{name:'Thử lại',exact:true}).click();await expect(modal.getByRole('button',{name:'Thử lại',exact:true})).toBeEnabled();expect(await callsFor(page,'report_content_issue')).toHaveLength(1);
  const refresh=(await callsFor(page,'start_or_resume_session')).slice(1);expect(refresh).toHaveLength(2);expect(refresh[0]).toEqual(refresh[1]);expect(refresh[0].resumeOnly).toBe(true);
  await modal.getByRole('button',{name:'Thử lại',exact:true}).click();await expect(modal).toHaveCount(0);const reports=await callsFor(page,'report_content_issue');expect(reports).toHaveLength(2);expect(reports[1].requestId).not.toBe(reports[0].requestId);expect((reports[1].timeContext as any).activeSegmentMs).toBe((reports[0].timeContext as any).activeSegmentMs);expect(await page.evaluate(()=>(window as any).rv6IssueCount)).toBe(1);
 });
}


test('rv7 recovery: late strict refresh cannot survive a database generation reset',async({page})=>{
 const modal=await rv6TimedReport(page,{conflict:true});
 await page.evaluate(()=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await previous(c,a);if(c==='start_or_resume_session')return new Promise(resolve=>{w.releaseRv7Refresh=()=>resolve(res);});return res;};});
 await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect.poll(()=>page.evaluate(()=>typeof(window as any).releaseRv7Refresh)).toBe('function');
 await page.evaluate(()=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{const res=await previous(c,a);res.database_generation_id='fixture2';if(c==='bootstrap_app')res.data.database_generation_id='fixture2';return res;};w.postfixCallbacks[w.postfixListeners['knowledge://domain-event']]({payload:{event_id:'rv7-reset-refresh',event_type:'data.restored',database_generation_id:'fixture2',data_revision:0,sequence:0,payload:{previous_generation:'fixture'}}});w.releaseRv7Refresh();});
 await expect(modal).toHaveCount(0);await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);expect(await callsFor(page,'report_content_issue')).toHaveLength(1);await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();
});

test('rv7 recovery: an unchanged resolved occurrence remains reportable after a conflict',async({page})=>{
 await openTopic(page,'standalone');await page.evaluate(()=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;let reports=0;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
  if(c==='report_content_issue'){w.postfixCalls.push([c,a]);if(++reports===1)return{status:'error',database_generation_id:'fixture',error:{code:'SESSION_VERSION_CONFLICT',message_key:'Changed version',retryable:true}};return{status:'ok',database_generation_id:'fixture',data_revision:2,data:'reported-resolved'};}
  const res=await previous(c,a);if(c==='start_or_resume_session'){res.data.items[0].phase='resolved';res.data.items[0].latest_outcome='correct';res.data.items[0].first_outcome='correct';res.data.session_version=3;}return res;
 };});
 await page.getByRole('button',{name:/Học tiếp/}).click();await wave6OpenSessionMenu(page,/Đánh dấu nội dung cần kiểm tra/);const modal=page.getByRole('dialog',{name:'Đánh dấu nội dung cần kiểm tra'});await modal.getByRole('checkbox').uncheck();await modal.getByText('Lỗi hiển thị',{exact:true}).click();await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal.getByRole('button',{name:'Thử lại',exact:true})).toBeEnabled();await modal.getByRole('button',{name:'Thử lại',exact:true}).click();await expect(modal).toHaveCount(0);expect(await callsFor(page,'report_content_issue')).toHaveLength(2);const starts=await callsFor(page,'start_or_resume_session');expect(starts.slice(1).every(call=>call.resumeOnly===true)).toBe(true);
});


test('rv7 review: definitive occurrence revision conflict retires without refunding old study time',async({page})=>{
 const modal=await rv6TimedReport(page);
 await page.evaluate(()=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{if(c==='report_content_issue'){w.postfixCalls.push([c,a]);return{status:'error',database_generation_id:'fixture',error:{code:'REVISION_CONFLICT',message_key:'The shown revision changed',retryable:false}};}return previous(c,a);};});
 await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal).toHaveCount(0);await expect(page.getByTestId('flashcard-session-view')).toHaveCount(0);expect(await callsFor(page,'report_content_issue')).toHaveLength(1);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBe(0);
 await page.evaluate(async()=>{const p='/src/lib/stores/app-state.svelte.ts';(await import(/* @vite-ignore */ p)).appStore.openTopicDetail('postfix-topic');});await page.getByRole('button',{name:/Học tiếp/}).click();await expect(page.getByRole('button',{name:'Hiện đáp án mặt sau',exact:true})).toBeEnabled();await rv6Finish(page);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBe(0);
});


for(const defect of ['missing-version','unsafe-version','blank-lease','terminal-duration','terminal-items']) {
 test(`rv7 review: malformed ${defect} refresh is retired before report dispatch`,async({page})=>{
  const modal=await rv6TimedReport(page,{conflict:true});
  await page.evaluate((defect)=>{const w=window as any,previous=w.__TAURI_INTERNALS__.invoke;w.__TAURI_INTERNALS__.invoke=async(c:string,a:any)=>{
   if(c==='report_content_issue'&&a.timeContext?.expectedSessionVersion===undefined)throw new Error('Native argument decode rejected missing i64');
   const res=await previous(c,a);if(c!=='start_or_resume_session')return res;
   if(defect==='missing-version')delete res.data.session_version;
   if(defect==='unsafe-version')res.data.session_version=Number.MAX_SAFE_INTEGER+1;
   if(defect==='blank-lease')res.data.lease_id='   ';
   if(defect.startsWith('terminal-')){res.data.status='completed_partial';res.data.lease_id=null;if(defect==='terminal-duration')delete res.data.active_duration_ms;else delete res.data.items;}
   return res;
  };},defect);
  await modal.getByRole('button',{name:'Lưu đánh dấu',exact:true}).click();await expect(modal).toHaveCount(0);await expect(page.getByRole('button',{name:'Tùy chọn phiên học',exact:true})).toHaveCount(0);expect(await callsFor(page,'report_content_issue')).toHaveLength(1);expect(await page.evaluate(()=>(window as any).rv6Durable)).toBe(0);await page.keyboard.press('Control+k');await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();
 });
}
