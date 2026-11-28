import {afterEach,expect,it,vi} from 'vitest';
import {mapTopicProjectionToTopicItem,mapTaskJobViewToTaskJobItem,type TopicProjection,type TaskJobView} from '../../src/lib/ipc/commands';
import {translateUi} from '../../src/lib/i18n';
import {GAME_COMPLETION_INPUT_ERROR} from '../../src/lib/content/payloads';
import {openNativeImportPicker,openNativeBackupPicker,openNativeSavePicker,openNativeFolderPicker} from '../../src/lib/adapters/tauri-native';
const {open,save}=vi.hoisted(()=>({open:vi.fn(),save:vi.fn()}));vi.mock('@tauri-apps/plugin-dialog',()=>({open,save}));
afterEach(()=>{document.documentElement.lang='vi';open.mockReset();});
it('wave6: topic metadata uses the explicit locale without translating user content',()=>{
 const topic:TopicProjection={id:'t',folder_id:'f',folder_name:'Tên riêng',title:'Chủ đề riêng',description:'Mô tả riêng',kind:'standalone_practice',metadata_rev:1,completed_lessons:0,valid_lessons:0,readiness:'ready',open_issue_count:0,sources:[],issues:[],entities:[],last_access_at:Date.now()};
 const mapped=mapTopicProjectionToTopicItem(topic,'en');expect(mapped.quickActionLabel).toBe('Start learning');expect(mapped.lastAccessLabel).toBe('Just now');expect(mapped.currentChapterLabel).toBe('No chapters');expect(mapped.title).toBe('Chủ đề riêng');expect(mapTopicProjectionToTopicItem(topic,'vi').quickActionLabel).toBe('Bắt đầu học');
});
it('wave6: task stage and backend failures follow the explicit locale',()=>{
 const job:TaskJobView={id:'j',batch_id:'b',format:'markdown',attempt:1,unit_kind:'blocks',issue_ids:[],filename:'Tên riêng.md',state:'queued',stage:'queued',job_version:3,total_units:null,completed_units:0,published_topic_ids:[],error_code:null,error_message:null};
 expect(mapTaskJobViewToTaskJobItem(job,'en').stageLabel).toBe('Queued');expect(mapTaskJobViewToTaskJobItem({...job,state:'failed',error_code:'SOURCE_NOT_FOUND',error_message:'Không tìm thấy tài liệu nguồn.'},'en').stageLabel).toBe('The source document or original file was not found.');expect(mapTaskJobViewToTaskJobItem(job,'en').filename).toBe('Tên riêng.md');
});
it('wave6: completion editor validation has an English message',()=>{expect(translateUi(GAME_COMPLETION_INPUT_ERROR,'en')).toBe('G-T04 requires one line in the format “Sentence | Missing word”.');});
it('wave6: native import and restore pickers use the active English locale',async()=>{
 Object.defineProperty(window,'__TAURI_INTERNALS__',{configurable:true,value:{}});document.documentElement.lang='en';open.mockResolvedValue(null);await openNativeImportPicker();expect(open).toHaveBeenLastCalledWith(expect.objectContaining({title:'Import documents',filters:[expect.objectContaining({name:'Supported documents'})]}));await openNativeBackupPicker();expect(open).toHaveBeenLastCalledWith(expect.objectContaining({title:'Choose a backup to restore'}));
});

it('wave6: native save and folder pickers translate the existing caller titles',async()=>{
 Object.defineProperty(window,'__TAURI_INTERNALS__',{configurable:true,value:{}});document.documentElement.lang='en';save.mockResolvedValue(null);open.mockResolvedValue(null);
 await openNativeSavePicker('backup.kbackup','Tạo bản sao lưu');expect(save).toHaveBeenLastCalledWith({defaultPath:'backup.kbackup',title:'Create backup'});
 await openNativeSavePicker('export.json','Xuất gói kiến thức');expect(save).toHaveBeenLastCalledWith({defaultPath:'export.json',title:'Export knowledge package'});
 await openNativeFolderPicker('Chọn thư mục sao lưu');expect(open).toHaveBeenLastCalledWith(expect.objectContaining({title:'Choose a backup folder'}));
});
