<script lang="ts">
  import { onMount } from 'svelte';
  import { appStore } from './lib/stores/app-state.svelte';
  import { settingsStore } from './lib/stores/settings.svelte';
  import { tasksStore } from './lib/stores/tasks.svelte';
  import { toastStore } from './lib/stores/toast.svelte';
  import { isTypingTarget } from './lib/stores/shortcuts.svelte';
  import {
    applyNativePlatformAttribute,
    isTauriRuntime,
    listenNativeMenu,
    listenSettingsSync,
    openNativeImportPicker,
    openNativeSavePicker,
    openSettingsNativeWindow,
    toggleNativeFullScreen,
  } from './lib/adapters/tauri-native';
  import { bootstrapApp, IpcCallError } from './lib/ipc/client';
  import { subscribeDomainEvents } from './lib/ipc/events';
  import {
    formatBytesLabel,
    ipcCommands,
    mapSessionFlashcardItem,
    mapSessionGameRound,
    mapSessionQaItem,
  } from './lib/ipc/commands';
  import { playSoundCue } from './lib/ipc/audio';
  import {
    FIXTURE_GAMES,
    FIXTURE_FLASHCARDS,
    FIXTURE_QA_ITEMS,
  } from './lib/fixtures/app.fixture';
  import type { GameTemplateId, TopicItem } from './lib/types/domain';

  import AppShell from './components/common/AppShell.svelte';
  import Button from './components/primitives/Button.svelte';
  import GlobalSearch from './components/common/GlobalSearch.svelte';
  import SmartImportModal, { type PendingImportFile } from './components/common/SmartImportModal.svelte';
  import ImportDialogs, { type ImportDialogKind } from './components/common/ImportDialogs.svelte';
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
  let stagedImportFiles = $state<PendingImportFile[] | undefined>(undefined);
  let dragDepth = $state(0);
  const draggingOver = $derived(dragDepth > 0);
  let topicPickerOpen = $state(false);
  let libraryPopup = $state<LibraryPopupSpec | null>(null);
  let learningPopup = $state<LearningPopupSpec | null>(null);
  let popupTargetTopic = $state<TopicItem | null>(null);
  let popupTargetFolderId = $state<string | null>(null);
  let bulkTargetTopicIds = $state<string[]>([]);
  let pendingLessonDraft = $state<{ title: string; markdown: string; keywords: string } | null>(null);
  let wrongPasswordJobId = $state<string | null>(null);
  let dismissedImportPromptIds = $state<Record<string, boolean>>({});

  // Interactive learning session state
  let slideIndex = $state(0);
  let slideNavOpen = $state(false);
  let fcIndex = $state(0);
  let fcFlipped = $state(false);
  let qaIndex = $state(0);
  let qaPhase = $state<'before' | 'after-correct' | 'after-wrong' | 'self-compare' | 'skipped' | 'assisted'>('before');
  let qaSelectedOpt = $state<string | null>(null);
  let qaBoolean = $state<boolean | null>(null);
  let qaFreeText = $state('');
  let qaClozeAnswer = $state('');
  let qaSelfRating = $state<'correct' | 'partial' | 'wrong' | null>(null);
  let resultVariant = $state<ResultSessionVariant>('qa');
  let activeGameId = $state<GameTemplateId>('G-T01');
  let gameRoundIndex = $state(0);
  let sessionStartedAt = $state<number>(Date.now());
  let lastReportPayload = $state<{ reason: string; note: string; skipCurrent: boolean } | null>(null);

  const headerTitle = $derived.by(() => {
    if (appStore.activeTab === 'library') return 'Thư viện';
    if (appStore.activeTab === 'learning') return 'Học tập';
    return 'Tổng quan';
  });

  const activeTopic = $derived(appStore.learningTopic);
  const activeChapter = $derived(
    activeTopic?.chapters[appStore.learningChapterIndex] ?? activeTopic?.chapters[0],
  );
  const activeLesson = $derived(
    activeChapter?.lessons[appStore.learningLessonIndex] ??
      activeChapter?.lessons[2] ??
      activeChapter?.lessons[0],
  );
  const activeSlides = $derived(activeLesson?.slides ?? []);
  const activeFlashcards = $derived.by(() => {
    if (isTauriRuntime() && appStore.activeSession?.mode === 'flashcard') {
      return appStore.activeSession.items.map((it) =>
        mapSessionFlashcardItem(it, activeChapter?.title ?? 'Chương 1'),
      );
    }
    if (activeTopic?.flashcards.length) return activeTopic.flashcards;
    return isTauriRuntime() ? [] : FIXTURE_FLASHCARDS;
  });
  const activeQuestions = $derived.by(() => {
    if (isTauriRuntime() && appStore.activeSession?.mode === 'qa') {
      return appStore.activeSession.items.map((it) =>
        mapSessionQaItem(it, activeChapter?.title ?? 'Chương 1'),
      );
    }
    if (activeTopic?.questions.length) return activeTopic.questions;
    return isTauriRuntime() ? [] : FIXTURE_QA_ITEMS;
  });
  const activeGameRound = $derived.by(() => {
    if (
      isTauriRuntime() &&
      appStore.activeSession?.mode === 'game' &&
      appStore.activeSession.items.length > 0
    ) {
      const it = appStore.activeSession.items[gameRoundIndex] ?? appStore.activeSession.items[0];
      return mapSessionGameRound(it);
    }
    return getActiveGameRound(activeGameId);
  });
  const qaNavStatuses = $derived.by(() => {
    if (!isTauriRuntime() || appStore.activeSession?.mode !== 'qa') return undefined;
    return appStore.activeSession.items.map((it, idx) => {
      if (idx === qaIndex) return 'current' as const;
      if (it.phase === 'skipped') return 'skipped' as const;
      if (it.latest_outcome === 'correct' || it.latest_outcome === 'self_correct') return 'correct' as const;
      if (it.latest_outcome === 'wrong' || it.latest_outcome === 'self_wrong') return 'wrong' as const;
      return 'todo' as const;
    });
  });
  const realSessionSummary = $derived.by(() => {
    if (!isTauriRuntime() || !appStore.activeSession) return null;
    const s = appStore.activeSession;
    const rs = s.result_summary;
    const total = rs?.planned_count ?? s.items.length;
    const correct =
      s.mode === 'flashcard'
        ? s.items.filter((i) => i.latest_outcome === 'good' || i.latest_outcome === 'easy').length
        : (rs?.independent_correct ?? 0);
    const wrong =
      s.mode === 'flashcard'
        ? s.items.filter((i) => i.latest_outcome === 'again' || i.latest_outcome === 'hard').length
        : (rs?.independent_wrong ?? 0);
    const detailItems = s.items.map((it, i) => ({
      id: it.id,
      text: String(
        it.public_payload?.question ??
          it.public_payload?.statement ??
          it.public_payload?.term ??
          it.public_payload?.text ??
          `Mục ${i + 1}`,
      ),
      correct:
        it.latest_outcome === 'correct' ||
        it.latest_outcome === 'self_correct' ||
        it.latest_outcome === 'good' ||
        it.latest_outcome === 'easy',
    }));
    return {
      total,
      correct,
      wrong,
      skipped: rs?.skipped_count ?? 0,
      assisted: rs?.assisted_count ?? 0,
      durationMinutes: Math.max(1, Math.round((s.active_duration_ms || Date.now() - sessionStartedAt) / 60000)),
      detailItems,
    };
  });

  function notifyError(err: unknown, fallback: string) {
    const msg = err instanceof IpcCallError ? err.message : fallback;
    toastStore.push({ title: msg, variant: 'error' });
  }

  async function openSettings(deepLink?: string) {
    const openedNative = await openSettingsNativeWindow(deepLink);
    if (!openedNative) {
      if (deepLink === 'ai') appStore.fallbackSettingsGroup = 'ai';
      else if (deepLink === 'data') appStore.fallbackSettingsGroup = 'data';
      else appStore.fallbackSettingsGroup = 'general';
      appStore.fallbackSettingsOpen = true;
    }
  }

  async function pickAndStageImportPaths(paths?: string[]) {
    if (!isTauriRuntime()) {
      importOpen = true;
      return;
    }
    const chosen = paths ?? (await openNativeImportPicker());
    if (!chosen || chosen.length === 0) {
      importOpen = true;
      return;
    }
    try {
      const handles = await ipcCommands.registerImportPaths(chosen);
      const mapped: PendingImportFile[] = handles.map((h) => ({
        id: h.handle_id,
        name: h.display_name,
        sizeLabel: formatBytesLabel(h.byte_length),
        error: h.error ?? undefined,
      }));
      const prev = stagedImportFiles ?? [];
      const merged = [...prev];
      for (const item of mapped) {
        if (!merged.some((x) => x.id === item.id)) merged.push(item);
      }
      stagedImportFiles = merged;
      importOpen = true;
    } catch (err) {
      notifyError(err, 'Không thể đăng ký tệp tài liệu.');
    }
  }

  async function exportTopics(topicIds: string[]) {
    if (topicIds.length === 0) return;
    if (!isTauriRuntime()) {
      toastStore.push({ title: 'Mở hộp thoại xuất kiến thức (UI preview)', variant: 'info' });
      return;
    }
    const dest = await openNativeSavePicker('knowledge-export.json', 'Xuất gói kiến thức');
    if (!dest) return;
    try {
      const count = await ipcCommands.exportKnowledge(topicIds, dest);
      toastStore.push({ title: `Đã xuất ${count} chủ đề ra tệp JSON`, variant: 'success' });
    } catch (err) {
      notifyError(err, 'Không thể xuất kiến thức.');
    }
  }

  function startSmartContinue(topicOverride?: TopicItem | null) {
    const t = topicOverride ?? activeTopic;
    if (!t) return;
    if (t.id !== appStore.learningTopicId) appStore.learningTopicId = t.id;
    let targetChIdx = 0;
    let targetLesIdx = 0;
    let goSummary = false;
    const chIdx = t.chapters.findIndex(
      (c) => !c.summaryCompleted || c.lessons.some((l) => !l.completed),
    );
    if (chIdx >= 0) {
      targetChIdx = chIdx;
      const ch = t.chapters[chIdx];
      const lesIdx = ch.lessons.findIndex((l) => !l.completed);
      if (lesIdx >= 0) {
        targetLesIdx = lesIdx;
      } else {
        targetLesIdx = Math.max(0, ch.lessons.length - 1);
        goSummary = true;
      }
    }
    appStore.learningChapterIndex = targetChIdx;
    appStore.learningLessonIndex = targetLesIdx;
    const les = t.chapters[targetChIdx]?.lessons[targetLesIdx];
    slideIndex = Math.max(0, Math.min((les?.slideCount ?? 1) - 1, (les?.currentSlideIndex ?? 1) - 1));
    appStore.startLearningMode(goSummary ? 'summary' : 'slide', t.id);
  }

  async function startRealPracticeSession(
    kind: 'flashcard' | 'qa' | 'game',
    gameType?: GameTemplateId,
    options?: { scopeKind?: string; submode?: string },
  ) {
    const topic = activeTopic;
    const ch = activeChapter;
    sessionStartedAt = Date.now();
    qaBoolean = null;
    qaFreeText = '';
    qaClozeAnswer = '';
    qaSelfRating = null;
    gameRoundIndex = 0;
    if (!isTauriRuntime() || !topic) {
      if (kind === 'flashcard') {
        fcIndex = 0;
        fcFlipped = false;
        appStore.startLearningMode('flashcard');
      } else if (kind === 'qa') {
        qaIndex = 0;
        qaPhase = 'before';
        qaSelectedOpt = null;
        appStore.startLearningMode('qa');
      } else {
        appStore.startLearningMode('game-select');
      }
      return;
    }
    const resolvedScope =
      options?.scopeKind ??
      (appStore.learningMode === 'total-review' || !ch ? 'topic' : 'chapter');
    try {
      const snap = await ipcCommands.startOrResumeSession({
        scopeKind: resolvedScope,
        topicId: topic.id,
        chapterId: resolvedScope === 'chapter' ? (ch?.id ?? null) : null,
        mode: kind,
        submode: options?.submode ?? (kind === 'flashcard' ? 'due' : 'practice'),
        gameType: gameType ?? null,
      });
      appStore.activeSession = snap;
      if (kind === 'flashcard') {
        fcIndex = Math.min(Math.max(0, snap.cursor_index), Math.max(0, snap.items.length - 1));
        fcFlipped = false;
        appStore.startLearningMode('flashcard', topic.id);
      } else if (kind === 'qa') {
        qaIndex = Math.min(Math.max(0, snap.cursor_index), Math.max(0, snap.items.length - 1));
        qaPhase = 'before';
        qaSelectedOpt = null;
        appStore.startLearningMode('qa', topic.id);
      } else if (gameType) {
        activeGameId = gameType;
        gameRoundIndex = Math.min(Math.max(0, snap.cursor_index), Math.max(0, snap.items.length - 1));
        if (gameType === 'G-T01') appStore.startLearningMode('game-match', topic.id);
        else if (gameType === 'G-T02') appStore.startLearningMode('game-order', topic.id);
        else if (gameType === 'G-T03') appStore.startLearningMode('game-find', topic.id);
        else appStore.startLearningMode('game-complete', topic.id);
      } else {
        appStore.startLearningMode('game-select', topic.id);
      }
    } catch (err) {
      if (err instanceof IpcCallError && (err.code === 'LEARNING_GATE_LOCKED' || err.code === 'GATE_LOCKED')) {
        learningPopup = 'POP-23';
      } else if (
        err instanceof IpcCallError &&
        (err.code === 'NO_DUE_CARDS' || err.code === 'NO_ELIGIBLE_CONTENT')
      ) {
        learningPopup = 'POP-29';
      } else {
        notifyError(err, 'Không thể bắt đầu phiên luyện tập.');
      }
    }
  }

  function handleMenuAction(action: string) {
    if (action === 'nav.dashboard' || action === 'view.dashboard') appStore.setTab('dashboard');
    else if (action === 'nav.library' || action === 'view.library') appStore.setTab('library');
    else if (action === 'nav.learning' || action === 'view.learning') appStore.setTab('learning');
    else if (action === 'nav.search' || action === 'edit.find') searchOpen = true;
    else if (action === 'file.import') {
      stagedImportFiles = isTauriRuntime() ? [] : undefined;
      importOpen = true;
    } else if (action === 'file.new_topic') {
      appStore.setTab('library');
      libraryPopup = 'POP-06';
    } else if (action === 'file.save') {
      toastStore.push({ title: 'Đã lưu bản nháp hiện tại', variant: 'success' });
    } else if (action === 'file.export') {
      const targetIds = appStore.selectedTopic
        ? [appStore.selectedTopic.id]
        : appStore.topics.map((t) => t.id);
      void exportTopics(targetIds);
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
      toastStore.push({ title: 'Knowledge hoạt động 100% offline trên máy Mac.', variant: 'info' });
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
      else if (k === 'o') {
        e.preventDefault();
        stagedImportFiles = isTauriRuntime() ? [] : undefined;
        importOpen = true;
      }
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
          void handleFlipFlashcard();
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
    let unlistenEvents: () => void = () => {};
    let unlistenDragDrop: () => void = () => {};

    void (async () => {
      // Subscribe BEFORE snapshot (Spec H §5)
      unlistenEvents = await subscribeDomainEvents({
        onKnowledgeChanged: () => {
          void appStore.hydrateAll();
        },
        onSessionChanged: () => {
          void appStore.hydrateAll();
        },
        onSettingsChanged: () => {
          void settingsStore.hydrateFromBackend();
        },
        onTaskUpdated: () => {
          void tasksStore.hydrateFromBackend(true);
        },
        onTaskFinished: () => {
          void tasksStore.hydrateFromBackend(false);
          void appStore.hydrateAll();
          playSoundCue('task');
        },
        onGenerationReset: () => {
          appStore.resetAfterGenerationChange();
          void settingsStore.hydrateFromBackend();
        },
      });

      if (isTauriRuntime()) {
        await bootstrapApp();
        await Promise.all([settingsStore.hydrateFromBackend(), appStore.hydrateAll()]);
        try {
          const { getCurrentWebview } = await import('@tauri-apps/api/webview');
          unlistenDragDrop = await getCurrentWebview().onDragDropEvent((event) => {
            if (event.payload.type === 'enter' || event.payload.type === 'over') {
              dragDepth = 1;
            } else if (event.payload.type === 'leave') {
              dragDepth = 0;
            } else if (event.payload.type === 'drop') {
              dragDepth = 0;
              const paths = event.payload.paths ?? [];
              if (paths.length > 0) {
                void pickAndStageImportPaths(paths);
              }
            }
          });
        } catch {
          // webview drag-drop optional
        }
      }
    })();

    void listenNativeMenu(handleMenuAction).then((fn) => { unlistenMenu = fn; });
    void listenSettingsSync((payload) => {
      settingsStore.applyRemoteSnapshot(payload);
    }).then((fn) => { unlistenSync = fn; });

    return () => {
      stopTheme();
      window.removeEventListener('resize', updateSize);
      window.removeEventListener('keydown', handleGlobalKeydown);
      unlistenMenu();
      unlistenSync();
      unlistenEvents();
      unlistenDragDrop();
    };
  });

  const activeImportPrompt = $derived.by(() => {
    const waiting = tasksStore.jobs.find(
      (j) =>
        (j.status === 'waiting_duplicate' || j.status === 'waiting_password') &&
        !dismissedImportPromptIds[j.id],
    );
    if (!waiting) return null;
    const kind: ImportDialogKind =
      waiting.status === 'waiting_duplicate'
        ? 'POP-03'
        : wrongPasswordJobId === waiting.id
          ? 'POP-04-wrong'
          : 'POP-04';
    return { job: waiting, kind };
  });

  function mapTopicMenuAction(action: string, topic: TopicItem) {
    bulkTargetTopicIds = [];
    popupTargetTopic = topic;
    if (action === 'edit') libraryPopup = 'POP-08';
    else if (action === 'move') libraryPopup = 'POP-09';
    else if (action === 'duplicate') libraryPopup = 'POP-10';
    else if (action === 'delete') libraryPopup = 'POP-11';
    else if (action === 'export') void exportTopics([topic.id]);
  }

  function mapTopicDetailPopup(popId: string) {
    bulkTargetTopicIds = [];
    popupTargetTopic = appStore.selectedTopic;
    if (popId === 'POP-21') {
      const t = appStore.selectedTopic;
      const src = t?.sources[0];
      if (isTauriRuntime() && src) {
        void ipcCommands
          .openSourceExternal(src.id)
          .then(() => {
            toastStore.push({ title: `Đã chuẩn bị bản gốc: ${src.filename}`, variant: 'success' });
          })
          .catch((err) => notifyError(err, 'Không thể xuất bản gốc.'));
      } else {
        toastStore.push({ title: 'Xuất bản gốc tài liệu (UI preview)', variant: 'info' });
      }
      return;
    }
    const allowed: LibraryPopupSpec[] = [
      'POP-06', 'POP-08', 'POP-09', 'POP-10', 'POP-11', 'POP-12', 'POP-13',
      'POP-14', 'POP-15', 'POP-16', 'POP-17', 'POP-18', 'POP-19', 'POP-20',
    ];
    if (allowed.includes(popId as LibraryPopupSpec)) {
      libraryPopup = popId as LibraryPopupSpec;
    }
  }

  function resolveEditorSlideEntity(topic: TopicItem | null) {
    if (!topic) return { entityId: null as string | null, title: 'Nguyên tắc viết Prompt', markdown: '', chapterLabel: 'Chương 1' };
    for (const ch of topic.chapters) {
      for (const les of ch.lessons) {
        if (les.id === appStore.libraryEditorLessonId || les.slides.some((s) => s.id === appStore.libraryEditorLessonId)) {
          const sl = les.slides.find((s) => s.id === appStore.libraryEditorLessonId) ?? les.slides[0];
          const bodyText =
            sl && 'points' in sl && Array.isArray(sl.points)
              ? sl.points.map((p: { heading?: string; body?: string }) => `- ${p.body || p.heading || ''}`).join('\n')
              : sl && 'definition' in sl
                ? String(sl.definition ?? '')
                : `## ${les.title}`;
          return {
            entityId: sl?.id ?? les.id,
            title: sl?.title ?? les.title,
            markdown: bodyText,
            chapterLabel: ch.title,
          };
        }
      }
    }
    const firstCh = topic.chapters[0];
    const firstLes = firstCh?.lessons[0];
    const firstSl = firstLes?.slides[0];
    return {
      entityId: firstSl?.id ?? firstLes?.id ?? null,
      title: firstSl?.title ?? firstLes?.title ?? 'Bài mới',
      markdown: '## Nội dung bài học\n- Ý chính 1',
      chapterLabel: firstCh?.title ?? 'Chương 1',
    };
  }

  async function handleLibraryPopupConfirm(payload?: Record<string, unknown>) {
    const spec = libraryPopup;
    const targetTopic = popupTargetTopic ?? appStore.selectedTopic;
    const targetIds = bulkTargetTopicIds.length > 0 ? [...bulkTargetTopicIds] : targetTopic ? [targetTopic.id] : [];
    libraryPopup = null;
    if (!spec) return;

    if (!isTauriRuntime()) {
      bulkTargetTopicIds = [];
      toastStore.push({ title: 'Đã lưu thay đổi (UI preview)', variant: 'success' });
      return;
    }

    try {
      if (spec === 'POP-06-folder') {
        const name = String(payload?.name ?? '').trim();
        if (!name) return;
        await ipcCommands.createFolder(name);
        await appStore.hydrateAll();
        toastStore.push({ title: `Đã tạo thư mục “${name}”`, variant: 'success' });
      } else if (spec === 'POP-06') {
        const title = String(payload?.name ?? '').trim();
        const description = String(payload?.description ?? '').trim();
        const folderId = payload?.folderId ? String(payload.folderId) : null;
        if (!title) return;
        const created = await ipcCommands.createTopic(title, description, folderId);
        await appStore.hydrateAll();
        appStore.openTopicDetail(created.id);
        toastStore.push({ title: `Đã tạo chủ đề “${title}”`, variant: 'success' });
      } else if (spec === 'POP-08-folder' && popupTargetFolderId) {
        const name = String(payload?.name ?? '').trim();
        if (!name) return;
        await ipcCommands.renameFolder(popupTargetFolderId, name);
        await appStore.hydrateAll();
        toastStore.push({ title: 'Đã đổi tên thư mục', variant: 'success' });
      } else if (spec === 'POP-08' && targetTopic) {
        const title = String(payload?.name ?? targetTopic.title).trim();
        const desc = String(payload?.description ?? targetTopic.description).trim();
        await ipcCommands.updateTopicMetadata(targetTopic.id, title, desc);
        await appStore.hydrateAll();
        toastStore.push({ title: 'Đã cập nhật thông tin chủ đề', variant: 'success' });
      } else if (spec === 'POP-09' && targetIds.length > 0) {
        const destFolderId = String(payload?.folderId ?? '');
        if (!destFolderId) return;
        await ipcCommands.moveTopics(targetIds, destFolderId);
        bulkTargetTopicIds = [];
        await appStore.hydrateAll();
        toastStore.push({ title: `Đã di chuyển ${targetIds.length} chủ đề`, variant: 'success' });
      } else if (spec === 'POP-10' && targetTopic) {
        const newTitle = payload?.name ? String(payload.name).trim() : null;
        const folderId = payload?.folderId ? String(payload.folderId) : null;
        await ipcCommands.duplicateTopic(targetTopic.id, newTitle, folderId);
        await appStore.hydrateAll();
        toastStore.push({ title: 'Đã nhân bản chủ đề', variant: 'success' });
      } else if (spec === 'POP-11-folder' && popupTargetFolderId) {
        await ipcCommands.deleteFolder(popupTargetFolderId);
        await appStore.hydrateAll();
        toastStore.push({ title: 'Đã xóa thư mục', variant: 'info' });
      } else if (spec === 'POP-11' && targetIds.length > 0) {
        const impact = await ipcCommands.getDeleteTopicsImpact(targetIds);
        await ipcCommands.deleteTopics(targetIds, impact.token);
        bulkTargetTopicIds = [];
        await appStore.hydrateAll();
        toastStore.push({ title: `Đã xóa ${targetIds.length} chủ đề`, variant: 'info' });
      } else if (spec === 'POP-12' && targetTopic && targetTopic.sources[0]) {
        await ipcCommands.detachSource(targetTopic.id, targetTopic.sources[0].id);
        await appStore.refreshTopicDetail(targetTopic.id);
        toastStore.push({ title: 'Đã gỡ liên kết nguồn', variant: 'info' });
      } else if (spec === 'POP-13' && targetTopic) {
        const tplId = String(payload?.templateId ?? 'S-T03');
        const firstSlide = targetTopic.chapters[0]?.lessons[0]?.slides[0];
        if (firstSlide) {
          await ipcCommands.publishContentRevision(firstSlide.id, firstSlide.title, {
            template_id: tplId,
            title: firstSlide.title,
            points: [{ id: 'p1', heading: firstSlide.title, body: firstSlide.title }],
          });
          await appStore.refreshTopicDetail(targetTopic.id);
          toastStore.push({ title: `Đã đổi template sang ${tplId}`, variant: 'success' });
        }
      } else if (spec.startsWith('POP-14') && targetTopic) {
        const tplId = String(payload?.templateId ?? 'F-T01');
        const front = String(payload?.front ?? 'Câu hỏi mới').trim();
        const back = String(payload?.back ?? 'Đáp án').trim();
        const entityPayload =
          tplId === 'F-T02'
            ? { template_id: 'F-T02', term: front, definition: back }
            : tplId === 'F-T03'
              ? { template_id: 'F-T03', text: `${front} {{blank:b1}}`, blanks: [{ id: 'b1', answer: back }] }
              : { template_id: 'F-T01', question: front, answer: back };
        await ipcCommands.createPracticeEntity(targetTopic.id, targetTopic.chapters[0]?.lessons[0]?.id ?? null, front, entityPayload);
        await appStore.refreshTopicDetail(targetTopic.id);
        toastStore.push({ title: 'Đã lưu Flashcard mới', variant: 'success' });
      } else if (spec.startsWith('POP-15') && targetTopic) {
        const qText = String(payload?.question ?? 'Câu hỏi mới').trim();
        const explain = String(payload?.explanation ?? 'Giải thích kiến thức.').trim();
        const tplId = String(payload?.templateId ?? 'Q-T01');
        const entityPayload =
          tplId === 'Q-T02'
            ? { template_id: 'Q-T02', statement: qText, correct: Boolean(payload?.correctBoolean), explanation: explain }
            : tplId === 'Q-T03'
              ? { template_id: 'Q-T03', question: qText, reference_answer: String(payload?.refAnswer ?? explain), criteria: ['Đúng ý chính'] }
              : tplId === 'Q-T04'
                ? { template_id: 'Q-T04', text: qText.includes('{{blank') ? qText : `${qText} {{blank:b1}}`, blanks: [{ id: 'b1', accepted_answers: [String(payload?.clozeAnswer ?? 'Prompt')] }], normalization: 'vn_folded', explanation: explain }
                : { template_id: 'Q-T01', question: qText, options: [{ id: 'a', letter: 'A', text: 'Phương án A' }, { id: 'b', letter: 'B', text: 'Phương án B' }], correct_id: 'a', explanation: explain };
        await ipcCommands.createPracticeEntity(targetTopic.id, targetTopic.chapters[0]?.lessons[0]?.id ?? null, qText, entityPayload);
        await appStore.refreshTopicDetail(targetTopic.id);
        toastStore.push({ title: 'Đã lưu câu hỏi Q&A mới', variant: 'success' });
      } else if (spec === 'POP-18' && targetTopic) {
        const proposals = await ipcCommands.reprocessDocument(targetTopic.id, targetTopic.sources[0]?.id ?? null);
        await appStore.refreshTopicDetail(targetTopic.id);
        toastStore.push({
          title: `Đã tạo ${proposals.length} đề xuất cập nhật (xem trong Rà soát)`,
          variant: 'success',
        });
      } else if (spec === 'POP-19' && targetTopic && pendingLessonDraft) {
        const ed = resolveEditorSlideEntity(targetTopic);
        if (ed.entityId) {
          const bullets = pendingLessonDraft.markdown
            .split('\n')
            .map((l) => l.trim().replace(/^[-*•]\s+/, ''))
            .filter((l) => l.length > 0 && !l.startsWith('#'));
          await ipcCommands.publishContentRevision(ed.entityId, pendingLessonDraft.title, {
            template_id: 'S-T03',
            title: pendingLessonDraft.title,
            points: (bullets.length > 0 ? bullets : [pendingLessonDraft.title]).map((b, i) => ({
              id: `p-${i + 1}`,
              heading: `Ý ${i + 1}`,
              body: b,
            })),
          });
          pendingLessonDraft = null;
          appStore.libraryEditorLessonId = null;
          await appStore.refreshTopicDetail(targetTopic.id);
          toastStore.push({ title: 'Đã áp dụng nội dung bài học mới', variant: 'success' });
        }
      } else if (spec === 'POP-20') {
        if (payload?.saveDraft && pendingLessonDraft && targetTopic) {
          const ed = resolveEditorSlideEntity(targetTopic);
          if (ed.entityId) {
            await ipcCommands.saveContentDraft(ed.entityId, {
              title: pendingLessonDraft.title,
              markdown: pendingLessonDraft.markdown,
              keywords: pendingLessonDraft.keywords,
            });
          }
          toastStore.push({ title: 'Đã lưu bản nháp bài học', variant: 'success' });
        }
        pendingLessonDraft = null;
        appStore.libraryEditorLessonId = null;
      } else {
        toastStore.push({ title: 'Đã lưu thay đổi', variant: 'success' });
      }
    } catch (err) {
      notifyError(err, 'Không thể thực hiện thao tác.');
    }
  }

  async function handleFlipFlashcard() {
    fcFlipped = !fcFlipped;
    playSoundCue('flip');
    if (isTauriRuntime() && appStore.activeSession && fcFlipped) {
      const item = appStore.activeSession.items[fcIndex];
      if (item) {
        try {
          appStore.activeSession = await ipcCommands.revealFlashcard(appStore.activeSession.id, item.id);
        } catch {
          // non-fatal
        }
      }
    }
  }

  async function handleRateFlashcard(rating: 'again' | 'hard' | 'good' | 'easy') {
    const ratingNum: 1 | 2 | 3 | 4 =
      rating === 'again' ? 1 : rating === 'hard' ? 2 : rating === 'good' ? 3 : 4;
    playSoundCue(rating === 'again' ? 'wrong' : 'correct');
    if (isTauriRuntime() && appStore.activeSession) {
      const item = appStore.activeSession.items[fcIndex];
      if (item) {
        try {
          const next = await ipcCommands.gradeFlashcard(appStore.activeSession.id, item.id, ratingNum);
          appStore.activeSession = next;
          fcFlipped = false;
          if (next.status === 'completed') {
            playSoundCue('complete');
            resultVariant = 'flash';
            appStore.startLearningMode('result-session');
            return;
          }
          fcIndex = Math.min(Math.max(0, next.cursor_index), Math.max(0, activeFlashcards.length - 1));
          return;
        } catch (err) {
          notifyError(err, 'Không thể chấm thẻ.');
        }
      }
    }
    fcFlipped = false;
    fcIndex = (fcIndex + 1) % Math.max(1, activeFlashcards.length);
  }

  async function handleUndoFlashcard() {
    if (isTauriRuntime() && appStore.activeSession) {
      try {
        const prev = await ipcCommands.undoFlashcardGrade(appStore.activeSession.id);
        appStore.activeSession = prev;
        fcFlipped = false;
        fcIndex = Math.max(0, prev.cursor_index);
        return;
      } catch (err) {
        notifyError(err, 'Không thể hoàn tác.');
      }
    }
    fcFlipped = false;
    fcIndex = Math.max(0, fcIndex - 1);
  }

  function getActiveGameRound(id: GameTemplateId) {
    if (id === 'G-T01') return FIXTURE_GAMES.matching;
    if (id === 'G-T02') return FIXTURE_GAMES.order;
    if (id === 'G-T03') return FIXTURE_GAMES.find;
    return FIXTURE_GAMES.complete;
  }

  function startGame(id: GameTemplateId) {
    activeGameId = id;
    if (isTauriRuntime()) {
      void startRealPracticeSession('game', id);
      return;
    }
    if (id === 'G-T01') appStore.startLearningMode('game-match');
    else if (id === 'G-T02') appStore.startLearningMode('game-order');
    else if (id === 'G-T03') appStore.startLearningMode('game-find');
    else appStore.startLearningMode('game-complete');
  }

  const sessionBreadcrumb = $derived.by(() => {
    const chNum = activeChapter?.order ?? 1;
    const lesNum = activeLesson?.order ?? 1;
    const m = appStore.learningMode;
    if (m === 'slide') return `Chương ${chNum} / Bài ${lesNum}`;
    if (m === 'summary') return `Chương ${chNum} / Tổng kết`;
    if (m === 'post-chapter') return `Chương ${chNum} / Ôn luyện`;
    if (m === 'flashcard') return `Chương ${chNum} / Flashcard`;
    if (m === 'qa') return `Chương ${chNum} / Q&A`;
    if (m.startsWith('game')) return `Chương ${chNum} / Mini Game`;
    return `Chương ${chNum} / Kết quả`;
  });

  const sessionActiveKey = $derived.by(() => {
    const m = appStore.learningMode;
    if (m === 'summary') return 'summary';
    if (m === 'flashcard') return 'flashcard';
    if (m === 'qa') return 'qa';
    if (m.startsWith('game')) return 'game';
    return activeLesson?.id ?? 'les-3';
  });

  const practiceUnlocked = $derived(
    Boolean(activeChapter?.practiceUnlocked) ||
      (!isTauriRuntime() && appStore.learningMode !== 'slide' && appStore.learningMode !== 'summary'),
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
    if (!isTauriRuntime()) importOpen = true;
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
      allLessonsDone={Boolean(activeChapter?.lessons.every((l) => l.completed)) || appStore.learningMode !== 'slide'}
      summaryDone={Boolean(activeChapter?.summaryCompleted) || practiceUnlocked}
      onBack={() => appStore.exitLearningSession()}
      onToggleFocus={() => { appStore.learningFocusMode = !appStore.learningFocusMode; }}
      onToggleOutline={() => { appStore.learningOutlineOpen = !appStore.learningOutlineOpen; }}
      onSelectLesson={(lessonId) => {
        if (activeChapter) {
          const idx = activeChapter.lessons.findIndex((l) => l.id === lessonId);
          if (idx >= 0) appStore.learningLessonIndex = idx;
        }
        slideIndex = 0;
        appStore.startLearningMode('slide');
      }}
      onSelectSummary={() => appStore.startLearningMode('summary')}
      onSelectPractice={(kind) => {
        if (!practiceUnlocked) {
          learningPopup = 'POP-23';
          return;
        }
        void startRealPracticeSession(kind);
      }}
      onMenuAction={(id) => {
        if (id === 'source') {
          const src = activeTopic.sources[0];
          appStore.openSourceDocument(src?.id ?? null, src?.filename ?? 'Prompt.pdf', 1);
        }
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
          onComplete={async () => {
            if (appStore.learningMode === 'slide') {
              if (isTauriRuntime() && activeLesson && activeTopic) {
                try {
                  await ipcCommands.completeLesson(
                    activeLesson.id,
                    activeSlides.map((s) => s.id),
                  );
                  await appStore.refreshTopicDetail(activeTopic.id);
                } catch (err) {
                  notifyError(err, 'Không thể lưu tiến độ bài học.');
                }
              }
              playSoundCue('complete');
              if (isTauriRuntime() && activeChapter) {
                const updatedCh =
                  appStore.learningTopic?.chapters[appStore.learningChapterIndex] ?? activeChapter;
                const nextIdx = updatedCh.lessons.findIndex(
                  (l, i) => i > appStore.learningLessonIndex && !l.completed,
                );
                if (nextIdx >= 0) {
                  appStore.learningLessonIndex = nextIdx;
                  slideIndex = 0;
                  return;
                }
              }
              appStore.startLearningMode('summary');
            } else {
              if (isTauriRuntime() && activeChapter && activeTopic) {
                try {
                  await ipcCommands.completeChapterSummary(activeChapter.id);
                  await appStore.refreshTopicDetail(activeTopic.id);
                } catch (err) {
                  notifyError(err, 'Không thể hoàn thành tổng kết chương.');
                }
              }
              playSoundCue('complete');
              appStore.startLearningMode('post-chapter');
            }
          }}
          onOpenSource={() => {
            const src = activeTopic.sources[0];
            appStore.openSourceDocument(src?.id ?? null, src?.filename ?? 'Prompt.pdf', 1);
          }}
        />
      {:else if appStore.learningMode === 'post-chapter'}
        <PostChapterReviewView
          onStartFlashcard={() => void startRealPracticeSession('flashcard')}
          onStartQa={() => void startRealPracticeSession('qa')}
          onStartGame={() => void startRealPracticeSession('game')}
          onReplayContent={() => {
            slideIndex = 0;
            appStore.startLearningMode('slide');
          }}
          onViewResults={() => appStore.startLearningMode('result-progress')}
          onNextChapter={() => appStore.exitLearningSession()}
        />
      {:else if appStore.learningMode === 'flashcard'}
        {@const fcItems = appStore.activeSession?.items ?? []}
        {@const fcReviewed = fcItems.filter((i) => i.phase === 'resolved' || i.phase === 'waiting').length}
        {@const fcAgain = fcItems.filter((i) => i.latest_outcome === 'again').length}
        {@const fcSkipped = fcItems.filter((i) => i.phase === 'skipped').length}
        <FlashcardSessionView
          cards={activeFlashcards}
          chapterLabel={activeChapter?.title ?? 'Chương 1'}
          currentIndex={fcIndex}
          totalCount={isTauriRuntime() ? Math.max(1, appStore.activeSession?.planned_count ?? activeFlashcards.length) : 24}
          flipped={fcFlipped}
          compact={appStore.layout.isCompact}
          progressOpen={appStore.fcProgressOpen}
          isRealSession={isTauriRuntime()}
          reviewedCount={isTauriRuntime() ? fcReviewed : 8}
          againCount={isTauriRuntime() ? fcAgain : 2}
          skippedCount={isTauriRuntime() ? fcSkipped : 1}
          onFlip={() => void handleFlipFlashcard()}
          onRate={(r) => void handleRateFlashcard(r)}
          onUndo={() => void handleUndoFlashcard()}
          onSkip={async () => {
            fcFlipped = false;
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[fcIndex];
              if (item) {
                try {
                  const next = await ipcCommands.skipSessionItem(appStore.activeSession.id, item.id);
                  appStore.activeSession = next;
                  if (next.status === 'finished' || next.status === 'completed') {
                    resultVariant = 'flash';
                    appStore.startLearningMode('result-session');
                    return;
                  }
                  fcIndex = Math.min(Math.max(0, next.cursor_index), Math.max(0, activeFlashcards.length - 1));
                  return;
                } catch (err) {
                  notifyError(err, 'Không thể bỏ qua thẻ.');
                }
              }
            }
            fcIndex = (fcIndex + 1) % Math.max(1, activeFlashcards.length);
          }}
          onOpenSource={async () => {
            if (isTauriRuntime() && appStore.activeSession && !fcFlipped) {
              const item = appStore.activeSession.items[fcIndex];
              if (item) {
                try {
                  await ipcCommands.markItemAssisted(appStore.activeSession.id, item.id);
                } catch {
                  // non-fatal
                }
              }
            }
            const src = activeTopic.sources[0];
            appStore.openSourceDocument(src?.id ?? null, src?.filename ?? 'Prompt.pdf', 1);
          }}
          onPause={() => { learningPopup = 'POP-24'; }}
          onFinish={async () => {
            if (isTauriRuntime() && appStore.activeSession) {
              try {
                appStore.activeSession = await ipcCommands.finishOrPauseSession(
                  appStore.activeSession.id,
                  true,
                  Math.max(1000, Date.now() - sessionStartedAt),
                );
              } catch {
                // non-fatal
              }
            }
            playSoundCue('complete');
            resultVariant = 'flash';
            appStore.startLearningMode('result-session');
          }}
          onToggleProgress={(v) => { appStore.fcProgressOpen = v; }}
        />
      {:else if appStore.learningMode === 'qa'}
        <QaSessionView
          questions={activeQuestions}
          chapterLabel={activeChapter?.title ?? 'Chương 1'}
          currentIndex={qaIndex}
          totalCount={Math.max(1, activeQuestions.length)}
          phase={qaPhase}
          compact={appStore.layout.isCompact}
          navOpen={appStore.qaNavOpen}
          navStatuses={qaNavStatuses}
          selectedOptionId={qaSelectedOpt}
          selectedBoolean={qaBoolean}
          freeText={qaFreeText}
          clozeAnswer={qaClozeAnswer}
          selfRating={qaSelfRating}
          onSelectOption={(id) => { qaSelectedOpt = id; }}
          onSelectBoolean={(val) => { qaBoolean = val; }}
          onFreeTextChange={(val) => { qaFreeText = val; }}
          onClozeChange={(val) => { qaClozeAnswer = val; }}
          onCheck={async () => {
            const q = activeQuestions[qaIndex % Math.max(1, activeQuestions.length)];
            if (!q) return;
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[qaIndex];
              if (item) {
                let answerPayload: Record<string, unknown> = {};
                if (q.templateId === 'Q-T01') answerPayload = { option_id: qaSelectedOpt };
                else if (q.templateId === 'Q-T02') answerPayload = { value: qaBoolean };
                else if (q.templateId === 'Q-T03') answerPayload = { text: qaFreeText };
                else {
                  const bid = q.clozeBlanks?.[0]?.id ?? 'b1';
                  answerPayload = { blanks: { [bid]: qaClozeAnswer } };
                }
                try {
                  const snap = await ipcCommands.submitQaAnswer(
                    appStore.activeSession.id,
                    item.id,
                    answerPayload,
                  );
                  appStore.activeSession = snap;
                  const updated = snap.items.find((x) => x.id === item.id);
                  if (updated?.phase === 'self_compare' || q.templateId === 'Q-T03') {
                    qaPhase = 'self-compare';
                    playSoundCue('flip');
                  } else {
                    const ok = updated?.latest_outcome === 'correct';
                    qaPhase = ok ? 'after-correct' : 'after-wrong';
                    playSoundCue(ok ? 'correct' : 'wrong');
                  }
                  return;
                } catch (err) {
                  notifyError(err, 'Không thể kiểm tra câu trả lời.');
                  return;
                }
              }
            }
            if (q.templateId === 'Q-T03') {
              qaPhase = 'self-compare';
            } else {
              const isCorrect =
                q.templateId === 'Q-T02' ? qaBoolean === q.correctBoolean : qaSelectedOpt === q.correctOptionId;
              qaPhase = isCorrect ? 'after-correct' : 'after-wrong';
              playSoundCue(isCorrect ? 'correct' : 'wrong');
            }
          }}
          onSelfRate={async (level) => {
            qaSelfRating = level;
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[qaIndex];
              if (item) {
                const backendLevel =
                  level === 'correct' ? 'self_correct' : level === 'partial' ? 'self_partial' : 'self_wrong';
                try {
                  appStore.activeSession = await ipcCommands.submitSelfAssessment(
                    appStore.activeSession.id,
                    item.id,
                    backendLevel,
                  );
                } catch (err) {
                  notifyError(err, 'Không thể lưu tự đánh giá.');
                }
              }
            }
          }}
          onPrev={() => {
            qaIndex = Math.max(0, qaIndex - 1);
            qaPhase = 'before';
          }}
          onSkip={async () => {
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[qaIndex];
              if (item) {
                try {
                  const next = await ipcCommands.skipSessionItem(appStore.activeSession.id, item.id);
                  appStore.activeSession = next;
                  if (next.status === 'finished' || next.status === 'completed') {
                    resultVariant = 'qa';
                    appStore.startLearningMode('result-session');
                    return;
                  }
                } catch {
                  // non-fatal
                }
              }
            }
            qaIndex = (qaIndex + 1) % Math.max(1, activeQuestions.length);
            qaPhase = 'before';
            qaSelectedOpt = null;
            qaBoolean = null;
            qaFreeText = '';
            qaClozeAnswer = '';
            qaSelfRating = null;
          }}
          onNext={async () => {
            if (qaIndex >= activeQuestions.length - 1) {
              if (isTauriRuntime() && appStore.activeSession) {
                try {
                  appStore.activeSession = await ipcCommands.finishOrPauseSession(
                    appStore.activeSession.id,
                    true,
                    Math.max(1000, Date.now() - sessionStartedAt),
                  );
                } catch {
                  // non-fatal
                }
              }
              playSoundCue('complete');
              resultVariant = 'qa';
              appStore.startLearningMode('result-session');
            } else {
              qaIndex += 1;
              qaPhase = 'before';
              qaSelectedOpt = null;
              qaBoolean = null;
              qaFreeText = '';
              qaClozeAnswer = '';
              qaSelfRating = null;
            }
          }}
          onJumpTo={(idx) => {
            qaIndex = idx % Math.max(1, activeQuestions.length);
            qaPhase = 'before';
            qaSelectedOpt = null;
            qaBoolean = null;
            qaFreeText = '';
            qaClozeAnswer = '';
            qaSelfRating = null;
          }}
          onToggleNav={(v) => { appStore.qaNavOpen = v; }}
          onOpenSource={async () => {
            if (isTauriRuntime() && appStore.activeSession && qaPhase === 'before') {
              const item = appStore.activeSession.items[qaIndex];
              if (item) {
                try {
                  await ipcCommands.markItemAssisted(appStore.activeSession.id, item.id);
                } catch {
                  // non-fatal
                }
              }
            }
            const src = activeTopic.sources[0];
            appStore.openSourceDocument(src?.id ?? null, src?.filename ?? 'Prompt.pdf', 1);
          }}
          onBackToRoadmap={() => appStore.exitLearningSession()}
        />
      {:else if appStore.learningMode === 'game-select'}
        <GameSessionView
          view="select"
          showFourGames={true}
          chapterLabel={activeChapter?.title ?? 'Chương 1'}
          compact={appStore.layout.isCompact}
          gameCounts={isTauriRuntime()
            ? {
                'G-T01': (activeTopic.games ?? []).filter((g) => g.templateId === 'G-T01').length,
                'G-T02': (activeTopic.games ?? []).filter((g) => g.templateId === 'G-T02').length,
                'G-T03': (activeTopic.games ?? []).filter((g) => g.templateId === 'G-T03').length,
                'G-T04': (activeTopic.games ?? []).filter((g) => g.templateId === 'G-T04').length,
              }
            : undefined}
          onSelectGame={startGame}
        />
      {:else if appStore.learningMode.startsWith('game-')}
        <GameSessionView
          view="play"
          chapterLabel={activeChapter?.title ?? 'Chương 1'}
          roundData={activeGameRound}
          compact={appStore.layout.isCompact}
          roundIndex={gameRoundIndex}
          totalRounds={isTauriRuntime() ? Math.max(1, appStore.activeSession?.items.length ?? 1) : 1}
          onSubmitAction={async (action) => {
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[gameRoundIndex];
              if (item) {
                try {
                  const snap = await ipcCommands.submitGameAction(appStore.activeSession.id, item.id, action);
                  appStore.activeSession = snap;
                  const updated = snap.items.find((x) => x.id === item.id);
                  playSoundCue(updated?.latest_outcome === 'correct' ? 'correct' : 'wrong');
                } catch (err) {
                  notifyError(err, 'Không thể lưu kết quả vòng chơi.');
                }
              }
            }
          }}
          onAssist={async () => {
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[gameRoundIndex];
              if (item) {
                try {
                  await ipcCommands.markItemAssisted(appStore.activeSession.id, item.id);
                } catch {
                  // non-fatal
                }
              }
            }
          }}
          onSkip={async () => {
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[gameRoundIndex];
              if (item) {
                try {
                  appStore.activeSession = await ipcCommands.skipSessionItem(appStore.activeSession.id, item.id);
                } catch {
                  // non-fatal
                }
              }
              if (gameRoundIndex + 1 < appStore.activeSession.items.length) {
                gameRoundIndex += 1;
                return;
              }
            }
            playSoundCue('complete');
            resultVariant = 'game';
            appStore.startLearningMode('result-session');
          }}
          onPause={() => { learningPopup = 'POP-24'; }}
          onFinish={async () => {
            if (isTauriRuntime() && appStore.activeSession) {
              try {
                appStore.activeSession = await ipcCommands.finishOrPauseSession(
                  appStore.activeSession.id,
                  true,
                  Math.max(1000, Date.now() - sessionStartedAt),
                );
              } catch {
                // non-fatal
              }
            }
            playSoundCue('complete');
            resultVariant = 'game';
            appStore.startLearningMode('result-session');
          }}
          onNextRound={async () => {
            playSoundCue('game');
            if (isTauriRuntime() && appStore.activeSession) {
              if (gameRoundIndex + 1 < appStore.activeSession.items.length) {
                gameRoundIndex += 1;
                return;
              }
              try {
                appStore.activeSession = await ipcCommands.finishOrPauseSession(
                  appStore.activeSession.id,
                  true,
                  Math.max(1000, Date.now() - sessionStartedAt),
                );
              } catch {
                // non-fatal
              }
            }
            resultVariant = 'game';
            appStore.startLearningMode('result-session');
          }}
        />
      {:else if appStore.learningMode === 'result-session'}
        <ResultAndTotalViews
          view="result-session"
          variant={resultVariant}
          topic={activeTopic}
          chapterIndex={appStore.learningChapterIndex}
          sessionSummary={realSessionSummary}
          detailOpen={appStore.resultDetailOpen}
          onPrimaryAction={() => {
            if (resultVariant === 'flash') void startRealPracticeSession('flashcard');
            else if (resultVariant === 'game') void startRealPracticeSession('game', activeGameId);
            else void startRealPracticeSession('qa');
          }}
          onSecondaryAction={() => {
            if (resultVariant === 'game') appStore.startLearningMode('game-select');
            else appStore.startLearningMode('post-chapter');
          }}
          onUndoLastCard={() => {
            void handleUndoFlashcard();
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
          chapterIndex={appStore.learningChapterIndex}
          detailOpen={appStore.resultDetailOpen}
          onSecondaryAction={() => appStore.startLearningMode('slide')}
          onToggleDetail={(v) => { appStore.resultDetailOpen = v; }}
          onBackToLearning={() => appStore.exitLearningSession()}
          onStartPractice={(kind) => void startRealPracticeSession(kind)}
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
        <Button
          variant="primary"
          size="sm"
          onclick={() => {
            stagedImportFiles = isTauriRuntime() ? [] : undefined;
            importOpen = true;
          }}
        >
          Nhập tài liệu
        </Button>
      {/snippet}

      {#if appStore.activeTab === 'dashboard'}
        <DashboardPage
          topics={appStore.topics}
          layout={appStore.layout}
          snapshot={appStore.dashboardSnapshot}
          dueCount={isTauriRuntime() ? (appStore.dashboardSnapshot?.due_count ?? 0) : 24}
          dueTopicCount={isTauriRuntime() ? appStore.topics.length : 3}
          onImport={() => {
            stagedImportFiles = isTauriRuntime() ? [] : undefined;
            importOpen = true;
          }}
          onContinueStudy={(topicId) => {
            const target = appStore.topics.find((t) => t.id === topicId);
            startSmartContinue(target);
          }}
          onStartReview={() => void startRealPracticeSession('flashcard', undefined, { scopeKind: 'topic', submode: 'due' })}
          onOpenTopic={(topicId) => appStore.openTopicDetail(topicId)}
          onViewLibrary={() => appStore.setTab('library')}
        />
      {:else if appStore.activeTab === 'library'}
        {#if appStore.libraryEditorLessonId}
          {@const edTarget = resolveEditorSlideEntity(appStore.selectedTopic)}
          <LessonEditorPage
            layout={appStore.layout}
            chapterLabel={edTarget.chapterLabel}
            initialTitle={edTarget.title}
            initialMarkdown={edTarget.markdown}
            sourceVersionId={appStore.selectedTopic?.sources[0]?.id ?? null}
            sourceFilename={appStore.selectedTopic?.sources[0]?.filename ?? 'Prompt.pdf'}
            onBack={(dirty) => {
              if (dirty && isTauriRuntime()) {
                libraryPopup = 'POP-20';
              } else {
                appStore.libraryEditorLessonId = null;
              }
            }}
            onSaveDraft={async (draft) => {
              if (isTauriRuntime() && edTarget.entityId) {
                try {
                  await ipcCommands.saveContentDraft(edTarget.entityId, {
                    title: draft.title,
                    markdown: draft.markdown,
                    keywords: draft.keywords,
                  });
                } catch (err) {
                  notifyError(err, 'Không thể lưu bản nháp.');
                  return;
                }
              }
              toastStore.push({ title: 'Đã lưu bản nháp bài học', variant: 'success' });
            }}
            onApply={(draft) => {
              pendingLessonDraft = draft;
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
            onStartStudy={() => startSmartContinue(appStore.selectedTopic)}
            onAddDocument={() => {
              stagedImportFiles = isTauriRuntime() ? [] : undefined;
              importOpen = true;
            }}
            onOpenSourceViewer={(srcId) => {
              const src = appStore.selectedTopic?.sources.find((s) => s.id === srcId) ?? appStore.selectedTopic?.sources[0];
              appStore.openSourceDocument(src?.id ?? null, src?.filename ?? 'Prompt.pdf', 1);
            }}
            onOpenExternalSource={async (srcId) => {
              if (isTauriRuntime()) {
                try {
                  await ipcCommands.openSourceExternal(srcId);
                } catch (err) {
                  notifyError(err, 'Không thể mở tài liệu ngoài ứng dụng.');
                }
              } else {
                toastStore.push({ title: 'Mở tài liệu gốc ngoài ứng dụng (UI preview)', variant: 'info' });
              }
            }}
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
            onQuickAction={(topic) => startSmartContinue(topic)}
            onOpenCreateTopic={() => {
              bulkTargetTopicIds = [];
              libraryPopup = 'POP-06';
            }}
            onOpenCreateFolder={() => {
              bulkTargetTopicIds = [];
              libraryPopup = 'POP-06-folder';
            }}
            onOpenFolderManager={() => { appStore.folderManagerOpen = true; }}
            onTopicMenuAction={mapTopicMenuAction}
            onBulkAction={(action, selectedIds) => {
              bulkTargetTopicIds = [...selectedIds];
              const first = appStore.topics.find((t) => selectedIds.includes(t.id)) ?? null;
              popupTargetTopic = first;
              if (action === 'move') libraryPopup = 'POP-09';
              else if (action === 'delete') libraryPopup = 'POP-11';
              else {
                bulkTargetTopicIds = [];
                void exportTopics(selectedIds);
              }
            }}
          />
        {/if}
      {:else if appStore.activeTab === 'learning'}
        {#if appStore.learningMode === 'total-review' && activeTopic}
          <ResultAndTotalViews
            view="total-review"
            topic={activeTopic}
            onStartPractice={(kind) => void startRealPracticeSession(kind)}
          />
        {:else if activeTopic}
          <LearningHomePage
            topic={activeTopic}
            compact={appStore.layout.isCompact}
            dueCount={isTauriRuntime() ? (appStore.dashboardSnapshot?.due_count ?? activeTopic.flashcards.length) : 24}
            dueTopicCount={isTauriRuntime() ? appStore.topics.length : 3}
            onChangeTopic={() => { topicPickerOpen = true; }}
            onContinueLearning={() => startSmartContinue()}
            onStartDueReview={() => void startRealPracticeSession('flashcard', undefined, { scopeKind: 'topic', submode: 'due' })}
            onOpenChapter={(chId) => {
              const idx = activeTopic.chapters.findIndex((c) => c.id === chId);
              if (idx >= 0) appStore.learningChapterIndex = idx;
              appStore.learningLessonIndex = 0;
              slideIndex = 0;
              appStore.startLearningMode('slide');
            }}
            onOpenProgress={() => appStore.startLearningMode('result-progress')}
            onOpenTotalReview={() => appStore.startLearningMode('total-review')}
          />
        {:else}
          <DashboardPage
            topics={[]}
            layout={appStore.layout}
            onImport={() => {
              stagedImportFiles = isTauriRuntime() ? [] : undefined;
              importOpen = true;
            }}
            onContinueStudy={() => {}}
            onStartReview={() => {}}
            onOpenTopic={() => {}}
            onViewLibrary={() => appStore.setTab('library')}
          />
        {/if}
      {/if}
    </AppShell>
  {/if}

  {#if appStore.sourceViewerOpen}
    <div class="overlay-drawer">
      <SourceViewer
        sourceVersionId={appStore.activeSourceVersionId}
        filename={appStore.activeSourceFilename}
        page={appStore.activeSourcePage}
        onOpenExternal={async () => {
          if (isTauriRuntime() && appStore.activeSourceVersionId) {
            try {
              await ipcCommands.openSourceExternal(appStore.activeSourceVersionId);
            } catch (err) {
              notifyError(err, 'Không thể mở tài liệu ngoài ứng dụng.');
            }
          } else {
            toastStore.push({ title: 'Mở tài liệu gốc ngoài ứng dụng (UI preview)', variant: 'info' });
          }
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
      onOpenEditor={(issue) => {
        appStore.reviewPanelOpen = false;
        appStore.libraryEditorLessonId =
          issue?.targetEntityId || appStore.selectedTopic?.chapters[0]?.lessons[0]?.id || 'les-3';
      }}
      onApplySelected={async (selectedIds) => {
        appStore.reviewPanelOpen = false;
        if (isTauriRuntime() && appStore.selectedTopic) {
          try {
            for (const id of selectedIds) {
              await ipcCommands.resolveReviewIssue(id, 'apply');
            }
            await appStore.refreshTopicDetail(appStore.selectedTopic.id);
            toastStore.push({ title: `Đã áp dụng ${selectedIds.length} đề xuất`, variant: 'success' });
          } catch (err) {
            notifyError(err, 'Không thể áp dụng đề xuất.');
          }
        } else {
          toastStore.push({ title: 'Đã áp dụng đề xuất đã chọn (UI preview)', variant: 'success' });
        }
      }}
      onClose={() => { appStore.reviewPanelOpen = false; }}
    />
  {/if}

  {#if appStore.folderManagerOpen}
    <FolderManagerPanel
      folders={appStore.folders}
      onAddFolder={() => { libraryPopup = 'POP-06-folder'; }}
      onRenameFolder={(folder) => {
        popupTargetFolderId = folder.id;
        libraryPopup = 'POP-08-folder';
      }}
      onDeleteFolder={(folder) => {
        popupTargetFolderId = folder.id;
        libraryPopup = 'POP-11-folder';
      }}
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
      topics={appStore.topics}
      initialFiles={stagedImportFiles}
      onAddFiles={() => void pickAndStageImportPaths()}
      onOpenAiSettings={() => {
        importOpen = false;
        void openSettings('ai');
      }}
      onSubmit={async (files, target, folderId) => {
        importOpen = false;
        if (isTauriRuntime()) {
          const validIds = files.filter((f) => !f.error).map((f) => f.id);
          if (validIds.length === 0) return;
          const targetMode: 'separate' | 'existing' | 'group' = target.startsWith('existing:')
            ? 'existing'
            : target === 'group'
              ? 'group'
              : 'separate';
          const targetTopicId = target.startsWith('existing:') ? target.slice('existing:'.length) : null;
          try {
            await ipcCommands.startImport({
              handle_ids: validIds,
              target_mode: targetMode,
              target_folder_id: folderId,
              target_topic_id: targetTopicId,
              group_title: targetMode === 'group' ? 'Chủ đề gộp mới' : null,
            });
            stagedImportFiles = [];
            await tasksStore.hydrateFromBackend(true);
            toastStore.push({ title: `Đang nhập ${validIds.length} tài liệu…`, variant: 'info' });
          } catch (err) {
            notifyError(err, 'Không thể bắt đầu nhập tài liệu.');
          }
          return;
        }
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
      targetTopic={popupTargetTopic ?? appStore.selectedTopic}
      targetFolder={appStore.folders.find((f) => f.id === popupTargetFolderId) ?? null}
      bulkCount={bulkTargetTopicIds.length}
      onClose={() => {
        libraryPopup = null;
        bulkTargetTopicIds = [];
      }}
      onConfirm={(payload) => void handleLibraryPopupConfirm(payload)}
    />
  {/if}

  {#if activeImportPrompt}
    <ImportDialogs
      kind={activeImportPrompt.kind}
      filename={activeImportPrompt.job.filename}
      existingTopicTitle={activeImportPrompt.job.detailLabel ?? 'Chủ đề đã tồn tại'}
      onClose={() => {
        dismissedImportPromptIds = {
          ...dismissedImportPromptIds,
          [activeImportPrompt.job.id]: true,
        };
      }}
      onAction={async (action, payload) => {
        const job = activeImportPrompt.job;
        if (!isTauriRuntime()) return;
        try {
          if (activeImportPrompt.kind === 'POP-03') {
            if (action === 'cancel_remaining') {
              tasksStore.cancelRemaining();
              return;
            } else {
              await ipcCommands.resolveDuplicate(
                job.id,
                action === 'independent' ? 'independent' : 'skip',
                Boolean(payload?.applyRemaining),
              );
            }
          } else {
            if (action === 'skip') {
              await ipcCommands.cancelJob(job.id);
              wrongPasswordJobId = null;
            } else if (action === 'unlock') {
              const pwd = String(payload?.password ?? '');
              const updated = await ipcCommands.submitPdfPassword(job.id, pwd);
              if (updated.state === 'waiting_password') {
                wrongPasswordJobId = job.id;
                await tasksStore.hydrateFromBackend(true);
                return;
              }
              wrongPasswordJobId = null;
            }
          }
          await Promise.all([tasksStore.hydrateFromBackend(false), appStore.hydrateAll()]);
        } catch (err) {
          wrongPasswordJobId = job.id;
          notifyError(err, 'Không thể xử lý hộp thoại nhập tài liệu.');
        }
      }}
    />
  {/if}

  <LearningPopups
    spec={learningPopup}
    chapterLabel={activeChapter?.title ?? 'Chương 1'}
    lessonChecklist={activeChapter
      ? [
          ...activeChapter.lessons.map((l) => ({ title: l.title, done: l.completed })),
          { title: 'Tổng kết chương', done: activeChapter.summaryCompleted },
        ]
      : undefined}
    processedCount={appStore.activeSession
      ? appStore.activeSession.items.filter((i) => i.phase !== 'front' && i.phase !== 'ready').length
      : 6}
    totalCount={appStore.activeSession?.items.length ?? 10}
    contextLabel={`${activeChapter?.title ?? 'Chương 1'} · ${appStore.learningMode.toUpperCase()}`}
    onReport={(payload) => {
      lastReportPayload = payload;
    }}
    onStartOptions={(opts) => {
      const sub = opts.scope === 'wrong' ? 'wrong_only' : 'practice';
      const sc = opts.scope === 'learned' ? 'topic' : 'chapter';
      void startRealPracticeSession(appStore.learningMode === 'flashcard' ? 'flashcard' : 'qa', undefined, {
        scopeKind: sc,
        submode: sub,
      });
    }}
    onClose={() => { learningPopup = null; }}
    onConfirm={async (action) => {
      const current = learningPopup;
      learningPopup = null;
      if (current === 'POP-26' && isTauriRuntime() && activeTopic) {
        const activeIdx =
          appStore.learningMode === 'qa'
            ? qaIndex
            : appStore.learningMode.startsWith('game-')
              ? gameRoundIndex
              : fcIndex;
        const activeSessItem = appStore.activeSession?.items[activeIdx];
        const entityId = activeSessItem?.entity_id ?? activeLesson?.id ?? activeTopic.id;
        const rp = lastReportPayload;
        lastReportPayload = null;
        try {
          await ipcCommands.reportContentIssue({
            entityId,
            reasonCode: rp?.reason || 'user_reported',
            note: rp?.note || 'Người dùng báo lỗi nội dung trong phiên học.',
            sessionId: appStore.activeSession?.id ?? null,
            itemId: activeSessItem?.id ?? null,
            skipCurrent: rp?.skipCurrent ?? (action === 'skip-and-report'),
          });
          toastStore.push({ title: 'Đã ghi nhận báo lỗi vào mục Rà soát', variant: 'info' });
        } catch (err) {
          notifyError(err, 'Không thể gửi báo lỗi nội dung.');
        }
        return;
      }
      if (action === 'finish-now') {
        if (isTauriRuntime() && appStore.activeSession) {
          try {
            await ipcCommands.finishOrPauseSession(
              appStore.activeSession.id,
              true,
              Math.max(1000, Date.now() - sessionStartedAt),
            );
          } catch {
            // non-fatal
          }
        }
        resultVariant = 'partial';
        appStore.startLearningMode('result-session');
      } else if (action === 'save-resume' || action === 'roadmap') {
        if (isTauriRuntime() && appStore.activeSession) {
          try {
            await ipcCommands.finishOrPauseSession(
              appStore.activeSession.id,
              false,
              Math.max(1000, Date.now() - sessionStartedAt),
            );
          } catch {
            // non-fatal
          }
        }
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
    onOpenDetails={() => {
      if (isTauriRuntime()) void tasksStore.hydrateFromBackend(true);
      else toastStore.push({ title: 'Xem chi tiết tác vụ nhập (UI preview)', variant: 'info' });
    }}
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
