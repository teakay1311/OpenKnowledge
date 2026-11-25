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

  // Library view state (preserved across tab switches per §7.2)
  let selectedTopicId = $state<string | null>(null);
  let librarySubTab = $state<LibrarySubTab>('content');
  let libraryAdvancedMode = $state(false);
  let libraryEditorLessonId = $state<string | null>(null);
  let libraryFilterQuery = $state('');
  let libraryFilterFolder = $state('all');
  let libraryFilterStatus = $state('all');
  let librarySort = $state('recent');
  let sourceViewerOpen = $state(false);
  let activeSourceVersionId = $state<string | null>(null);
  let activeSourceFilename = $state<string>('Prompt.pdf');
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

  async function hydrateAll(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const [rawFolders, rawTopics, dash] = await Promise.all([
        ipcCommands.listFolders(),
        ipcCommands.getLibrarySnapshot(),
        ipcCommands.getDashboardSnapshot(),
      ]);
      folders = rawFolders.map(mapFolderProjectionToFolderItem);
      topics = rawTopics.map(mapTopicProjectionToTopicItem);
      dashboardSnapshot = dash;

      if (selectedTopicId && !topics.some((t) => t.id === selectedTopicId)) {
        selectedTopicId = null;
      }
      if (!learningTopicId || !topics.some((t) => t.id === learningTopicId)) {
        learningTopicId = topics[0]?.id ?? '';
      }
      hydrated = true;
    } catch {
      hydrated = true;
    }
    void tasksStore.hydrateFromBackend(false);
  }

  async function refreshTopicDetail(topicId: string): Promise<TopicItem | null> {
    if (!isTauriRuntime()) return topics.find((t) => t.id === topicId) ?? null;
    try {
      const proj = await ipcCommands.getTopicDetail(topicId);
      const mapped = mapTopicProjectionToTopicItem(proj);
      const idx = topics.findIndex((t) => t.id === topicId);
      if (idx >= 0) {
        const copy = [...topics];
        copy[idx] = mapped;
        topics = copy;
      } else {
        topics = [mapped, ...topics];
      }
      return mapped;
    } catch {
      return null;
    }
  }

  function resetAfterGenerationChange() {
    selectedTopicId = null;
    libraryEditorLessonId = null;
    sourceViewerOpen = false;
    reviewPanelOpen = false;
    learningMode = 'none';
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
    activeTab = tab;
    overlaySidebarOpen = false;
  }

  function toggleSidebar() {
    if (layout.sidebarMode === 'overlay') {
      overlaySidebarOpen = !overlaySidebarOpen;
      return;
    }
    manualSidebarOpen = layout.sidebarMode !== 'expanded';
  }

  function openTopicDetail(topicId: string) {
    selectedTopicId = topicId;
    libraryEditorLessonId = null;
    activeTab = 'library';
    if (isTauriRuntime()) {
      void ipcCommands.recordTopicAccess(topicId, 'library').catch(() => {});
      void refreshTopicDetail(topicId);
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
    activeTab = 'learning';
    learningMode = mode;
    slideNavOpen = false;
    fcProgressOpen = false;
    qaNavOpen = false;
    if (isTauriRuntime() && (topicId || learningTopicId)) {
      const tid = topicId || learningTopicId;
      void ipcCommands.recordTopicAccess(tid, 'learning').catch(() => {});
    }
  }

  function exitLearningSession() {
    learningMode = 'none';
    activeSession = null;
    learningFocusMode = false;
    sourceViewerOpen = false;
    slideNavOpen = false;
    fcProgressOpen = false;
    qaNavOpen = false;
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
    get selectedTopicId() { return selectedTopicId; },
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
    resetAfterGenerationChange,
    setViewport,
    setTab,
    toggleSidebar,
    openTopicDetail,
    openSourceDocument,
    backToLibraryList,
    startLearningMode,
    exitLearningSession,
  };
}

export const appStore = createAppStore();
