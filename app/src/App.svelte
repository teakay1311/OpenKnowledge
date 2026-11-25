<script lang="ts">
  import { onMount } from 'svelte';
  import { appStore } from './lib/stores/app-state.svelte';
  import { settingsStore, type AppSettings } from './lib/stores/settings.svelte';
  import { tasksStore } from './lib/stores/tasks.svelte';
  import { toastStore } from './lib/stores/toast.svelte';
  import { isTypingTarget } from './lib/stores/shortcuts.svelte';
  import {
    applyNativePlatformAttribute,
    isTauriRuntime,
    listenNativeMenu,
    listenSettingsSync,
    openNativeImportPicker,
    openSettingsNativeWindow,
    toggleNativeFullScreen,
  } from './lib/adapters/tauri-native';
  import {
    FIXTURE_GAMES,
    FIXTURE_FLASHCARDS,
    FIXTURE_QA_ITEMS,
  } from './lib/fixtures/app.fixture';
  import type { GameTemplateId, TopicItem } from './lib/types/domain';

  import AppShell from './components/common/AppShell.svelte';
  import Button from './components/primitives/Button.svelte';
  import GlobalSearch from './components/common/GlobalSearch.svelte';
  import SmartImportModal from './components/common/SmartImportModal.svelte';
  import DropOverlay from './components/common/DropOverlay.svelte';
  import TaskPanel from './components/common/TaskPanel.svelte';
  import ToastHost from './components/primitives/ToastHost.svelte';
  import DashboardPage from './components/dashboard/DashboardPage.svelte';

  import LibraryListPage from './components/library/LibraryListPage.svelte';
  import TopicDetailPage from './components/library/TopicDetailPage.svelte';
  import LessonEditorPage from './components/library/LessonEditorPage.svelte';
  import SourceViewer from './components/library/SourceViewer.svelte';
  import ReviewIssuesPanel from './components/library/ReviewIssuesPanel.svelte';
  import FolderManagerPanel from './components/library/FolderManagerPanel.svelte';
  import LibraryPopups, { type LibraryPopupSpec } from './components/library/LibraryPopups.svelte';

  import LearningHomePage from './components/learning/LearningHomePage.svelte';
  import TopicPickerPanel from './components/learning/TopicPickerPanel.svelte';
  import SessionShell from './components/learning/SessionShell.svelte';
  import SlideSessionView from './components/learning/SlideSessionView.svelte';
  import PostChapterReviewView from './components/learning/PostChapterReviewView.svelte';
  import FlashcardSessionView from './components/learning/FlashcardSessionView.svelte';
  import QaSessionView from './components/learning/QaSessionView.svelte';
  import GameSessionView from './components/learning/GameSessionView.svelte';
  import ResultAndTotalViews, { type ResultSessionVariant } from './components/learning/ResultAndTotalViews.svelte';
  import LearningPopups, { type LearningPopupSpec } from './components/learning/LearningPopups.svelte';
  import SettingsRoot from './SettingsRoot.svelte';
  import ModalDialog from './components/primitives/ModalDialog.svelte';

  let searchOpen = $state(false);
  let importOpen = $state(false);
  let dragDepth = $state(0);
  const draggingOver = $derived(dragDepth > 0);
  let topicPickerOpen = $state(false);
  let libraryPopup = $state<LibraryPopupSpec | null>(null);
  let learningPopup = $state<LearningPopupSpec | null>(null);

  // Interactive learning session state
  let slideIndex = $state(1);
  let slideNavOpen = $state(false);
  let fcIndex = $state(0);
  let fcFlipped = $state(false);
  let qaIndex = $state(0);
  let qaPhase = $state<'before' | 'after-correct' | 'after-wrong'>('before');
  let qaSelectedOpt = $state<string | null>(null);
  let resultVariant = $state<ResultSessionVariant>('qa');
  let activeGameId = $state<GameTemplateId>('G-T01');

  const headerTitle = $derived.by(() => {
    if (appStore.activeTab === 'library') return 'Thư viện';
    if (appStore.activeTab === 'learning') return 'Học tập';
    return 'Tổng quan';
  });

  const activeTopic = $derived(appStore.learningTopic);
  const activeChapter = $derived(activeTopic?.chapters[0]);
  const activeSlides = $derived(activeChapter?.lessons[2]?.slides ?? activeChapter?.lessons[0]?.slides ?? []);
  const activeFlashcards = $derived(
    activeTopic?.flashcards.length ? activeTopic.flashcards : FIXTURE_FLASHCARDS,
  );
  const activeQuestions = $derived(
    activeTopic?.questions.length ? activeTopic.questions : FIXTURE_QA_ITEMS,
  );

  async function openSettings(deepLink?: string) {
    const openedNative = await openSettingsNativeWindow(deepLink);
    if (!openedNative) {
      if (deepLink === 'ai') appStore.fallbackSettingsGroup = 'ai';
      else if (deepLink === 'data') appStore.fallbackSettingsGroup = 'data';
      else appStore.fallbackSettingsGroup = 'general';
      appStore.fallbackSettingsOpen = true;
    }
  }

  function handleMenuAction(action: string) {
    if (action === 'nav.dashboard' || action === 'view.dashboard') appStore.setTab('dashboard');
    else if (action === 'nav.library' || action === 'view.library') appStore.setTab('library');
    else if (action === 'nav.learning' || action === 'view.learning') appStore.setTab('learning');
    else if (action === 'nav.search' || action === 'edit.find') searchOpen = true;
    else if (action === 'file.import') importOpen = true;
    else if (action === 'file.new_topic') {
      appStore.setTab('library');
      libraryPopup = 'POP-06';
    } else if (action === 'file.save') {
      toastStore.push({ title: 'Đã lưu bản nháp hiện tại', variant: 'success' });
    } else if (action === 'file.export') {
      toastStore.push({ title: 'Mở hộp thoại xuất kiến thức (UI preview)', variant: 'info' });
    } else if (action === 'file.backup' || action === 'file.restore') {
      void openSettings('data');
    } else if (action === 'view.sidebar' || action === 'view.toggle_sidebar') appStore.toggleSidebar();
    else if (action === 'view.focus_mode') appStore.learningFocusMode = !appStore.learningFocusMode;
    else if (action === 'view.zoom_in') settingsStore.stepUiScale(1);
    else if (action === 'view.zoom_out') settingsStore.stepUiScale(-1);
    else if (action === 'view.zoom_reset' || action === 'view.ui_scale_100') {
      settingsStore.update('appearance.ui_scale', 100);
    } else if (action === 'view.fullscreen') void toggleNativeFullScreen();
    else if (action === 'settings.open' || action === 'app.settings') void openSettings();
    else if (action === 'help.shortcuts') void openSettings('general:shortcuts');
    else if (action === 'help.offline_guide') {
      toastStore.push({ title: 'Hướng dẫn sử dụng offline (UI preview)', variant: 'info' });
    } else if (action === 'help.licenses') {
      void openSettings('ai');
    }
  }

  function handleGlobalKeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === 'Escape') {
      if (searchOpen) { searchOpen = false; return; }
      if (importOpen) { importOpen = false; return; }
      if (topicPickerOpen) { topicPickerOpen = false; return; }
      if (libraryPopup) { libraryPopup = null; return; }
      if (learningPopup) { learningPopup = null; return; }
      if (appStore.fallbackSettingsOpen) { appStore.fallbackSettingsOpen = false; return; }
      if (appStore.learningFocusMode) { appStore.learningFocusMode = false; return; }
      return;
    }

    if (e.metaKey || e.ctrlKey) {
      const k = e.key.toLowerCase();
      if (k === '1') { e.preventDefault(); appStore.setTab('dashboard'); }
      else if (k === '2') { e.preventDefault(); appStore.setTab('library'); }
      else if (k === '3') { e.preventDefault(); appStore.setTab('learning'); }
      else if (k === 'k') { e.preventDefault(); searchOpen = !searchOpen; }
      else if (k === 'o') { e.preventDefault(); importOpen = true; }
      else if (k === 'n') { e.preventDefault(); appStore.setTab('library'); libraryPopup = 'POP-06'; }
      else if (k === 'b') { e.preventDefault(); appStore.toggleSidebar(); }
      else if (k === ',') { e.preventDefault(); void openSettings(); }
      else if (k === '=' || k === '+') { e.preventDefault(); settingsStore.stepUiScale(1); }
      else if (k === '-') { e.preventDefault(); settingsStore.stepUiScale(-1); }
      else if (k === '0') { e.preventDefault(); settingsStore.update('appearance.ui_scale', 100); }
      return;
    }

    if (isTypingTarget(e.target)) return;

    if (appStore.inLearningSession) {
      if (appStore.learningMode === 'slide') {
        if (e.key === 'ArrowRight' && slideIndex < activeSlides.length - 1) slideIndex += 1;
        else if (e.key === 'ArrowLeft' && slideIndex > 0) slideIndex -= 1;
      } else if (appStore.learningMode === 'flashcard') {
        if (e.key === ' ') {
          e.preventDefault();
          fcFlipped = !fcFlipped;
        }
      }
    }
  }

  onMount(() => {
    applyNativePlatformAttribute();
    const stopTheme = settingsStore.bindSystemThemeListener();
    const updateSize = () => appStore.setViewport(window.innerWidth, window.innerHeight);
    updateSize();
    window.addEventListener('resize', updateSize);
    window.addEventListener('keydown', handleGlobalKeydown);

    let unlistenMenu: () => void = () => {};
    let unlistenSync: () => void = () => {};

    void listenNativeMenu(handleMenuAction).then((fn) => { unlistenMenu = fn; });
    void listenSettingsSync((payload) => {
      for (const [key, val] of Object.entries(payload)) {
        if (key in settingsStore.values) {
          settingsStore.update(key as keyof AppSettings, val as never);
        }
      }
    }).then((fn) => { unlistenSync = fn; });

    return () => {
      stopTheme();
      window.removeEventListener('resize', updateSize);
      window.removeEventListener('keydown', handleGlobalKeydown);
      unlistenMenu();
      unlistenSync();
    };
  });

  function mapTopicMenuAction(action: string, _topic: TopicItem) {
    if (action === 'edit') libraryPopup = 'POP-08';
    else if (action === 'move') libraryPopup = 'POP-09';
    else if (action === 'duplicate') libraryPopup = 'POP-10';
    else if (action === 'delete') libraryPopup = 'POP-11';
    else if (action === 'export') toastStore.push({ title: 'Mở hộp thoại xuất kiến thức (UI preview)', variant: 'info' });
  }

  function mapTopicDetailPopup(popId: string) {
    const allowed: LibraryPopupSpec[] = [
      'POP-06', 'POP-08', 'POP-09', 'POP-10', 'POP-11', 'POP-12', 'POP-13',
      'POP-14', 'POP-15', 'POP-16', 'POP-17', 'POP-18', 'POP-19', 'POP-20',
    ];
    if (allowed.includes(popId as LibraryPopupSpec)) {
      libraryPopup = popId as LibraryPopupSpec;
    }
  }

  function getActiveGameRound(id: GameTemplateId) {
    if (id === 'G-T01') return FIXTURE_GAMES.matching;
    if (id === 'G-T02') return FIXTURE_GAMES.order;
    if (id === 'G-T03') return FIXTURE_GAMES.find;
    return FIXTURE_GAMES.complete;
  }

  function startGame(id: GameTemplateId) {
    activeGameId = id;
    if (id === 'G-T01') appStore.startLearningMode('game-match');
    else if (id === 'G-T02') appStore.startLearningMode('game-order');
    else if (id === 'G-T03') appStore.startLearningMode('game-find');
    else appStore.startLearningMode('game-complete');
  }

  const sessionBreadcrumb = $derived.by(() => {
    const m = appStore.learningMode;
    if (m === 'slide') return 'Chương 1 / Bài 3';
    if (m === 'summary') return 'Chương 1 / Tổng kết';
    if (m === 'post-chapter') return 'Chương 1 / Ôn luyện';
    if (m === 'flashcard') return 'Chương 1 / Flashcard';
    if (m === 'qa') return 'Chương 1 / Q&A';
    if (m.startsWith('game')) return 'Chương 1 / Mini Game';
    return 'Chương 1 / Kết quả';
  });

  const sessionActiveKey = $derived.by(() => {
    const m = appStore.learningMode;
    if (m === 'summary') return 'summary';
    if (m === 'flashcard') return 'flashcard';
    if (m === 'qa') return 'qa';
    if (m.startsWith('game')) return 'game';
    return 'les-3';
  });

  const practiceUnlocked = $derived(
    appStore.learningMode !== 'slide' && appStore.learningMode !== 'summary',
  );
