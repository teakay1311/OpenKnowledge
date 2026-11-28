import { afterEach, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import LearningPopups from '../../src/components/learning/LearningPopups.svelte';
import ImportDialogs from '../../src/components/common/ImportDialogs.svelte';
import GameTemplateRenderer from '../../src/components/templates/GameTemplateRenderer.svelte';
import { gameRawFromRound } from '../../src/lib/content/payloads';
import { settingsStore } from '../../src/lib/stores/settings.svelte';
import TopicContentTabs from '../../src/components/library/TopicContentTabs.svelte';
import TopicDetailPage from '../../src/components/library/TopicDetailPage.svelte';
import LibraryListPage from '../../src/components/library/LibraryListPage.svelte';
import ResultAndTotalViews from '../../src/components/learning/ResultAndTotalViews.svelte';
import SlideSessionView from '../../src/components/learning/SlideSessionView.svelte';
import { FIXTURE_TOPICS, FIXTURE_FOLDERS } from '../../src/lib/fixtures/app.fixture';
import { appStore } from '../../src/lib/stores/app-state.svelte';
import LessonEditorPage from '../../src/components/library/LessonEditorPage.svelte';
import SettingsRoot from '../../src/SettingsRoot.svelte';
import { toastStore } from '../../src/lib/stores/toast.svelte';

afterEach(async () => { await settingsStore.update('appearance.locale', 'vi'); });

it('wave4: Flashcard options use card units without changing values', () => {
  render(LearningPopups, { spec: 'POP-28', sessionMode: 'flashcard' });
  const select = screen.getByLabelText('Số thẻ');
  expect(select).toHaveTextContent('5 thẻ');
  expect(select).toHaveTextContent('20 thẻ');
});

it('wave4: import prompt cannot close while its request is pending', async () => {
  let resolve!: () => void;
  const pending = new Promise<void>(done => { resolve = done; });
  const close = vi.fn();
  render(ImportDialogs, { kind: 'POP-03', onClose: close, onAction: () => pending });
  await fireEvent.click(screen.getByRole('button', { name: 'Bỏ qua' }));
  await fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
  expect(close).not.toHaveBeenCalled();
  resolve();
});

it('wave4: G-T03 serialization does not duplicate a fallback correct option', () => {
  const raw = gameRawFromRound({templateId:'G-T03',roundLabel:'Round',question:'Q',correctId:'',options:[{id:'a',text:'A'},{id:'b',text:'B'}],explanation:''});
  expect(raw.split('\n')).toHaveLength(2);
});

it('wave4: matching wrong count survives the same round becoming resolved', async () => {
  const view = render(GameTemplateRenderer, {roundKey:'round',data:{templateId:'G-T01',roundLabel:'Round',pairs:[{id:'a',left:'Alpha',right:'First'},{id:'b',left:'Beta',right:'Second'}]},onSubmitAction:vi.fn().mockResolvedValue(true)});
  await fireEvent.click(screen.getByRole('button',{name:'Alpha'}));
  await fireEvent.click(screen.getByRole('button',{name:'Second'}));
  expect(screen.getByText(/Số lần ghép sai: 1/)).toBeVisible();
  await view.rerender({mode:'after'});
  expect(screen.getByText(/Số lần ghép sai: 1/)).toBeVisible();
});

it.each(['flashcards','qa'] as const)('wave4: %s search supports Vietnamese without accents', async tab => {
 const topic=structuredClone(FIXTURE_TOPICS[0]);
 topic.flashcards[0].frontPrompt='Định nghĩa phép biến đổi';topic.questions[0].question='Định nghĩa phép biến đổi';
 render(TopicContentTabs,{tab,topic,onStartStudy:vi.fn(),onOpenPopup:vi.fn()});
 await fireEvent.input(screen.getByRole('searchbox'),{target:{value:'dinh nghia phep bien doi'}});
 expect(screen.getByText('Định nghĩa phép biến đổi')).toBeVisible();
});

it('wave4: source missing state is visible in English without changing the source', async()=>{
 await settingsStore.update('appearance.locale','en');const topic=structuredClone(FIXTURE_TOPICS[0]);topic.sources[0].status='missing';topic.sources[0].pageCount=12;
 render(TopicDetailPage,{topic,onBack:vi.fn(),onSelectSubTab:vi.fn(),onToggleAdvanced:vi.fn(),onStartStudy:vi.fn(),onAddDocument:vi.fn(),onOpenSourceViewer:vi.fn(),onOpenReviewPanel:vi.fn(),onOpenLessonEditor:vi.fn(),onOpenPopup:vi.fn()});
 expect(screen.getByText(/12 pages · Source unavailable/)).toBeVisible();expect(topic.sources[0].status).toBe('missing');
});

it('wave4: progress details describe completion and do not promise a static review action',()=>{
 render(ResultAndTotalViews,{view:'result-progress',variant:'slide',topic:structuredClone(FIXTURE_TOPICS[0]),detailOpen:true});
 expect(screen.queryByText(/Đúng · Xem lại|Sai · Xem lại/)).toBeNull();
 expect(screen.getAllByText('Hoàn thành').length).toBeGreaterThan(0);
});

it('wave4: bulk Move retains selection until a successful parent reset', async()=>{
 const topics=structuredClone(FIXTURE_TOPICS);const move=vi.fn();const view=render(LibraryListPage,{topics,folders:FIXTURE_FOLDERS,layout:appStore.layout,initialSelectedIds:topics.slice(0,2).map(t=>t.id),onOpenTopic:vi.fn(),onQuickAction:vi.fn(),onOpenCreateTopic:vi.fn(),onOpenCreateFolder:vi.fn(),onOpenFolderManager:vi.fn(),onTopicMenuAction:vi.fn(),onBulkAction:move});
 await fireEvent.click(screen.getByRole('button',{name:'Di chuyển'}));
 expect(move).toHaveBeenCalledWith('move',topics.slice(0,2).map(t=>t.id));
 expect(screen.getByRole('region',{name:'Thao tác nhiều chủ đề'})).toBeVisible();
 await view.rerender({selectionReset:1});expect(screen.queryByRole('region',{name:'Thao tác nhiều chủ đề'})).toBeNull();
});

it('wave4: summary counter cannot open the previous lesson slide navigation',()=>{
 const toggle=vi.fn();render(SlideSessionView,{mode:'summary',slides:[],onToggleNav:toggle});
 expect(screen.getByRole('button',{name:'Mở danh sách slide'})).toBeDisabled();
});

it('wave4: compare keeps the published title with its published content instead of the draft title', async()=>{
 render(LessonEditorPage,{entityId:'slide',initialTitle:'Draft title',initialMarkdown:'Draft body',publishedTitle:'Published title',publishedMarkdown:'Published body',layout:appStore.layout,onBack:vi.fn(),onSaveDraft:vi.fn(),onApply:vi.fn(),onOpenSourceRef:vi.fn(),onCompareVersion:vi.fn()});
 await fireEvent.click(screen.getByRole('button',{name:'So sánh phiên bản'}));
 const dialog=screen.getByRole('dialog',{name:'So sánh thay đổi hiện tại'});
 expect(dialog).toHaveTextContent('Bản đang lưu · Published title');expect(dialog).toHaveTextContent('Published body');
 expect(dialog).toHaveTextContent('Bản đang soạn · Draft title');
});

it('wave4: embedded Settings delegates toast rendering to its host',()=>{
 toastStore.push({title:'QA toast',variant:'info'});
 const {container}=render(SettingsRoot,{embedded:true});
 expect(container.querySelectorAll('.k-toast-host')).toHaveLength(0);
});

import SmartImportModal from '../../src/components/common/SmartImportModal.svelte';
import { tick } from 'svelte';
it('wave5: import cannot open AI Settings while submission owns handles',async()=>{
 let done!:()=>void;const pending=new Promise<void>(r=>done=r);const open=vi.fn();render(SmartImportModal,{folders:FIXTURE_FOLDERS,onAddFiles:vi.fn(),onOpenAiSettings:open,onSubmit:()=>pending,onClose:vi.fn()});
 await fireEvent.click(screen.getByRole('button',{name:'Nhập tài liệu'}));const ai=screen.getByRole('button',{name:'AI Offline'});expect(ai).toBeDisabled();await fireEvent.click(ai);expect(open).not.toHaveBeenCalled();done();await tick();
});
it('wave5: order controls are frozen until the pending grade completes',async()=>{
 let done!:(ok:boolean)=>void;const pending=new Promise<boolean>(r=>done=r);render(GameTemplateRenderer,{roundKey:'order-pending',data:{templateId:'G-T02',roundLabel:'Order',instruction:'Order the steps',steps:[{id:'a',text:'One',correctIndex:0},{id:'b',text:'Two',correctIndex:1}]},onSubmitAction:()=>pending});
 await fireEvent.click(screen.getByRole('button',{name:'Kiểm tra'}));expect(screen.getAllByRole('button',{name:'Di chuyển xuống'})[0]).toBeDisabled();expect(screen.getByRole('button',{name:'Đặt lại'})).toBeDisabled();done(false);await tick();
});
it('wave5: total review uses only authoritative eligible items',()=>{
 const topic=structuredClone(FIXTURE_TOPICS[0]);for(const x of [...topic.flashcards,...topic.questions,...(topic.games??[])])Object.assign(x,{practiceEligible:false});render(ResultAndTotalViews,{view:'total-review',topic,onStartPractice:vi.fn()});
 expect(screen.getByRole('button',{name:/Ôn Flashcard/})).toBeDisabled();expect(screen.getByRole('button',{name:/Kiểm tra tổng hợp/})).toBeDisabled();expect(screen.getByRole('button',{name:/Mini Game tổng hợp/})).toBeDisabled();
});
it('wave5: reading result summary counts completion rather than correctness',()=>{
 const {container}=render(ResultAndTotalViews,{view:'result-progress',variant:'slide',topic:structuredClone(FIXTURE_TOPICS[0]),detailOpen:true});expect(container.querySelector('.res-detail__bar')).not.toHaveTextContent(/Đúng|Sai/);
});
it.each(['POP-05','POP-05-quit'] as const)('wave5: %s waits for its single request before allowing confirm again',async kind=>{
 let done!:()=>void;const pending=new Promise<void>(r=>done=r);const action=vi.fn(()=>pending);const {container}=render(ImportDialogs,{kind,onAction:action,onClose:vi.fn()});const buttons=container.querySelectorAll('button');const confirm=buttons[buttons.length-1] as HTMLButtonElement;
 await fireEvent.click(confirm);await fireEvent.click(confirm);expect(action).toHaveBeenCalledTimes(1);expect(confirm).toBeDisabled();done();await tick();
});

import ModalDialog from '../../src/components/primitives/ModalDialog.svelte';
it('wave5: Escape from body closes only the top dialog and respects busy',async()=>{
 const lower=vi.fn(),upper=vi.fn();render(ModalDialog,{title:'Lower',onClose:lower});const top=render(ModalDialog,{title:'Upper',closeDisabled:true,onClose:upper});
 await fireEvent.keyDown(window,{key:'Escape'});expect(lower).not.toHaveBeenCalled();expect(upper).not.toHaveBeenCalled();
 await top.rerender({closeDisabled:false});await fireEvent.keyDown(window,{key:'Escape'});expect(upper).toHaveBeenCalledTimes(1);expect(lower).not.toHaveBeenCalled();
});
it('wave5: completion game tokens and reset are frozen during grade',async()=>{
 let done!:(ok:boolean)=>void;const pending=new Promise<boolean>(r=>done=r);
 const {container}=render(GameTemplateRenderer,{roundKey:'complete-pending',data:{templateId:'G-T04',roundLabel:'Complete',sentenceParts:['Use ','.'],blanks:[{id:'b1',expectedTokenId:'t1'}],wordBank:[{id:'t1',text:'Prompt'},{id:'t2',text:'Other'}],explanation:''},onSubmitAction:()=>pending});
 await fireEvent.click(screen.getByRole('button',{name:'Prompt'}));await fireEvent.click(screen.getByRole('button',{name:'Kiểm tra'}));
 for(const selector of ['[data-action-id="GC-01"]','[data-action-id="GC-02"]'])for(const button of container.querySelectorAll(selector))expect(button).toBeDisabled();
 expect(container.querySelector('[data-action-id="GC-04"]')).toBeDisabled();done(false);await tick();
});

import { mapTopicProjectionToTopicItem, type TopicProjection } from '../../src/lib/ipc/commands';
it('wave5: linked cloze mapping finds a complete assignment without replacing the custom bank',()=>{
 const projection:TopicProjection={id:'t',folder_id:'f',folder_name:'F',title:'Topic',description:'',kind:'standalone_practice',metadata_rev:1,completed_lessons:0,valid_lessons:0,readiness:'ready',open_issue_count:0,sources:[],issues:[],entities:[
 {id:'q',kind:'question',template_id:'Q-T04',sort_order:0,current_revision_id:'qr',status:'valid',title:'Question',completed:false,practice_eligible:true,payload:{template_id:'Q-T04',text:'{{blank:b1}} + {{blank:b2}}',blanks:[{id:'b1',accepted_answers:['A','B']},{id:'b2',accepted_answers:['A']}]}},
 {id:'g',kind:'game_content',template_id:'G-T04',sort_order:1,current_revision_id:'gr',status:'valid',title:'Game',completed:false,practice_eligible:true,payload:{template_id:'G-T04',cloze_ref:'q',word_bank:[{id:'a',text:'A'},{id:'b',text:'B'}],reuse_policy:'single_use'}}]};
 const game=mapTopicProjectionToTopicItem(projection).games![0];expect(game.templateId).toBe('G-T04');if(game.templateId!=='G-T04')throw new Error('Expected completion game');expect(game.wordBank).toEqual([{id:'a',text:'A'},{id:'b',text:'B'}]);expect(game.blanks).toEqual([{id:'b1',expectedTokenId:'b'},{id:'b2',expectedTokenId:'a'}]);
});

it('wave6: completion fallback accepts two distinct tokens with equal visible text',async()=>{
 render(GameTemplateRenderer,{roundKey:'duplicate-text',data:{templateId:'G-T04',roundLabel:'Complete',sentenceParts:['Use ','.'],blanks:[{id:'b1',expectedTokenId:'t1'}],wordBank:[{id:'t1',text:'Prompt'},{id:'t2',text:'Prompt'}],explanation:''}});
 await fireEvent.click(screen.getAllByRole('button',{name:'Prompt'})[1]);await fireEvent.click(screen.getByRole('button',{name:'Kiểm tra'}));expect(screen.getByText('Chính xác',{exact:true})).toBeVisible();
});
it('wave6: progress practice CTA never uses a game from a different chapter',()=>{
 const topic=structuredClone(FIXTURE_TOPICS[0]);topic.chapters[0].gameCount=0;topic.chapters[0].qaCount=1;topic.chapters[0].flashcardCount=1;topic.games=[{templateId:'G-T01',roundLabel:'Elsewhere',pairs:[],chapterId:'other',practiceEligible:true}];topic.questions=topic.questions.length?topic.questions:[{id:'q',chapterId:topic.chapters[0].id,lessonTitle:'Q',templateId:'Q-T01',question:'Q',options:[]}];
 for(const q of topic.questions){q.chapterId=topic.chapters[0].id;q.practiceEligible=true;}render(ResultAndTotalViews,{view:'result-progress',topic,chapterIndex:0});expect(screen.queryByRole('button',{name:'Tiếp tục Mini Game'})).toBeNull();expect(screen.getByRole('button',{name:'Tiếp tục Q&A'})).toBeEnabled();
});
it('wave6: reading detail CTA describes the next reading step',()=>{
 const topic=structuredClone(FIXTURE_TOPICS[0]);topic.chapters.push({...structuredClone(topic.chapters[0]),id:'next-chapter'});render(ResultAndTotalViews,{view:'result-progress',topic,detailOpen:true});expect(screen.queryByRole('button',{name:'Làm lại các câu sai'})).toBeNull();expect(screen.getAllByRole('button',{name:'Sang chương tiếp theo'}).length).toBeGreaterThan(0);
});

import { mapSessionGameRound } from '../../src/lib/ipc/commands';
import { gamePayloadFromRound } from '../../src/lib/content/payloads';
it('wave6: reusable completion token stays assigned to both blanks and survives editor mapping',async()=>{
 const round=mapSessionGameRound({id:'r',ordinal:0,entity_id:'g',revision_id:'gr',item_kind:'G-T04',phase:'ready',assisted:false,skip_count:0,first_revealed:false,public_payload:{template_id:'G-T04',sentence:'{{blank:b1}} and {{blank:b2}}',blanks:['b1','b2'],word_bank:[{id:'t1',text:'Prompt'}],mapping:{b1:'t1',b2:'t1'},reuse_policy:'reusable'}},true);
 expect(gamePayloadFromRound(round).reuse_policy).toBe('reusable');render(GameTemplateRenderer,{roundKey:'reusable',data:round});const token=screen.getByRole('button',{name:'Prompt'});await fireEvent.click(token);await fireEvent.click(token);expect(screen.getByRole('button',{name:'Kiểm tra'})).toBeEnabled();await fireEvent.click(screen.getByRole('button',{name:'Kiểm tra'}));expect(screen.getByText('Chính xác',{exact:true})).toBeVisible();
});

it('rv6: Library linked completion inherits policy and uses the session token IDs',()=>{
 const projection={id:'rv6-ui',folder_id:'f',folder_name:'F',title:'Linked',description:'',kind:'standalone_practice',metadata_rev:1,completed_lessons:0,valid_lessons:0,readiness:'ready',open_issue_count:0,sources:[],issues:[],entities:[
 {id:'q',kind:'question',template_id:'Q-T04',sort_order:0,current_revision_id:'qr',status:'valid',title:'Q',completed:false,payload:{template_id:'Q-T04',text:'{{blank:b1}}',blanks:[{id:'b1',accepted_answers:['Prompt']}] }},
 {id:'g',kind:'game_content',template_id:'G-T04',sort_order:1,current_revision_id:'gr',status:'valid',title:'G',completed:false,payload:{template_id:'G-T04',cloze_ref:'q',mapping:{b1:'tok-b1'}}},
 {id:'source',kind:'game_content',template_id:'G-T04',sort_order:2,current_revision_id:'sr',status:'valid',title:'S',completed:false,payload:{template_id:'G-T04',sentence:'{{blank:x}} {{blank:y}}',blanks:['x','y'],word_bank:[{id:'t',text:'Same'}],mapping:{x:'t',y:'t'},reuse_policy:'reusable'}},
 {id:'linked',kind:'game_content',template_id:'G-T04',sort_order:3,current_revision_id:'lr',status:'valid',title:'L',completed:false,payload:{template_id:'G-T04',cloze_ref:'source'}}]} as TopicProjection;
 const games=mapTopicProjectionToTopicItem(projection).games!;const g=games[0];if(g.templateId!=='G-T04')throw new Error('completion');expect(g.wordBank).toEqual([{id:'tok-b1',text:'Prompt'}]);expect(g.blanks[0].expectedTokenId).toBe('tok-b1');const linked=games[2];if(linked.templateId!=='G-T04')throw new Error('completion');expect(linked.reusePolicy).toBe('reusable');
});

it('rv6 review: nested Library projection matches the runtime bank and policy',()=>{
 const projection={"id": "96516fa1-1f2d-4df9-8ede-e10ab9790dbf", "folder_id": "folder-unclassified", "folder_name": "Chưa phân loại", "title": "Chain", "description": "", "kind": "standalone_practice", "metadata_rev": 1, "completed_lessons": 0, "valid_lessons": 0, "readiness": "ready", "open_issue_count": 0, "last_access_at": null, "sources": [], "entities": [{"id": "b8ed8f38-d292-454d-889a-fb598f7dd6a0", "parent_id": null, "kind": "game_content", "template_id": "G-T04", "sort_order": 1, "current_revision_id": "41fa5ae5-04b8-4425-b9aa-eb0fbd4feae0", "status": "valid", "title": "Base", "payload": {"blanks": ["b1", "b2"], "mapping": {"b1": "t", "b2": "t"}, "reuse_policy": "reusable", "sentence": "{{blank:b1}} {{blank:b2}}", "template_id": "G-T04", "word_bank": [{"id": "t", "text": "Same"}]}, "completed": false, "practice_eligible": true}, {"id": "cfa07906-978b-4e5d-b020-3e42eb9e407c", "parent_id": null, "kind": "game_content", "template_id": "G-T04", "sort_order": 2, "current_revision_id": "e0de8e4e-7aa6-43f7-87f1-987db17158f6", "status": "valid", "title": "Mid", "payload": {"cloze_ref": "b8ed8f38-d292-454d-889a-fb598f7dd6a0", "template_id": "G-T04"}, "completed": false, "practice_eligible": true}, {"id": "a651fbf7-aad5-4df2-b230-9c80d1b70548", "parent_id": null, "kind": "game_content", "template_id": "G-T04", "sort_order": 3, "current_revision_id": "3301aaa6-2329-4325-ac6b-1680b04bc85a", "status": "valid", "title": "Top", "payload": {"cloze_ref": "cfa07906-978b-4e5d-b020-3e42eb9e407c", "template_id": "G-T04"}, "completed": false, "practice_eligible": true}], "issues": []} as TopicProjection;
 const top=projection.entities.find(e=>e.title==='Top')!;const game=mapTopicProjectionToTopicItem(projection).games!.find(g=>g.entityId===top.id)!;if(game.templateId!=='G-T04')throw new Error('Completion');expect(game.reusePolicy).toBe('reusable');expect(game.wordBank).toEqual([{id:'t',text:'Same'}]);expect(game.blanks.map(b=>b.id)).toEqual(['b1','b2']);
});
