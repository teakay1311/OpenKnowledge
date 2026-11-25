import { computeLayoutMetrics, type LayoutMetrics, type MainTab } from './layout';
import { settingsStore } from './settings.svelte';
import { FIXTURE_FOLDERS, FIXTURE_TOPICS } from '../fixtures/app.fixture';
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
  let activeTab = $state<MainTab>('dashboard');
  let windowWidth = $state(1280);
  let windowHeight = $state(800);
  let manualSidebarOpen = $state<boolean | null>(null);
  let overlaySidebarOpen = $state(false);

  // Local fixture-backed reactive data (UI-only pass; zero fake DB persistence)
  let folders = $state<FolderItem[]>(structuredClone(FIXTURE_FOLDERS));
  let topics = $state<TopicItem[]>(structuredClone(FIXTURE_TOPICS));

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
  let reviewPanelOpen = $state(false);
  let folderManagerOpen = $state(false);

  // Learning view state
  let learningTopicId = $state<string>('topic-ai-prompt');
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
  }

  function exitLearningSession() {
    learningMode = 'none';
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
    get reviewPanelOpen() { return reviewPanelOpen; },
    set reviewPanelOpen(v: boolean) { reviewPanelOpen = v; },
    get folderManagerOpen() { return folderManagerOpen; },
    set folderManagerOpen(v: boolean) { folderManagerOpen = v; },
    get learningTopicId() { return learningTopicId; },
    set learningTopicId(v: string) { learningTopicId = v; },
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
    setViewport,
    setTab,
    toggleSidebar,
    openTopicDetail,
    backToLibraryList,
    startLearningMode,
    exitLearningSession,
  };
}

export const appStore = createAppStore();