</script>

<div
  class="app-root"
  role="application"
  ondragenter={(e) => {
    e.preventDefault();
    dragDepth += 1;
  }}
  ondragover={(e) => {
    e.preventDefault();
  }}
  ondragleave={() => {
    dragDepth = Math.max(0, dragDepth - 1);
  }}
  ondrop={(e) => {
    e.preventDefault();
    dragDepth = 0;
    importOpen = true;
  }}
>
  {#if appStore.inLearningSession && appStore.learningMode !== 'total-review' && activeTopic}
    <SessionShell
      topic={activeTopic}
      breadcrumb={sessionBreadcrumb}
      activeItemKey={sessionActiveKey}
      focusMode={appStore.learningFocusMode}
      outlineOpen={appStore.learningOutlineOpen}
      compact={appStore.layout.isCompact}
      {practiceUnlocked}
      allLessonsDone={appStore.learningMode !== 'slide'}
      summaryDone={practiceUnlocked}
      onBack={() => appStore.exitLearningSession()}
      onToggleFocus={() => { appStore.learningFocusMode = !appStore.learningFocusMode; }}
      onToggleOutline={() => { appStore.learningOutlineOpen = !appStore.learningOutlineOpen; }}
      onSelectLesson={() => {
        slideIndex = 0;
        appStore.startLearningMode('slide');
      }}
      onSelectSummary={() => appStore.startLearningMode('summary')}
      onSelectPractice={(kind) => {
        if (!practiceUnlocked) {
          learningPopup = 'POP-23';
          return;
        }
        if (kind === 'flashcard') appStore.startLearningMode('flashcard');
        else if (kind === 'qa') appStore.startLearningMode('qa');
        else appStore.startLearningMode('game-select');
      }}
      onMenuAction={(id) => {
        if (id === 'source') appStore.sourceViewerOpen = true;
        else if (id === 'options') learningPopup = 'POP-28';
        else if (id === 'report') learningPopup = 'POP-26';
        else if (id === 'restart') learningPopup = 'POP-25';
        else if (id === 'finish') learningPopup = 'POP-24';
      }}
    >
      {#if appStore.learningMode === 'slide' || appStore.learningMode === 'summary'}
        <SlideSessionView
          mode={appStore.learningMode === 'summary' ? 'summary' : 'slide'}
          slides={activeSlides}
          summarySlide={activeChapter?.summarySlide}
          currentIndex={slideIndex}
          navOpen={slideNavOpen}
          compact={appStore.layout.isCompact}
          onIndexChange={(i) => { slideIndex = i; }}
          onToggleNav={(v) => { slideNavOpen = v; }}
          onComplete={() => {
            if (appStore.learningMode === 'slide') {
              appStore.startLearningMode('summary');
            } else {
              appStore.startLearningMode('post-chapter');
            }
          }}
          onOpenSource={() => { appStore.sourceViewerOpen = true; }}
        />
      {:else if appStore.learningMode === 'post-chapter'}
        <PostChapterReviewView
          onStartFlashcard={() => appStore.startLearningMode('flashcard')}
          onStartQa={() => appStore.startLearningMode('qa')}
          onStartGame={() => appStore.startLearningMode('game-select')}
          onReplayContent={() => {
            slideIndex = 0;
            appStore.startLearningMode('slide');
          }}
          onViewResults={() => appStore.startLearningMode('result-progress')}
          onNextChapter={() => appStore.exitLearningSession()}
        />
      {:else if appStore.learningMode === 'flashcard'}
        <FlashcardSessionView
          cards={activeFlashcards}
          currentIndex={fcIndex}
          flipped={fcFlipped}
          compact={appStore.layout.isCompact}
          progressOpen={appStore.fcProgressOpen}
          onFlip={() => { fcFlipped = !fcFlipped; }}
          onRate={() => {
            fcFlipped = false;
            fcIndex = (fcIndex + 1) % activeFlashcards.length;
          }}
          onUndo={() => {
            fcFlipped = false;
            fcIndex = Math.max(0, fcIndex - 1);
          }}
          onSkip={() => {
            fcFlipped = false;
            fcIndex = (fcIndex + 1) % activeFlashcards.length;
          }}
          onOpenSource={() => { appStore.sourceViewerOpen = true; }}
          onPause={() => { learningPopup = 'POP-24'; }}
          onFinish={() => {
            resultVariant = 'flash';
            appStore.startLearningMode('result-session');
          }}
          onToggleProgress={(v) => { appStore.fcProgressOpen = v; }}
        />
      {:else if appStore.learningMode === 'qa'}
        <QaSessionView
          questions={activeQuestions}
          currentIndex={qaIndex}
          phase={qaPhase}
          selectedOptionId={qaSelectedOpt}
          compact={appStore.layout.isCompact}
          navOpen={appStore.qaNavOpen}
          onSelectOption={(id) => { qaSelectedOpt = id; }}
          onCheck={() => {
            const q = activeQuestions[qaIndex % activeQuestions.length];
            qaPhase = qaSelectedOpt === q?.correctOptionId ? 'after-correct' : 'after-wrong';
          }}
          onPrev={() => {
            qaIndex = Math.max(0, qaIndex - 1);
            qaPhase = 'before';
          }}
          onSkip={() => {
            qaIndex = (qaIndex + 1) % activeQuestions.length;
            qaPhase = 'before';
          }}
          onNext={() => {
            if (qaIndex >= activeQuestions.length - 1) {
              resultVariant = 'qa';
              appStore.startLearningMode('result-session');
            } else {
              qaIndex += 1;
              qaPhase = 'before';
              qaSelectedOpt = null;
            }
          }}
          onJumpTo={(idx) => {
            qaIndex = idx % activeQuestions.length;
            qaPhase = 'before';
          }}
          onToggleNav={(v) => { appStore.qaNavOpen = v; }}
          onOpenSource={() => { appStore.sourceViewerOpen = true; }}
          onBackToRoadmap={() => appStore.exitLearningSession()}
        />
      {:else if appStore.learningMode === 'game-select'}
        <GameSessionView
          view="select"
          showFourGames={true}
          compact={appStore.layout.isCompact}
          onSelectGame={startGame}
        />
      {:else if appStore.learningMode.startsWith('game-')}
        <GameSessionView
          view="play"
          roundData={getActiveGameRound(activeGameId)}
          compact={appStore.layout.isCompact}
          onPause={() => { learningPopup = 'POP-24'; }}
          onFinish={() => {
            resultVariant = 'game';
            appStore.startLearningMode('result-session');
          }}
          onNextRound={() => {
            resultVariant = 'game';
            appStore.startLearningMode('result-session');
          }}
        />
      {:else if appStore.learningMode === 'result-session'}
        <ResultAndTotalViews
          view="result-session"
          variant={resultVariant}
          topic={activeTopic}
          detailOpen={appStore.resultDetailOpen}
          onPrimaryAction={() => appStore.startLearningMode('qa')}
          onSecondaryAction={() => appStore.startLearningMode('post-chapter')}
          onUndoLastCard={() => {
            fcFlipped = true;
            appStore.startLearningMode('flashcard');
          }}
          onToggleDetail={(v) => { appStore.resultDetailOpen = v; }}
          onBackToLearning={() => appStore.exitLearningSession()}
        />
      {:else if appStore.learningMode === 'result-progress'}
        <ResultAndTotalViews
          view="result-progress"
          topic={activeTopic}
          detailOpen={appStore.resultDetailOpen}
          onSecondaryAction={() => appStore.startLearningMode('slide')}
          onToggleDetail={(v) => { appStore.resultDetailOpen = v; }}
          onBackToLearning={() => appStore.exitLearningSession()}
          onStartPractice={(kind) => {
            if (kind === 'flashcard') appStore.startLearningMode('flashcard');
            else if (kind === 'qa') appStore.startLearningMode('qa');
            else appStore.startLearningMode('game-select');
          }}
        />
      {/if}
    </SessionShell>
  {:else}
    <AppShell
      activeTab={appStore.activeTab}
      {headerTitle}
      layout={appStore.layout}
      overlaySidebarOpen={appStore.overlaySidebarOpen}
      onSelectTab={(tab) => appStore.setTab(tab)}
      onToggleSidebar={() => appStore.toggleSidebar()}
      onCloseOverlaySidebar={() => { appStore.overlaySidebarOpen = false; }}
      onOpenSearch={() => { searchOpen = true; }}
      onOpenSettings={() => void openSettings()}
    >
      {#snippet headerActions()}
        <Button variant="primary" size="sm" onclick={() => { importOpen = true; }}>
          Nhập tài liệu
        </Button>
      {/snippet}

      {#if appStore.activeTab === 'dashboard'}
        <DashboardPage
          topics={appStore.topics}
          layout={appStore.layout}
          onImport={() => { importOpen = true; }}
          onContinueStudy={(topicId) => appStore.startLearningMode('slide', topicId)}
          onStartReview={() => appStore.startLearningMode('flashcard')}
          onOpenTopic={(topicId) => appStore.openTopicDetail(topicId)}
          onViewLibrary={() => appStore.setTab('library')}
        />
      {:else if appStore.activeTab === 'library'}
        {#if appStore.libraryEditorLessonId}
          <LessonEditorPage
            layout={appStore.layout}
            onBack={() => { appStore.libraryEditorLessonId = null; }}
            onSaveDraft={() => toastStore.push({ title: 'Đã lưu bản nháp bài học', variant: 'success' })}
            onApply={() => {
              libraryPopup = 'POP-19';
            }}
            onOpenSourceRef={() => { libraryPopup = 'POP-17'; }}
            onCompareVersion={() => { appStore.reviewPanelOpen = true; }}
          />
        {:else if appStore.selectedTopic}
          <TopicDetailPage
            topic={appStore.selectedTopic}
            activeSubTab={appStore.librarySubTab}
            advancedMode={appStore.libraryAdvancedMode}
            onBack={() => appStore.backToLibraryList()}
            onSelectSubTab={(tab) => { appStore.librarySubTab = tab; }}
            onToggleAdvanced={() => { appStore.libraryAdvancedMode = !appStore.libraryAdvancedMode; }}
            onStartStudy={() => appStore.startLearningMode('slide', appStore.selectedTopic?.id)}
            onAddDocument={() => { importOpen = true; }}
            onOpenSourceViewer={() => { appStore.sourceViewerOpen = true; }}
            onOpenReviewPanel={() => { appStore.reviewPanelOpen = true; }}
            onOpenLessonEditor={(lessonId) => { appStore.libraryEditorLessonId = lessonId; }}
            onOpenPopup={mapTopicDetailPopup}
          />
        {:else}
          <LibraryListPage
            topics={appStore.topics}
            folders={appStore.folders}
            layout={appStore.layout}
            onOpenTopic={(id) => appStore.openTopicDetail(id)}
            onQuickAction={(topic) => appStore.startLearningMode('slide', topic.id)}
            onOpenCreateTopic={() => { libraryPopup = 'POP-06'; }}
            onOpenCreateFolder={() => { libraryPopup = 'POP-06-folder'; }}
            onOpenFolderManager={() => { appStore.folderManagerOpen = true; }}
            onTopicMenuAction={mapTopicMenuAction}
            onBulkAction={(action) => {
              if (action === 'move') libraryPopup = 'POP-09';
              else if (action === 'delete') libraryPopup = 'POP-11';
              else toastStore.push({ title: 'Xuất nhiều chủ đề (UI preview)', variant: 'info' });
            }}
          />
        {/if}
      {:else if appStore.activeTab === 'learning'}
        {#if appStore.learningMode === 'total-review' && activeTopic}
          <ResultAndTotalViews
            view="total-review"
            topic={activeTopic}
            onStartPractice={(kind) => {
              if (kind === 'flashcard') appStore.startLearningMode('flashcard');
              else if (kind === 'qa') appStore.startLearningMode('qa');
              else appStore.startLearningMode('game-select');
            }}
          />
        {:else if activeTopic}
          <LearningHomePage
            topic={activeTopic}
            compact={appStore.layout.isCompact}
            onChangeTopic={() => { topicPickerOpen = true; }}
            onContinueLearning={() => appStore.startLearningMode('slide')}
            onStartDueReview={() => appStore.startLearningMode('flashcard')}
            onOpenChapter={() => appStore.startLearningMode('slide')}
            onOpenProgress={() => appStore.startLearningMode('result-progress')}
            onOpenTotalReview={() => appStore.startLearningMode('total-review')}
          />
        {/if}
      {/if}
    </AppShell>
  {/if}

  {#if appStore.sourceViewerOpen}
    <div class="overlay-drawer">
      <SourceViewer
        onOpenExternal={() => {
          toastStore.push({ title: 'Mở tài liệu gốc ngoài ứng dụng (UI preview)', variant: 'info' });
        }}
        onOpenLibrary={() => {
          appStore.sourceViewerOpen = false;
          appStore.setTab('library');
        }}
        onClose={() => { appStore.sourceViewerOpen = false; }}
      />
    </div>
  {/if}

  {#if appStore.reviewPanelOpen && appStore.selectedTopic}
    <ReviewIssuesPanel
      issues={appStore.selectedTopic.issues}
      onOpenEditor={() => {
        appStore.reviewPanelOpen = false;
        appStore.libraryEditorLessonId = 'les-3';
      }}
      onApplySelected={() => {
        appStore.reviewPanelOpen = false;
        toastStore.push({ title: 'Đã áp dụng đề xuất đã chọn (UI preview)', variant: 'success' });
      }}
      onClose={() => { appStore.reviewPanelOpen = false; }}
    />
  {/if}

  {#if appStore.folderManagerOpen}
    <FolderManagerPanel
      folders={appStore.folders}
      onAddFolder={() => { libraryPopup = 'POP-06-folder'; }}
      onRenameFolder={() => { libraryPopup = 'POP-08-folder'; }}
      onDeleteFolder={() => { libraryPopup = 'POP-11-folder'; }}
      onClose={() => { appStore.folderManagerOpen = false; }}
    />
  {/if}

  {#if searchOpen}
    <GlobalSearch
      topics={appStore.topics}
      onSelect={(row) => {
        searchOpen = false;
        appStore.openTopicDetail(row.topicId);
      }}
      onClose={() => { searchOpen = false; }}
    />
  {/if}

  {#if importOpen}
    <SmartImportModal
      folders={appStore.folders}
      onAddFiles={() => void openNativeImportPicker()}
      onOpenAiSettings={() => {
        importOpen = false;
        void openSettings('ai');
      }}
      onSubmit={(files) => {
        importOpen = false;
        tasksStore.setJobs(
          files.map((f, idx) => ({
            id: `job-${Date.now()}-${idx}`,
            filename: f.name,
            stageLabel: idx === 0 ? 'Đang tách cấu trúc chương/bài' : 'Đang chờ trong hàng đợi',
            status: idx === 0 ? 'running' : 'queued',
            progressPercent: idx === 0 ? 42 : null,
          })),
        );
        toastStore.push({ title: `Đã đưa ${files.length} tài liệu vào hàng đợi (UI preview)`, variant: 'info' });
      }}
      onClose={() => { importOpen = false; }}
    />
  {/if}

  <DropOverlay
    visible={draggingOver}
    contentInset={!appStore.layout.isCompact && !appStore.inLearningSession}
  />

  <TopicPickerPanel
    open={topicPickerOpen}
    topics={appStore.topics}
    selectedTopicId={appStore.learningTopicId}
    onSelect={(id) => { appStore.learningTopicId = id; }}
    onClose={() => { topicPickerOpen = false; }}
  />

  {#if libraryPopup}
    <LibraryPopups
      spec={libraryPopup}
      folders={appStore.folders}
      onClose={() => { libraryPopup = null; }}
      onConfirm={() => {
        libraryPopup = null;
        toastStore.push({ title: 'Đã lưu thay đổi (UI preview)', variant: 'success' });
      }}
    />
  {/if}

  <LearningPopups
    spec={learningPopup}
    onClose={() => { learningPopup = null; }}
    onConfirm={(action) => {
      learningPopup = null;
      if (action === 'finish-now') {
        resultVariant = 'partial';
        appStore.startLearningMode('result-session');
      } else if (action === 'save-resume' || action === 'roadmap') {
        appStore.exitLearningSession();
      } else if (action === 'continue') {
        appStore.startLearningMode('slide');
      }
    }}
  />

  {#if appStore.fallbackSettingsOpen && !isTauriRuntime()}
    <ModalDialog
      title="Cài đặt"
      width={860}
      onClose={() => { appStore.fallbackSettingsOpen = false; }}
    >
      <SettingsRoot initialGroup={appStore.fallbackSettingsGroup} embedded={true} />
    </ModalDialog>
  {/if}

  <TaskPanel
    jobs={tasksStore.jobs}
    expanded={tasksStore.expanded}
    onToggleExpand={() => tasksStore.toggleExpanded()}
    onCancelJob={(id) => tasksStore.cancelJob(id)}
    onCancelRemaining={() => tasksStore.cancelRemaining()}
    onOpenTopic={(topicId) => appStore.openTopicDetail(topicId)}
    onOpenDetails={() => toastStore.push({ title: 'Xem chi tiết tác vụ nhập (UI preview)', variant: 'info' })}
  />

  <ToastHost />
</div>

<style>
  .app-root {
    width: 100%;
    height: 100vh;
    position: relative;
    overflow: hidden;
  }

  .overlay-drawer {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(560px, 92vw);
    z-index: 60;
    background: var(--surface);
    border-left: 1px solid var(--border);
    box-shadow: var(--shadow-popover);
  }
</style>
