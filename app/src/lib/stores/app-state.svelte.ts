import { computeLayoutMetrics, type LayoutMetrics, type MainTab } from './layout';
import { settingsStore } from './settings.svelte';
import { tasksStore } from './tasks.svelte';
import { FIXTURE_FOLDERS, FIXTURE_TOPICS } from '../fixtures/app.fixture';
import { isTauriRuntime } from '../adapters/tauri-native';
import {
  ipcCommands,
  mapFolderProjectionToFolderItem,
  mapTopicProjectionToTopicItem,
  type DashboardSnapshot,
  type SessionSnapshot,
} from '../ipc/commands';
import type { FolderItem, TopicItem } from '../types/domain';
import { IpcCallError } from '../ipc/client';

export type LibrarySubTab = 'content' | 'slides' | 'flashcards' | 'qa' | 'games';
export type LearningSessionMode =
  | 'none'
  | 'slide'
  | 'summary'
  | 'post-chapter'
  | 'flashcard'
  | 'qa'
  | 'game-select'
  | 'game-match'
  | 'game-order'
  | 'game-find'
  | 'game-complete'
  | 'result-session'
  | 'result-progress'
  | 'total-review';

function createAppStore() {
  const native = isTauriRuntime();

  let activeTab = $state<MainTab>('dashboard');
  let windowWidth = $state(1280);
  let windowHeight = $state(800);
  let manualSidebarOpen = $state<boolean | null>(null);
  let overlaySidebarOpen = $state(false);

  // Proposal 3: Clean empty state on first desktop Tauri launch; fixture fallback in browser/harness
  let folders = $state<FolderItem[]>(native ? [] : structuredClone(FIXTURE_FOLDERS));
  let topics = $state<TopicItem[]>(native ? [] : structuredClone(FIXTURE_TOPICS));
  let dashboardSnapshot = $state<DashboardSnapshot | null>(null);
  let activeSession = $state<SessionSnapshot | null>(null);
  let hydrated = $state(!native);
  let hydrateError = $state<string | null>(null);
  let generationSeq = $state(0);

  // Library view state (preserved across tab switches per §7.2)
  let selectedTopicId = $state<string | null>(null);
  let failedTopicDetailId = $state<string | null>(null);
  let librarySubTab = $state<LibrarySubTab>('content');
  let libraryAdvancedMode = $state(false);
  let libraryEditorLessonId = $state<string | null>(null);
  let libraryFilterQuery = $state('');
  let libraryFilterFolder = $state('all');
  let libraryFilterStatus = $state('all');
  let librarySort = $state('recent');
  let sourceViewerOpen = $state(false);
  let activeSourceVersionId = $state<string | null>(null);
  let activeSourceFilename = $state<string>('');
  let activeSourcePage = $state<number>(1);
  let reviewPanelOpen = $state(false);
  let folderManagerOpen = $state(false);

  // Learning view state
  let learningTopicId = $state<string>(native ? '' : 'topic-ai-prompt');
  let learningChapterIndex = $state<number>(0);
  let learningLessonIndex = $state<number>(0);
  let learningMode = $state<LearningSessionMode>('none');
  let learningFocusMode = $state(false);
  let learningOutlineOpen = $state(true);
  let slideNavOpen = $state(false);
  let fcProgressOpen = $state(false);
  let qaNavOpen = $state(false);
  let resultDetailOpen = $state(false);

  // Dev/Browser fallback when Settings runs outside Tauri multi-window
  let fallbackSettingsOpen = $state(false);
  let fallbackSettingsGroup = $state<'general' | 'ai' | 'data'>('general');

  const inLearningSession = $derived(activeTab === 'learning' && learningMode !== 'none');

  const layout = $derived<LayoutMetrics>(
    computeLayoutMetrics(
      windowWidth,
      windowHeight,
      settingsStore.values['appearance.ui_scale'],
      settingsStore.values['advanced.sidebar'],
      manualSidebarOpen,
      inLearningSession,
      learningOutlineOpen && !learningFocusMode,
      sourceViewerOpen,
    ),
  );

  const selectedTopic = $derived(topics.find((t) => t.id === selectedTopicId) ?? null);
  const learningTopic = $derived(topics.find((t) => t.id === learningTopicId) ?? topics[0] ?? null);

  let hydrateSeq = 0;
  const detailSeq = new Map<string,number>();
  const detailApplied = new Map<string,number>();
  let detailClock = 0;


  let hydrationTask: Promise<void> | null = null;
  function hydrateAll(): Promise<void> {
    const task = hydrateSnapshot();
    hydrationTask = task;
    void task.finally(() => { if (hydrationTask === task) hydrationTask = null; }).catch(() => {});
    return task;
  }
  async function hydrateSnapshot(): Promise<void> {
    if (!isTauriRuntime()) return;
    const seq = ++hydrateSeq;
    const startedDetailClock = detailClock;
    const results = await Promise.allSettled([
      ipcCommands.listFolders(),
      ipcCommands.getLibrarySnapshot(null, null, [selectedTopicId, learningTopicId].filter((id): id is string => Boolean(id))),
      ipcCommands.getDashboardSnapshot(),
    ]);
    if (seq !== hydrateSeq) return;
    const errors: string[] = [];
    if (results[0].status === 'fulfilled') {
      folders = results[0].value.map(mapFolderProjectionToFolderItem);
    } else {
      errors.push(results[0].reason instanceof Error ? results[0].reason.message : String(results[0].reason));
    }
    if (results[1].status === 'fulfilled') {
      const current = new Map(topics.map(topic => [topic.id,topic]));
      const freshDetails = topics.filter(topic => (detailApplied.get(topic.id) ?? 0) > startedDetailClock);
      const snapshotIds = new Set(results[1].value.map(proj => proj.id));
      topics = [
        ...freshDetails.filter(topic => !snapshotIds.has(topic.id)),
        ...results[1].value.map(proj =>
          (detailApplied.get(proj.id) ?? 0) > startedDetailClock && current.has(proj.id)
            ? current.get(proj.id)! : mapTopicProjectionToTopicItem(proj,settingsStore.values['appearance.locale'])),
      ];
    } else {
      errors.push(results[1].reason instanceof Error ? results[1].reason.message : String(results[1].reason));
    }
    if (results[2].status === 'fulfilled') {
      dashboardSnapshot = results[2].value;
    } else {
      errors.push(results[2].reason instanceof Error ? results[2].reason.message : String(results[2].reason));
    }

    if (selectedTopicId && !topics.some((t) => t.id === selectedTopicId)) {
      selectedTopicId = null;
      libraryEditorLessonId = null;
      reviewPanelOpen = false;
      sourceViewerOpen = false;
    }
    if (!learningTopicId || !topics.some((t) => t.id === learningTopicId)) {
      const prevLearningId = learningTopicId;
      learningTopicId = topics[0]?.id ?? '';
      if (prevLearningId && prevLearningId !== learningTopicId) {
        learningChapterIndex = 0;
        learningLessonIndex = 0;
        if (learningMode !== 'none') {
          exitLearningSession();
        }
      } else if (topics.length === 0 && learningMode !== 'none') {
        exitLearningSession();
      }
    }
    for (const id of new Set([selectedTopicId, learningTopicId])) {
      if (id && topics.some(topic => topic.id === id && topic.catalogueOnly)) {
        await refreshTopicDetail(id);
        if (seq !== hydrateSeq) return;
      }
    }
    hydrateError = errors.length > 0 ? errors[0] : null;
    hydrated = true;
    void tasksStore.hydrateFromBackend(false);
  }

  async function refreshTopicDetail(topicId: string, throwOnError = false, isCurrent: () => boolean = () => true): Promise<TopicItem | null> {
    if (!isCurrent()) return null;
    const generation = generationSeq;
    if (!isTauriRuntime()) return topics.find((t) => t.id === topicId) ?? null;
    const seq = hydrateSeq;
    const request = (detailSeq.get(topicId) ?? 0) + 1;
    detailSeq.set(topicId,request);
    try {
      const proj = await ipcCommands.getTopicDetail(topicId);
      // Discard stale response if a newer hydration/reset happened while in flight (M-36)
      if (!isCurrent() || generation !== generationSeq || seq !== hydrateSeq || detailSeq.get(topicId) !== request) return null;
      const mapped = mapTopicProjectionToTopicItem(proj,settingsStore.values['appearance.locale']);
      detailApplied.set(topicId,++detailClock);
      const idx = topics.findIndex((t) => t.id === topicId);
      if (idx >= 0) {
        const copy = [...topics];
        copy[idx] = mapped;
        topics = copy;
      } else if (selectedTopicId === topicId) {
        topics = [mapped, ...topics];
      }
      return mapped;
    } catch (error) {
      if (throwOnError) throw error;
      return null;
    }
  }

  async function refreshTopicDetailForNavigation(topicId: string, isCurrent: () => boolean): Promise<TopicItem | null> {
    const generation = generationSeq;
    let expired = false;
    const current = () => !expired && generation === generationSeq && isCurrent();
    const failed = () => new IpcCallError({code:'READ_FAILED',message_key:'READ_FAILED',retryable:true});
    let timer: ReturnType<typeof setTimeout> | undefined;
    const deadline = new Promise<never>((_, reject) => { timer = setTimeout(() => reject(failed()), 10_000); });
    const load = async () => {
      for (let attempt = 0; attempt < 3; attempt++) {
        if (!current()) return null;
        const hydration = hydrationTask;
        if (hydration) await hydration;
        if (!current()) return null;
        const topic = await refreshTopicDetail(topicId, true, current);
        if (!current()) return null;
        if (topic) return topic;
      }
      throw failed();
    };
    try {
      return await Promise.race([load(), deadline]);
    } catch (error) {
      if (current() && selectedTopicId === topicId) failedTopicDetailId = topicId;
      throw error;
    } finally { expired = true; clearTimeout(timer); }
  }

  function resetAfterGenerationChange() {
    generationSeq += 1;
    hydrateSeq++;
    detailSeq.clear(); detailApplied.clear(); detailClock = 0;
    failedTopicDetailId = null;
    topics = [];
    folders = [];
    dashboardSnapshot = null;
    hydrated = false;
    hydrateError = null;
    tasksStore.resetAfterGenerationChange();
    selectedTopicId = null;
    libraryEditorLessonId = null;
    sourceViewerOpen = false;
    reviewPanelOpen = false;
    folderManagerOpen = false;
    learningMode = 'none';
    learningFocusMode = false;
    learningChapterIndex = 0;
    learningLessonIndex = 0;
    activeSession = null;
    learningTopicId = '';
    activeTab = 'dashboard';
    void hydrateAll();
  }

  function setViewport(w: number, h: number) {
    windowWidth = w;
    windowHeight = h;
  }

  function setTab(tab: MainTab) {
    if (tab === 'learning' && activeTab === 'learning' && learningMode === 'total-review') {
      learningMode = 'none';
    }
    if (activeTab !== tab) reviewPanelOpen = false;
    activeTab = tab;
    overlaySidebarOpen = false;
  }

  function toggleSidebar() {
    if (inLearningSession) {
      if (learningFocusMode) {
        learningFocusMode = false;
        learningOutlineOpen = true;
      } else {
        learningOutlineOpen = !learningOutlineOpen;
      }
      return;
    }
    if (layout.sidebarMode === 'overlay') {
      overlaySidebarOpen = !overlaySidebarOpen;
      return;
    }
    manualSidebarOpen = layout.sidebarMode !== 'expanded';
  }

  function loadSelectedTopicDetail() {
    const topicId = selectedTopicId;
    if (!topicId) return;
    failedTopicDetailId = null;
    if (selectedTopic?.catalogueOnly) {
      void refreshTopicDetailForNavigation(topicId, () => selectedTopicId === topicId).catch(() => {});
    } else {
      void refreshTopicDetail(topicId);
    }
  }

  function openTopicDetail(topicId: string, loadDetail = true) {
    failedTopicDetailId = null;
    // A queued review panel belongs to the topic that opened it, never to the next one.
    reviewPanelOpen = false;
    selectedTopicId = topicId;
    libraryEditorLessonId = null;
    activeTab = 'library';
    if (isTauriRuntime()) {
      void ipcCommands.recordTopicAccess(topicId, 'library').catch(() => {});
      if (loadDetail) loadSelectedTopicDetail();
    }
  }

  function openSourceDocument(sourceVersionId: string | null, filename: string, page = 1) {
    activeSourceVersionId = sourceVersionId;
    activeSourceFilename = filename;
    activeSourcePage = page;
    sourceViewerOpen = true;
  }

  function backToLibraryList() {
    selectedTopicId = null;
    libraryEditorLessonId = null;
    sourceViewerOpen = false;
    reviewPanelOpen = false;
  }

  function startLearningMode(mode: LearningSessionMode, topicId?: string) {
    if (topicId) learningTopicId = topicId;
    reviewPanelOpen = false;
    activeTab = 'learning';
    if (mode === 'result-progress' && !learningTopic?.chapters[learningChapterIndex]) {
      learningChapterIndex = 0;
    }
    learningMode = mode;
    resultDetailOpen = false;
    if (
      settingsStore.values['advanced.focus_on_entry'] &&
      mode !== 'none' &&
      !mode.startsWith('result-') &&
      mode !== 'total-review' &&
      mode !== 'post-chapter'
    ) {
      learningFocusMode = true;
    }
    slideNavOpen = false;
    fcProgressOpen = false;
    qaNavOpen = false;
    if (isTauriRuntime() && (topicId || learningTopicId)) {
      const tid = topicId || learningTopicId;
      void ipcCommands.recordTopicAccess(tid, 'learning').catch(() => {});
    }
  }

  function exitLearningSession() {
    if (learningChapterIndex < 0) learningChapterIndex = 0;
    learningMode = 'none';
    activeSession = null;
    learningFocusMode = false;
    sourceViewerOpen = false;
    slideNavOpen = false;
    fcProgressOpen = false;
    qaNavOpen = false;
    resultDetailOpen = false;
  }

  return {
    get activeTab() { return activeTab; },
    get layout() { return layout; },
    get overlaySidebarOpen() { return overlaySidebarOpen; },
    set overlaySidebarOpen(v: boolean) { overlaySidebarOpen = v; },
    get folders() { return folders; },
    set folders(v: FolderItem[]) { folders = v; },
    get topics() { return topics; },
    set topics(v: TopicItem[]) { topics = v; },
    get dashboardSnapshot() { return dashboardSnapshot; },
    get activeSession() { return activeSession; },
    set activeSession(v: SessionSnapshot | null) { activeSession = v; },
    get hydrated() { return hydrated; },
    get hydrateError() { return hydrateError; },
    get generationSeq() { return generationSeq; },
    set hydrateError(v: string | null) { hydrateError = v; },
    get selectedTopicId() { return selectedTopicId; },
    get selectedTopicDetailFailed() { return selectedTopicId !== null && failedTopicDetailId === selectedTopicId; },
    get selectedTopic() { return selectedTopic; },
    get librarySubTab() { return librarySubTab; },
    set librarySubTab(v: LibrarySubTab) { librarySubTab = v; },
    get libraryAdvancedMode() { return libraryAdvancedMode; },
    set libraryAdvancedMode(v: boolean) { libraryAdvancedMode = v; },
    get libraryEditorLessonId() { return libraryEditorLessonId; },
    set libraryEditorLessonId(v: string | null) { libraryEditorLessonId = v; },
    get libraryFilterQuery() { return libraryFilterQuery; },
    set libraryFilterQuery(v: string) { libraryFilterQuery = v; },
    get libraryFilterFolder() { return libraryFilterFolder; },
    set libraryFilterFolder(v: string) { libraryFilterFolder = v; },
    get libraryFilterStatus() { return libraryFilterStatus; },
    set libraryFilterStatus(v: string) { libraryFilterStatus = v; },
    get librarySort() { return librarySort; },
    set librarySort(v: string) { librarySort = v; },
    get sourceViewerOpen() { return sourceViewerOpen; },
    set sourceViewerOpen(v: boolean) { sourceViewerOpen = v; },
    get activeSourceVersionId() { return activeSourceVersionId; },
    get activeSourceFilename() { return activeSourceFilename; },
    get activeSourcePage() { return activeSourcePage; },
    get reviewPanelOpen() { return reviewPanelOpen; },
    set reviewPanelOpen(v: boolean) { reviewPanelOpen = v; },
    get folderManagerOpen() { return folderManagerOpen; },
    set folderManagerOpen(v: boolean) { folderManagerOpen = v; },
    get learningTopicId() { return learningTopicId; },
    set learningTopicId(v: string) { learningTopicId = v; },
    get learningChapterIndex() { return learningChapterIndex; },
    set learningChapterIndex(v: number) { learningChapterIndex = v; },
    get learningLessonIndex() { return learningLessonIndex; },
    set learningLessonIndex(v: number) { learningLessonIndex = v; },
    get learningTopic() { return learningTopic; },
    get learningMode() { return learningMode; },
    get inLearningSession() { return inLearningSession; },
    get learningFocusMode() { return learningFocusMode; },
    set learningFocusMode(v: boolean) { learningFocusMode = v; },
    get learningOutlineOpen() { return learningOutlineOpen; },
    set learningOutlineOpen(v: boolean) { learningOutlineOpen = v; },
    get slideNavOpen() { return slideNavOpen; },
    set slideNavOpen(v: boolean) { slideNavOpen = v; },
    get fcProgressOpen() { return fcProgressOpen; },
    set fcProgressOpen(v: boolean) { fcProgressOpen = v; },
    get qaNavOpen() { return qaNavOpen; },
    set qaNavOpen(v: boolean) { qaNavOpen = v; },
    get resultDetailOpen() { return resultDetailOpen; },
    set resultDetailOpen(v: boolean) { resultDetailOpen = v; },
    get fallbackSettingsOpen() { return fallbackSettingsOpen; },
    set fallbackSettingsOpen(v: boolean) { fallbackSettingsOpen = v; },
    get fallbackSettingsGroup() { return fallbackSettingsGroup; },
    set fallbackSettingsGroup(v: 'general' | 'ai' | 'data') { fallbackSettingsGroup = v; },
    hydrateAll,
    refreshTopicDetail,
    refreshTopicDetailForNavigation,
    resetAfterGenerationChange,
    setViewport,
    setTab,
    toggleSidebar,
    openTopicDetail,
    loadSelectedTopicDetail,
    openSourceDocument,
    backToLibraryList,
    startLearningMode,
    exitLearningSession,
  };
}

export const appStore = createAppStore();
