<script lang="ts">
  const uiText = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { onMount, tick } from 'svelte';
  import { appStore } from './lib/stores/app-state.svelte';
  import { DeferredPauses } from './lib/learning/deferred-pauses';
  import { settingsStore } from './lib/stores/settings.svelte';
  import { tasksStore } from './lib/stores/tasks.svelte';
  import { toastStore } from './lib/stores/toast.svelte';
  import { isTypingTarget, matchesShortcut } from './lib/stores/shortcuts.svelte';
  import { getMessages, translateUi } from './lib/i18n';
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
  import { isCurrentDatabaseGeneration, getDatabaseGenerationId, generateRequestId, bootstrapApp, IpcCallError } from './lib/ipc/client';
  import { subscribeDomainEvents } from './lib/ipc/events';
  import {
    formatBytesLabel,
    ipcCommands,
    mapSessionFlashcardItem,
    mapSessionGameRound,
    mapSessionQaItem,
    mapSlidePayload,
    mapTopicProjectionToTopicItem,
    type EditorSourceSelection,
    type ImpactProjection,
    type TopicProjection,
    type EntityNodeProjection,
    type SessionSnapshot,
  } from './lib/ipc/commands';
  import { playSoundCue } from './lib/ipc/audio';
  import {
    FIXTURE_GAMES,
    FIXTURE_FLASHCARDS,
    FIXTURE_QA_ITEMS,
  } from './lib/fixtures/app.fixture';
  import type { GameTemplateId, SlideTemplateId, TopicItem } from './lib/types/domain';
  import {
    ContentValidationError,
    buildFlashcardPayload,
    readFlashcardClozeBlanks,
    buildGamePayload,
    buildQaPayload,
    GAME_COMPLETION_INPUT_ERROR,
    parseGameCompletionInput,
    gameRawFromRound,
    buildSlidePayload,
    slideKeywordsOf,
    slideMarkdownOf,
  } from './lib/content/payloads';
  import StateView from './components/common/StateView.svelte';

  import AppShell from './components/common/AppShell.svelte';
  import Button from './components/primitives/Button.svelte';
  import GlobalSearch, { type SearchResultRow } from './components/common/GlobalSearch.svelte';
  import { hasOpenModalLayer, resolveEscapeOwner, topModalOwner } from './lib/ui/modal-stack';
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
  import { assistedQaAnswerMatches } from './lib/learning/qa-feedback';
  import ResultAndTotalViews, { type ResultSessionVariant } from './components/learning/ResultAndTotalViews.svelte';
  import LearningPopups, { type LearningPopupSpec } from './components/learning/LearningPopups.svelte';
  import SettingsRoot from './SettingsRoot.svelte';
  import ModalDialog from './components/primitives/ModalDialog.svelte';

  let searchOpen = $state(false);
  let importOpen = $state(false);
  let importDefaultTarget = $state('auto');
  let importSubmitting = $state(false);
  let importEpoch = $state(0);
  let librarySelectionReset = $state(0);
  let stagedImportFiles = $state<PendingImportFile[] | undefined>(undefined);
  let dragDepth = $state(0);
  const draggingOver = $derived(dragDepth > 0);
  let topicPickerOpen = $state(false);
  let topicPickerFromDashboard = $state(false);
  let libraryPopup = $state<LibraryPopupSpec | null>(null);
  let libraryPopupSubmitting = $state(false);
  let libraryPopupEpoch = 0;
  let learningPopup = $state<LearningPopupSpec | null>(null);
  let learningPopupBusy = $state(false);
  let learningPopupOperation = 0;
  type PendingFinish = {requestId:string;generation:string;sessionId:string;sessionVersion:number;leaseId:string|null;action:string;segmentMs:number;practiceSeq:number};
  let pendingFinish = $state<PendingFinish | null>(null);
  let deleteImpact = $state<ImpactProjection | null>(null);
  let deleteImpactLoading = $state(false);
  let deleteImpactError = $state(false);
  let deleteImpactEpoch = 0;
  type PendingReport = {requestId:string;generation:string;sessionId:string|null;practiceSeq:number;mode:string;
    args:Parameters<typeof ipcCommands.reportContentIssue>[0];resume:Parameters<typeof ipcCommands.startOrResumeSession>[0]|null;
    segmentMs:number;durationBaseMs:number;needsRefresh:boolean;sourceRevisionId:string|null;sourcePhase:string|null;refreshRequestId:string|null};
  let pendingReport = $state<PendingReport|null>(null);


  let popupTargetTopic = $state<TopicItem | null>(null);
  let popupTargetFolderId = $state<string | null>(null);
  let popupFolderMetadataRev = $state<number | undefined>();
  let popupTargetEntityId = $state<string | null>(null);
  let bulkTargetTopicIds = $state<string[]>([]);
  type LessonDraft = { title: string; markdown: string; keywords: string };
  type LessonEditorSession = ReturnType<typeof resolveEditorSlideEntity> & {
    generation: string | null;
    generationSeq: number;
    topicId: string;
    targetId: string;
  };
  let lessonEditorSession = $state.raw<LessonEditorSession | null>(null);
  const lessonEditorWrites = new Map<string, { editor: LessonEditorSession; task: Promise<boolean> }>();
  const dispatchedLessonEditorWrites = new Map<string, Promise<unknown>>();
  let lessonEditorToolbar = $state<HTMLElement>();
  let pendingLessonDraft = $state.raw<{ editor: LessonEditorSession; draft: LessonDraft } | null>(null);
  let lessonEditorDirty = $state(false);
  let pendingTabAfterEditorLeave = $state<'dashboard' | 'library' | 'learning' | null>(null);
  let pendingEditorLeaveAction = $state<(() => void) | null>(null);
  let practiceStartSeq = 0;
  type NavigationIntent = { generation: string | null; sequence: number };
  let navigationIntentSeq = 0;
  function beginNavigationIntent(): NavigationIntent {
    practiceStartSeq++;
    return { generation: getDatabaseGenerationId(), sequence: ++navigationIntentSeq };
  }
  function isCurrentNavigation(intent: NavigationIntent): boolean {
    return intent.sequence === navigationIntentSeq && intent.generation === getDatabaseGenerationId();
  }
  function navigate(action: () => void) { beginNavigationIntent(); action(); }
  let practiceStartTask: Promise<void> | null = null;
  let popupDraftSeq = 0;
  let wasFcWaitingOnly = false;
  let editorDraft = $state.raw<{
    editor: LessonEditorSession;
    payload: Record<string, unknown>;
    sourceRefs: EditorSourceSelection[];
    key: string;
  } | null>(null);
  const editorDraftPayload = $derived(editorDraft?.editor === lessonEditorSession ? editorDraft.payload : null);
  const editorDraftKey = $derived(editorDraft?.editor === lessonEditorSession ? editorDraft.key : '');
  let pendingEditorRefs = $state.raw<{ editor: LessonEditorSession; refs: EditorSourceSelection[] } | null>(null);
  const unsavedEditorRefs = $derived(pendingEditorRefs?.editor === lessonEditorSession ? pendingEditorRefs.refs : []);
  const savedEditorRefs = $derived(editorDraft?.editor === lessonEditorSession ? editorDraft.sourceRefs : []);
  const lessonSourceRefs = $derived([...savedEditorRefs, ...unsavedEditorRefs]);
  let editorSnapshot = $state<{ generation: number; projection: TopicProjection } | null>(null);
  let popupEditorProjection = $state<TopicProjection | null>(null);
  let editorRefreshSeq = $state(0);
  let sourceRefreshSeq = $state(0);
  let sourceFindOpen = $state(false);
  let reviewSourceOrigin = $state<{ topicId: string; sourceId: string } | null>(null);
  $effect(() => {
    if (reviewSourceOrigin && (!appStore.sourceViewerOpen || appStore.selectedTopicId !== reviewSourceOrigin.topicId
      || appStore.activeSourceVersionId !== reviewSourceOrigin.sourceId)) {
      reviewSourceOrigin = null;
    }
  });
  const activeEditorProjection = $derived(
    appStore.libraryAdvancedMode &&
      editorSnapshot?.generation === appStore.generationSeq &&
      editorSnapshot.projection.id === appStore.selectedTopicId
      ? editorSnapshot.projection
      : null,
  );
  const editorTopic = $derived(
    activeEditorProjection ? mapTopicProjectionToTopicItem(activeEditorProjection,settingsStore.values['appearance.locale']) : null,
  );
  $effect(() => {
    const topicId = appStore.selectedTopicId;
    const generation = appStore.generationSeq;
    const refresh = editorRefreshSeq;
    editorSnapshot = null;
    if (!isTauriRuntime() || appStore.activeTab !== 'library' || !appStore.libraryAdvancedMode || !topicId) return;
    let cancelled = false;
    void ipcCommands.getTopicDetail(topicId, { forEditor: true }).then((projection) => {
      if (!cancelled && generation === appStore.generationSeq && topicId === appStore.selectedTopicId &&
          refresh === editorRefreshSeq && appStore.libraryAdvancedMode) {
        editorSnapshot = { generation, projection };
      }
    }).catch((err) => {
      if (!cancelled) notifyError(err, uiText('Không thể tải nội dung biên tập.'));
    });
    return () => { cancelled = true; };
  });
  $effect(() => {
    const target = popupEditorProjection;
    if (target && (appStore.selectedTopicId !== target.id || !appStore.libraryAdvancedMode || appStore.activeTab !== 'library')) {
      libraryPopup = null;
      clearLibraryPopupTargets();
    }
  });
  const popupPracticeRevision = $derived(popupEditorProjection?.entities.find(
    entity => entity.id === popupTargetEntityId,
  )?.current_revision_id ?? undefined);
  let popupDraftValues = $state<Record<string, unknown> | null>(null);
  const editorDraftSlide = $derived(
    editorDraftPayload
      ? mapSlidePayload({
          payload: editorDraftPayload,
          template_id: String(editorDraftPayload.template_id ?? 'S-T03'),
          title: String(editorDraftPayload.title ?? ''),
        } as unknown as EntityNodeProjection)
      : null,
  );
  let wrongPasswordJobId = $state<string | null>(null);
  let dismissedImportPromptIds = $state<Record<string, boolean>>({});

  // Interactive learning session state
  let learningStage = $state<HTMLElement>();
  let slideSession = $state<{ captureVisibleSlide: () => void; goToFirstUnread: () => boolean }>();
  let slideIndex = $state(0);
  let pendingGameScope = $state<string | null>(null);
  let pendingLockedChapter = $state<string | null>(null);
  $effect(() => { if (appStore.activeTab !== 'learning' || appStore.learningMode === 'none') pendingGameScope = null; });
  let fcIndex = $state(0);
  let fcFlipped = $state(false);
  let fcBusy = $state(false);
  let qaIndex = $state(0);
  let qaBusy = $state(false);
  let qaPhase = $state<'before' | 'after-correct' | 'after-wrong' | 'self-compare' | 'skipped' | 'assisted'>('before');
  let qaSelectedOpt = $state<string | null>(null);
  let qaBoolean = $state<boolean | null>(null);
  let qaFreeText = $state('');
  let qaClozeAnswers = $state<Record<string, string>>({});
  let qaSelfRating = $state<'correct' | 'partial' | 'wrong' | null>(null);
  let resultVariant = $state<ResultSessionVariant>('qa');
  let previewPartial = $state(false);
  const resultIsPartial = $derived(isTauriRuntime() ? appStore.activeSession?.status === 'completed_partial' : previewPartial);
  let needsPracticeFilter = $state(false);
  let newQaFromResult = $state(false);
  let activeGameId = $state<GameTemplateId>('G-T01');
  let gameRoundIndex = $state(0);
  let gameBusy = $state(false);
  let lessonEditorRef = $state<{ saveCurrentDraft: () => boolean | void | Promise<boolean | void> } | undefined>(undefined);
  let sessionStartedAt = $state<number>(Date.now());
  let activeForegroundMs = 0;
  let foregroundDurationBaseMs = 0;
  let foregroundSegmentStart = Date.now();
  let isWindowForeground = true;
  let isTimerBlockedByOverlay = false;
  let waitingClockNow = $state(Date.now());
  let lastReportPayload = $state<{ reason: string; note: string; skipCurrent: boolean } | null>(null);

  function flushForegroundSegment() {
    if (isWindowForeground && appStore.inLearningSession && !isTimerBlockedByOverlay && !fcWaitingOnly) {
      activeForegroundMs += Math.max(0, Date.now() - foregroundSegmentStart);
    }
    foregroundSegmentStart = Date.now();
  }

  function resetForegroundSegment(baseDurationMs = appStore.activeSession?.active_duration_ms ?? 0) {
    activeForegroundMs = 0;
    foregroundDurationBaseMs = baseDurationMs;
    foregroundSegmentStart = Date.now();
  }

  function consumeForegroundSegmentMs(): number {
    flushForegroundSegment();
    const ms = Math.min(86_400_000, Math.max(0, activeForegroundMs));
    activeForegroundMs = 0;
    return ms;
  }

  function setPracticeBusy(mode: string, value: boolean) {
    if (mode === 'flashcard') fcBusy = value;
    else if (mode === 'qa') qaBusy = value;
    else if (mode === 'game' || mode.startsWith('game-')) gameBusy = value;
  }
  async function confirmSessionExit(requestedAction: string, navigate = true): Promise<boolean> {
    const action = requestedAction === 'roadmap' ? 'save-resume' : requestedAction;
    if (learningPopupBusy || sourceApprovalBusy) return false;
    const session = appStore.activeSession;
    if (!session) { learningPopup = null; appStore.exitLearningSession(); return false; }
    if (isSessionTerminal(session.status)) {
      pendingFinish = null;
      learningPopup = null;
      if (navigate) {
        if (action === 'finish-now') openSessionResult(session.mode === 'flashcard' ? 'flash' : session.mode === 'game' ? 'game' : 'qa');
        else appStore.exitLearningSession();
      }
      return true;
    }
    const generation = getDatabaseGenerationId();
    if (!generation) return false;
    if (pendingFinish && (pendingFinish.generation !== generation || pendingFinish.sessionId !== session.id)) pendingFinish = null;
    if (pendingFinish && pendingFinish.action !== action) return false;
    if (!pendingFinish) pendingFinish = {
      requestId:generateRequestId(),generation,sessionId:session.id,sessionVersion:session.session_version,
      leaseId:session.lease_id ?? null,action,segmentMs:consumeForegroundSegmentMs(),practiceSeq:practiceStartSeq,
    };
    const context = pendingFinish;
    const operation = ++learningPopupOperation;
    const mode = session.mode;
    const current = () => operation === learningPopupOperation && context.generation === getDatabaseGenerationId()
      && appStore.activeSession?.id === context.sessionId && practiceStartSeq === context.practiceSeq;
    learningPopupBusy = true; setPracticeBusy(mode,true);
    const send = () => ipcCommands.finishOrPauseSession(context.sessionId,context.action === 'finish-now',context.segmentMs,
      context.leaseId,context.sessionVersion,{requestId:context.requestId,generation:context.generation});
    try {
      let snap: SessionSnapshot;
      try { snap = await send(); }
      catch (error) {
        if (!(error instanceof IpcCallError) || error.raw.details?.transport !== true || !current()) throw error;
        snap = await send();
      }
      if (!current()) return false;
      pendingFinish = null; learningPopup = null; appStore.activeSession = snap;
      if (navigate) {
        if (action === 'finish-now') openSessionResult(mode === 'flashcard' ? 'flash' : mode === 'game' ? 'game' : 'qa',true);
        else appStore.exitLearningSession();
      }
      return true;
    } catch (error) {
      if (!current()) return false;
      const transport = error instanceof IpcCallError && error.raw.details?.transport === true;
      if (!transport) {
        // A definitive failed transaction can return its segment to the same local session exactly once.
        if (appStore.activeSession?.session_version === context.sessionVersion && (appStore.activeSession?.lease_id ?? null) === context.leaseId)
          activeForegroundMs += context.segmentMs;
        pendingFinish = null;
      }
      if (transport) learningPopup = 'POP-24';
      notifyError(error,uiText('Không thể lưu phiên học. Vui lòng thử lại.'));
      return false;
    } finally {
      if (operation === learningPopupOperation) {
        learningPopupBusy = false;
        if (practiceStartSeq === context.practiceSeq) setPracticeBusy(mode,false);
      }
    }
  }

  async function sendPendingReport() {
    const context = pendingReport;
    if (!context || learningPopupBusy) return;
    const operation = ++learningPopupOperation;
    const current = () => operation === learningPopupOperation && context.generation === getDatabaseGenerationId()
      && context.practiceSeq === practiceStartSeq && (!context.sessionId || appStore.activeSession?.id === context.sessionId);
    const retireRecovery = () => {
      pendingReport = null;
      learningPopup = null;
      resetForegroundSegment(0);
      appStore.exitLearningSession();
    };
    const usableReportSnapshot = (fresh:SessionSnapshot) => {
      const nonnegative=(value:number)=>Number.isSafeInteger(value) && value>=0;
      const text=(value:unknown)=>typeof value==='string' && value.trim().length>0;
      const resume=context.resume;
      return Boolean(fresh && resume && fresh.id===context.sessionId
        && fresh.scope_kind===resume.scopeKind && fresh.mode===resume.mode && fresh.submode===resume.submode
        && (fresh.topic_id ?? null)===(resume.topicId ?? null) && (fresh.chapter_id ?? null)===(resume.chapterId ?? null)
        && (fresh.game_type ?? null)===(resume.gameType ?? null)
        && ['active','paused','completed_full','completed_partial','invalidated','archived'].includes(fresh.status)
        && Number.isSafeInteger(fresh.session_version) && fresh.session_version>0
        && nonnegative(fresh.active_duration_ms) && nonnegative(fresh.cursor_index) && nonnegative(fresh.planned_count)
        && (fresh.status==='active' ? text(fresh.lease_id) : fresh.lease_id===null || text(fresh.lease_id))
        && Array.isArray(fresh.items) && fresh.items.every(item=>item && text(item.id) && text(item.entity_id)
          && text(item.revision_id) && text(item.phase) && item.public_payload && typeof item.public_payload==='object'
          && !Array.isArray(item.public_payload)));
    };
    const refreshForRetry = async () => {
      if (!context.resume || !context.args.timeContext) { retireRecovery(); return; }
      const refreshRequestId = context.refreshRequestId ?? generateRequestId();
      pendingReport = {...context,needsRefresh:true,refreshRequestId};
      try {
        let fresh:SessionSnapshot;
        let blocked=false;
        try {
          fresh = await ipcCommands.startOrResumeSession({...context.resume,resumeOnly:true},
            {requestId:refreshRequestId,generation:context.generation});
        } catch (error) {
          const snapshot = error instanceof IpcCallError ? error.raw.details?.blocked_session as SessionSnapshot|undefined : undefined;
          if (!snapshot) throw error;
          fresh=snapshot; blocked=true;
        }
        if (!current()) return;
        if (!usableReportSnapshot(fresh))
          throw new IpcCallError({code:'INVALID_STATE',message_key:'INVALID_STATE',retryable:false});
        if (isSessionTerminal(fresh.status)) {
          // A definitive rejected report cannot bill the closed lease.
          pendingReport = null;
          learningPopup = null;
          appStore.activeSession = fresh;
          resetForegroundSegment(fresh.active_duration_ms);
          resultVariant = fresh.mode === 'flashcard' ? 'flash' : fresh.mode === 'game' ? 'game' : 'qa';
          appStore.startLearningMode('result-session');
          return;
        }
        const item=Array.isArray(fresh.items) ? fresh.items.find(item=>item.id===context.args.itemId) : undefined;
        if (blocked || fresh.status!=='active' || !fresh.lease_id || !item
            || item.entity_id!==context.args.entityId || item.revision_id!==context.sourceRevisionId
            || item.phase!==context.sourcePhase || item.phase==='invalidated' || item.public_payload?.unavailable_reason) {
          throw new IpcCallError({code:'INVALID_STATE',message_key:'INVALID_STATE',retryable:false});
        }
        appStore.activeSession = fresh;
        pendingReport = {...context,requestId:generateRequestId(),needsRefresh:false,refreshRequestId:null,args:{...context.args,
          timeContext:{...context.args.timeContext,leaseId:fresh.lease_id,expectedSessionVersion:fresh.session_version}}};
      } catch (error) {
        if (!current()) return;
        if (error instanceof IpcCallError && ['STALE_GENERATION','DATABASE_GENERATION_CHANGED'].includes(error.code)) {
          retireRecovery();
        } else {
          const temporary=error instanceof IpcCallError && (error.raw.details?.transport===true || (error.retryable &&
            ['READ_FAILED','COMMIT_FAILED','INTERNAL_LOCK_ERROR','ACTIVE_JOB_CONFLICT','READ_ONLY_MODE','STORAGE_UNAVAILABLE','INTERNAL_ERROR'].includes(error.code)));
          if (!temporary) retireRecovery();
        }
        notifyError(error,uiText('Không thể tải lại phiên học.'));
      }
    };
    learningPopupBusy = true;
    if (context.sessionId) setPracticeBusy(context.mode,true);
    let committed = false;
    try {
      if (context.needsRefresh) { await refreshForRetry(); return; }
      const send = () => ipcCommands.reportContentIssue(context.args,{requestId:context.requestId,generation:context.generation});
      try { await send(); }
      catch (error) {
        if (!(error instanceof IpcCallError) || error.raw.details?.transport !== true || !current()) throw error;
        await send();
      }
      committed = true;
      if (!current()) return;
      pendingReport = null;
      toastStore.push({title:uiText('Đã ghi nhận báo lỗi vào mục Rà soát'),variant:'info'});
      if (context.resume) {
        const fresh = await ipcCommands.startOrResumeSession({...context.resume,resumeOnly:true});
        if (!current()) return;
        if (!usableReportSnapshot(fresh) || (fresh.status!=='active' && !isSessionTerminal(fresh.status))) throw new IpcCallError({code:'INVALID_STATE',message_key:'INVALID_STATE',retryable:false});
        const previousItem = appStore.activeSession?.items.find(item => item.id === context.args.itemId);
        const nextIndex = Math.min(Math.max(0,fresh.cursor_index),Math.max(0,fresh.items.length-1));
        const nextItem = fresh.items[nextIndex];
        const unchangedItem = nextItem?.id === previousItem?.id && nextItem?.phase === previousItem?.phase;
        appStore.activeSession = fresh;
        resetForegroundSegment(fresh.active_duration_ms);
        if (isSessionTerminal(fresh.status)) {
          resultVariant = fresh.mode === 'flashcard' ? 'flash' : fresh.mode === 'game' ? 'game' : 'qa';
          appStore.startLearningMode('result-session');
        } else if (fresh.mode === 'flashcard') {
          if (!unchangedItem) fcFlipped = nextItem?.phase === 'back';
          fcIndex = nextIndex;
        } else if (fresh.mode === 'qa') {
          if (unchangedItem) qaIndex = nextIndex;
          else syncQaItemState(nextIndex);
        }
        else if (fresh.mode === 'game') gameRoundIndex = Math.min(Math.max(0,fresh.cursor_index),Math.max(0,fresh.items.length-1));
      }
      if (current()) learningPopup = null;
    } catch (error) {
      if (!current()) return;
      if (committed) {
        // Issue and foreground segment are durable even if the refresh response is unavailable.
        learningPopup = null;
        appStore.exitLearningSession();
      } else if (error instanceof IpcCallError && error.code==='REVISION_CONFLICT' && context.args.timeContext) {
        // The occurrence shown to the user is no longer the published report target.
        retireRecovery();
      } else if (error instanceof IpcCallError && ['SESSION_LEASE_CONFLICT','SESSION_VERSION_CONFLICT'].includes(error.code)) {
        await refreshForRetry();
      } else if (!(error instanceof IpcCallError) || error.raw.details?.transport !== true) {
        if (context.sessionId && appStore.activeSession?.id === context.sessionId) {
          activeForegroundMs += context.segmentMs;
          foregroundDurationBaseMs = context.durationBaseMs;
        }
        pendingReport = null;
      }
      notifyError(error,uiText('Không thể gửi báo lỗi nội dung.'));
    } finally {
      if (operation === learningPopupOperation) {
        learningPopupBusy = false;
        if (context.practiceSeq === practiceStartSeq && !pendingReport && context.sessionId) setPracticeBusy(context.mode,false);
      }
    }
  }

  function releaseAndClearStagedImports() {
    if (importSubmitting) return;
    const toRelease = (stagedImportFiles ?? []).map((f) => f.id);
    stagedImportFiles = undefined;
    if (isTauriRuntime() && toRelease.length > 0) {
      void ipcCommands.releaseImportHandles(toRelease).catch(() => {});
    }
  }

  function clearLibraryPopupTargets() {
    deleteImpactEpoch += 1;
    deleteImpact = null; deleteImpactLoading = false; deleteImpactError = false;
    popupEditorProjection = null;
    popupTargetEntityId = null;
    popupTargetFolderId = null;
    popupFolderMetadataRev = undefined;
    popupTargetTopic = null;
    bulkTargetTopicIds = [];
    pendingLessonDraft = null;
  }

  function openDeleteTopicsPopup(topicIds: string[], topic: TopicItem | null) {
    const ids = [...new Set(topicIds)];
    if (ids.length === 0) return;
    deleteImpactEpoch += 1;
    bulkTargetTopicIds = ids;
    popupTargetTopic = topic;
    libraryPopup = 'POP-11';
    deleteImpact = null;
    deleteImpactError = false;
    deleteImpactLoading = false;
    if (isTauriRuntime()) void loadDeleteImpact(ids, deleteImpactEpoch);
  }

  async function loadDeleteImpact(topicIds: string[], epoch: number) {
    deleteImpactLoading = true;
    deleteImpactError = false;
    try {
      const impact = await ipcCommands.getDeleteTopicsImpact(topicIds);
      if (epoch !== deleteImpactEpoch || libraryPopup !== 'POP-11') return;
      deleteImpact = impact;
    } catch (error) {
      if (epoch !== deleteImpactEpoch || libraryPopup !== 'POP-11') return;
      deleteImpactError = true;
      notifyError(error, uiText('Không thể kiểm tra dữ liệu sẽ xóa.'));
    } finally {
      if (epoch === deleteImpactEpoch) deleteImpactLoading = false;
    }
  }

  function openSessionResult(variant: 'flash' | 'qa' | 'game', partial = false) {
    previewPartial = partial;
    needsPracticeFilter = false;
    resultVariant = variant;
    appStore.startLearningMode('result-session');
  }

  type PauseOutcome = 'settled' | 'deferred' | 'retry' | 'cancelled';
  type PendingPause = PendingFinish & {
    session: SessionSnapshot; durationBaseMs: number; needsRefresh: boolean;
    refreshRequestId: string; failed: boolean; durationUncertain: boolean; cleanup?: PendingPause;
  };
  let pendingPause: PendingPause | null = null;
  let pendingPausePromise: Promise<PauseOutcome> | null = null;
  const deferredPauses = new DeferredPauses<PendingPause>(getDatabaseGenerationId);
  const pauseTasks = new Map<PendingPause, Promise<PauseOutcome>>();
  const pauseMayContinue = (outcome: PauseOutcome) => outcome === 'settled' || outcome === 'deferred';
  function makePause(session: SessionSnapshot, segmentMs: number, durationBaseMs: number): PendingPause | null {
    const generation = getDatabaseGenerationId();
    if (!generation) return null;
    return { requestId: generateRequestId(), generation, sessionId: session.id,
      sessionVersion: session.session_version, leaseId: session.lease_id ?? null, action: 'pause',
      durationBaseMs, session, needsRefresh: false, refreshRequestId: generateRequestId(),
      segmentMs, practiceSeq: practiceStartSeq, failed: false, durationUncertain: false };
  }
  function deferPause(context: PendingPause): PauseOutcome {
    if (!deferredPauses.add(context)) return 'cancelled';
    if (pendingPause === context) pendingPause = null;
    return 'deferred';
  }
  function matchesPauseSession(context: PendingPause, fresh: SessionSnapshot): boolean {
    const old = context.session;
    return fresh && fresh.id === context.sessionId && fresh.mode === old.mode && fresh.scope_kind === old.scope_kind
      && fresh.submode === old.submode && (fresh.topic_id ?? null) === (old.topic_id ?? null)
      && (fresh.chapter_id ?? null) === (old.chapter_id ?? null) && (fresh.game_type ?? null) === (old.game_type ?? null)
      && Number.isSafeInteger(fresh.session_version) && fresh.session_version > 0
      && Number.isSafeInteger(fresh.active_duration_ms) && fresh.active_duration_ms >= 0;
  }
  function prepareRecoveredPause(context: PendingPause, fresh: SessionSnapshot): boolean {
    // A changed total duration is not proof that this context's segment was billed.
    if (!matchesPauseSession(context, fresh)) return false;
    if (context.segmentMs > 0 && fresh.active_duration_ms !== context.durationBaseMs) context.durationUncertain = true;
    if (fresh.status !== 'active' || !fresh.lease_id?.trim() || context.durationUncertain) return false;
    context.session = fresh; context.leaseId = fresh.lease_id; context.sessionVersion = fresh.session_version;
    context.requestId = generateRequestId(); context.refreshRequestId = generateRequestId();
    context.needsRefresh = false; context.failed = false;
    return true;
  }
  function settlePause(context: PendingPause, recover = true): Promise<PauseOutcome> {
    const existing = pauseTasks.get(context);
    if (existing) return existing;
    let task!: Promise<PauseOutcome>;
    task = (async (): Promise<PauseOutcome> => {
      const current = () => context.generation === getDatabaseGenerationId();
      try {
        if (!current()) return 'cancelled';
        if (context.cleanup) {
          const cleanup = await settlePause(context.cleanup, false);
          if (!current()) return 'cancelled';
          if (!pauseMayContinue(cleanup)) return cleanup;
          context.cleanup = undefined;
          return deferPause(context);
        }
        if (context.needsRefresh && context.failed) {
          if (!recover) return deferPause(context);
          const old = context.session;
          const fresh = await ipcCommands.startOrResumeSession({ scopeKind: old.scope_kind, topicId: old.topic_id,
            chapterId: old.chapter_id, mode: old.mode, submode: old.submode, gameType: old.game_type,
            resumeSessionId: old.id, resumeOnly: true }, { requestId: context.refreshRequestId, generation: context.generation });
          if (!current()) return 'cancelled';
          if (!prepareRecoveredPause(context, fresh)) {
            if (matchesPauseSession(context, fresh) && fresh.status === 'active' && fresh.lease_id?.trim()) {
              const cleanup = makePause(fresh, 0, fresh.active_duration_ms);
              if (!cleanup) return 'cancelled';
              context.cleanup = cleanup;
              const result = await settlePause(cleanup, false);
              if (!current()) return 'cancelled';
              if (!pauseMayContinue(result)) return result;
              context.cleanup = undefined;
            }
            return deferPause(context);
          }
        }
        const send = () => ipcCommands.finishOrPauseSession(context.sessionId, false, context.segmentMs,
          context.leaseId, context.sessionVersion, { requestId: context.requestId, generation: context.generation });
        let receipt: SessionSnapshot;
        try { receipt = await send(); }
        catch (error) {
          if (!(error instanceof IpcCallError) || error.raw.details?.transport !== true || !current()) throw error;
          // Replay unchanged arguments: operation_log is consulted before lease/version checks.
          receipt = await send();
        }
        if (!current()) return 'cancelled';
        if (!receipt || receipt.id !== context.sessionId || !['paused','completed_full','completed_partial'].includes(receipt.status))
          throw new IpcCallError({ code: 'INVALID_STATE', message_key: 'INVALID_STATE', retryable: false });
        if (pendingPause === context) pendingPause = null;
        deferredPauses.remove(context);
        return 'settled';
      } catch (error) {
        if (!current()) return 'cancelled';
        const transport = error instanceof IpcCallError && error.raw.details?.transport === true;
        context.failed = !transport;
        if (error instanceof IpcCallError && ['SESSION_LEASE_CONFLICT','SESSION_VERSION_CONFLICT'].includes(error.code))
          context.needsRefresh = true;
        const blocked = error instanceof IpcCallError && (['NO_ELIGIBLE_CONTENT','LEARNING_GATE_LOCKED','GATE_LOCKED','SESSION_NOT_FOUND'].includes(error.code)
          || (error.code === 'SESSION_LEASE_CONFLICT' && error.raw.retryable === false && error.raw.details?.blocked_session));
        notifyError(error, uiText('Không thể lưu phiên học. Hãy thử học tiếp để lưu lại trước khi mở phiên mới.'));
        // A rejected zero-time cleanup has no unknown write to await. Keep its receipt
        // separately; never let it hold another session's navigation behind this lease.
        const rejectedCleanup = !recover && context.segmentMs === 0 && !transport && error instanceof IpcCallError
          && ['SESSION_LEASE_CONFLICT','SESSION_VERSION_CONFLICT'].includes(error.code);
        if (blocked || rejectedCleanup) return deferPause(context);
        return 'retry';
      }
    })();
    pauseTasks.set(context, task);
    // Register cleanup after insertion, including branches that settle without an await.
    const release = () => { if (pauseTasks.get(context) === task) pauseTasks.delete(context); };
    void task.then(release, release);
    return task;
  }
  function pauseActiveSessionIfOpen(): Promise<PauseOutcome> {
    if (pendingPausePromise) return pendingPausePromise;
    const session = appStore.activeSession;
    if (!pendingPause && isTauriRuntime() && session && !isSessionTerminal(session.status)) {
      pendingPause = makePause(session, consumeForegroundSegmentMs(), foregroundDurationBaseMs);
    }
    sourceAssistance = null; appStore.activeSession = null;
    if (!pendingPause) return Promise.resolve('settled');
    let task!: Promise<PauseOutcome>;
    task = settlePause(pendingPause).finally(() => { if (pendingPausePromise === task) pendingPausePromise = null; });
    pendingPausePromise = task;
    return task;
  }
  async function parkRetiredSnapshot(snapshot: SessionSnapshot, generation: string | null): Promise<void> {
    if (generation !== getDatabaseGenerationId() || isSessionTerminal(snapshot.status)) return;
    const cleanup = makePause(snapshot, 0, snapshot.active_duration_ms);
    if (!cleanup) return;
    const outcome = await settlePause(cleanup, false);
    if (outcome !== 'settled' && outcome !== 'cancelled') {
      deferPause(cleanup);
      if (generation === getDatabaseGenerationId() && !pendingPause) pendingPause = cleanup;
    }
  }
  async function reconcileDeferredPause(snapshot: SessionSnapshot, intent: NavigationIntent): Promise<SessionSnapshot | null> {
    for (const context of deferredPauses.list(snapshot.id)) {
      // Resolve an uncertain receipt with its original immutable arguments before any new billing.
      if (!context.failed) {
        const result = await settlePause(context, false);
        if (!isCurrentNavigation(intent)) { await parkRetiredSnapshot(snapshot, intent.generation); return null; }
        if (result === 'settled') continue;
        if (!context.failed) { await parkRetiredSnapshot(snapshot, intent.generation); return null; }
      }
      if (!prepareRecoveredPause(context, snapshot)) continue;
      const result = await settlePause(context, false);
      if (!isCurrentNavigation(intent) || result !== 'settled') {
        if (result !== 'settled') { deferPause(context); await parkRetiredSnapshot(snapshot, intent.generation); }
        return null;
      }
      const old = context.session;
      // This segment is committed. Only resume can be retried from here, never bill it again.
      snapshot = await ipcCommands.startOrResumeSession({ scopeKind: old.scope_kind, topicId: old.topic_id,
        chapterId: old.chapter_id, mode: old.mode, submode: old.submode, gameType: old.game_type,
        resumeSessionId: old.id, resumeOnly: true }, { requestId: generateRequestId(), generation: context.generation });
      if (!isCurrentNavigation(intent)) { await parkRetiredSnapshot(snapshot, intent.generation); return null; }
    }
    return snapshot;
  }
  async function leaveActivePracticeSession(resetMode = false, intent = beginNavigationIntent()) {
    if (sourceApprovalBusy) return;
    const pause = pauseActiveSessionIfOpen();
    if (resetMode && isCurrentNavigation(intent)) appStore.exitLearningSession();
    await pause;
  }
  async function pauseActiveSessionAndExit() { await leaveActivePracticeSession(true); }

  function guardEditorLeave(action: () => void) {
    beginNavigationIntent();
    if (appStore.activeTab === 'library' && appStore.libraryEditorLessonId && lessonEditorDirty) {
      popupTargetTopic = appStore.selectedTopic;
      pendingEditorLeaveAction = action;
      libraryPopup = 'POP-20';
      return;
    }
    action();
  }

  function requestTabSwitch(tab: 'dashboard' | 'library' | 'learning') {
    if (sourceApprovalBusy) return;
    const intent = beginNavigationIntent();
    if (
      appStore.activeTab === 'library' &&
      appStore.libraryEditorLessonId &&
      lessonEditorDirty &&
      tab !== 'library'
    ) {
      popupTargetTopic = appStore.selectedTopic;
      pendingTabAfterEditorLeave = tab;
      libraryPopup = 'POP-20';
      return;
    }
    if (appStore.inLearningSession && tab !== 'learning') {
      void leaveActivePracticeSession(true, intent);
    }
    appStore.setTab(tab);
  }

  async function retryBootstrap() {
    if (!isTauriRuntime()) return;
    appStore.hydrateError = null;
    try {
      await bootstrapApp();
      await Promise.all([settingsStore.hydrateFromBackend(), appStore.hydrateAll()]);
    } catch (err) {
      appStore.hydrateError = err instanceof Error ? err.message : 'Không thể khởi tạo dữ liệu ứng dụng.';
      notifyError(err, uiText('Không thể khởi tạo dữ liệu ứng dụng.'));
    }
  }

  function isSessionTerminal(status: string | null | undefined): boolean {
    return (
      status === 'completed_full' ||
      status === 'completed_partial' ||
      status === 'completed' ||
      status === 'finished'
    );
  }

  const msg = $derived(getMessages(settingsStore.values['appearance.locale']));
  let mappedLocale = settingsStore.values['appearance.locale'];
  let mappedPreferResume = settingsStore.values['advanced.prefer_resume'];
  $effect(() => {
    const locale = settingsStore.values['appearance.locale'];
    // The saved `advanced.prefer_resume` value decides the dashboard resume card.
    const preferResume = settingsStore.values['advanced.prefer_resume'];
    const localeChanged = locale !== mappedLocale;
    const preferResumeChanged = preferResume !== mappedPreferResume;
    if (!localeChanged && !preferResumeChanged) return;
    mappedLocale = locale;
    mappedPreferResume = preferResume;
    if (isTauriRuntime() && appStore.hydrated) void appStore.hydrateAll();
  });

  const headerTitle = $derived.by(() => {
    if (appStore.activeTab === 'library') return msg.nav.library;
    if (appStore.activeTab === 'learning') return msg.nav.learning;
    return msg.nav.dashboard;
  });

  const activeTopic = $derived(appStore.learningTopic);
  type SourceAssistance = {
    sourceId: string; generation: string | null; practiceSeq: number; sessionId: string; itemId: string;
    mode: 'flashcard' | 'qa' | 'game'; approval?: Promise<boolean>;
  };
  let sourceAssistance = $state.raw<SourceAssistance | null>(null);
  let sourceApprovalBusy = $state(false);

  const practiceItemIndex = (mode: SourceAssistance['mode']) => mode === 'flashcard' ? fcIndex : mode === 'qa' ? qaIndex : gameRoundIndex;

  function resolvePracticeSource(mode: SourceAssistance['mode']) {
    const session = appStore.activeSession;
    const item = session?.items[practiceItemIndex(mode)];
    const topicForItem = item && appStore.topics.find((topic) =>
      mode === 'flashcard'
        ? topic.flashcards.some((card) => card.id === item.entity_id)
        : mode === 'qa'
          ? topic.questions.some((question) => question.id === item.entity_id)
          : (topic.games ?? []).some((game) => game.entityId === item.entity_id),
    );
    const topic = topicForItem ?? (session?.scope_kind === 'global' ? undefined : activeTopic);
    const sourceRef = mode === 'flashcard' ? topic?.flashcards.find(card => card.id === item?.entity_id)?.source
      : mode === 'qa' ? topic?.questions.find(question => question.id === item?.entity_id)?.source : undefined;
    return { session, item, source: sourceRef
      ? topic?.sources.find(source => source.id === sourceRef.sourceId)
      : topic?.sources[0] };

  }

  function openPracticeSource(mode: SourceAssistance['mode']) {
    if (sourceApprovalBusy || (mode === 'flashcard' ? fcBusy : mode === 'qa' ? qaBusy : gameBusy)) return;
    const { session, item, source } = resolvePracticeSource(mode);
    const beforeAnswer = item && !item.first_revealed && !item.assisted &&
      (['front', 'ready', 'skipped'].includes(item.phase) ||
        (mode === 'flashcard' && item.phase === 'waiting' && !fcWaitingOnly));
    sourceAssistance = isTauriRuntime() && source && session && item && beforeAnswer
      ? { sourceId: source.id, generation: getDatabaseGenerationId(), practiceSeq: practiceStartSeq,
          sessionId: session.id, itemId: item.id, mode }
      : null;
    appStore.openSourceDocument(source?.id ?? null, source?.filename ?? '', 1);
  }

  async function approveDisplayedSource(sourceId: string): Promise<boolean> {
    const pending = sourceAssistance;
    if (!pending) return true;
    const current = () => sourceAssistance === pending && appStore.sourceViewerOpen &&
      appStore.activeSourceVersionId === sourceId && pending.sourceId === sourceId &&
      pending.generation === getDatabaseGenerationId() && pending.practiceSeq === practiceStartSeq;
    if (!current()) return false;
    if (pending.approval) return pending.approval;
    const session = appStore.activeSession;
    const item = session?.items[practiceItemIndex(pending.mode)];
    if (session?.id !== pending.sessionId || item?.id !== pending.itemId) return false;
    sourceApprovalBusy = true;
    setPracticeBusy(pending.mode, true);
    pending.approval = (async () => {
      try {
        const marked = await ipcCommands.markItemAssisted(session.id, item.id, session.lease_id, session.session_version);
        if (!current()) return false;
        const active = appStore.activeSession?.items[practiceItemIndex(pending.mode)];
        if (!marked || active?.id !== pending.itemId || appStore.activeSession?.id !== pending.sessionId) return false;
        active.assisted = true;
        if (pending.mode === 'qa') qaPhase = 'assisted';
        return true;
      } catch (error) {
        if (current()) notifyError(error, uiText('Không thể cập nhật lượt xem nguồn.'));
        return false;
      } finally {
        if (sourceAssistance === pending) pending.approval = undefined;
        if (sourceAssistance === pending) {
          sourceApprovalBusy = false;
          setPracticeBusy(pending.mode, false);
        }
      }
    })();
    return pending.approval;
  }

  const activeChapter = $derived(activeTopic?.chapters[appStore.learningChapterIndex]);
  const popupChapter = $derived(
    learningPopup === 'POP-23'
      ? (pendingLockedChapter ? activeTopic?.chapters.find(ch => ch.id === pendingLockedChapter) ?? null : null)
      : activeChapter,
  );
  const popupPracticeMode = $derived(newQaFromResult ? 'qa'
    : appStore.activeSession?.mode === 'flashcard' || appStore.learningMode === 'flashcard'
      || (appStore.learningMode === 'result-session' && resultVariant === 'flash') ? 'flashcard'
    : appStore.activeSession?.mode === 'game' || appStore.learningMode.startsWith('game-')
      || (appStore.learningMode === 'result-session' && resultVariant === 'game') ? 'game' : 'qa');
  const practiceCaption = $derived(learningPopup === 'POP-26' && appStore.learningMode === 'slide'
    ? msg.library.tabs.slides : learningPopup === 'POP-26' && appStore.learningMode === 'summary'
      ? uiText('Tổng kết chương') : popupPracticeMode === 'flashcard' ? msg.library.tabs.flashcards
      : popupPracticeMode === 'game' ? msg.library.tabs.games : msg.library.tabs.qa);
  const startScopeOptions = $derived.by(() => {
    if (!isTauriRuntime()) return undefined;
    const session = appStore.activeSession;
    const chapter = activeChapter;
    const topic = activeTopic;
    if (!topic) return [];
    if (newQaFromResult && session) {
      return session.chapter_id
        ? (chapter?.id === session.chapter_id ? [{ value: 'chapter', label: chapter.title }] : [])
        : [{ value: session.scope_kind === 'retry' ? 'topic' : session.scope_kind, label: topic.title }];
    }
    if (session?.scope_kind === 'global') return [{ value: 'global', label: uiText('Ôn tập hằng ngày') }];
    const chapterOption = chapter ? [{ value: 'chapter', label: uiText(`Chỉ ${chapter.title}`) }] : [];
    const retryOption = session && ['qa', 'game'].includes(session.mode) && (session.result_summary?.independent_wrong ?? 0) > 0
      ? [{ value: 'retry', label: uiText('Chỉ các câu đã làm sai') }] : [];
    return [{ value: 'topic', label: topic.chapters.length ? uiText('Các chương đã học') : topic.title }, ...chapterOption, ...retryOption];
  });
  const activeLesson = $derived(
    activeChapter?.lessons[appStore.learningLessonIndex],
  );
  const activeSlides = $derived(activeLesson?.slides ?? []);
  const fcWaitingOnly = $derived(
    isTauriRuntime() &&
      appStore.activeSession?.mode === 'flashcard' &&
      appStore.activeSession.items.length > 0 &&
      appStore.activeSession.items.every(
        (i) =>
          !['front', 'back', 'ready'].includes(i.phase) &&
          !(i.phase === 'waiting' && (i.waiting_until ?? 0) <= waitingClockNow),
      ) &&
      appStore.activeSession.items.some(
        (i) => i.phase === 'waiting' && (i.waiting_until ?? 0) > waitingClockNow,
      ),
  );
  const fcWaitingUntilLabel = $derived.by(() => {
    if (!fcWaitingOnly || !appStore.activeSession) return '';
    const times = appStore.activeSession.items
      .filter((i) => i.phase === 'waiting' && typeof i.waiting_until === 'number' && i.waiting_until > waitingClockNow)
      .map((i) => i.waiting_until as number);
    if (times.length === 0) return '';
    const earliest = Math.min(...times);
    return new Date(earliest).toLocaleTimeString(settingsStore.values['appearance.locale'] === 'en' ? 'en-US' : 'vi-VN', { hour: '2-digit', minute: '2-digit' });
  });
  const activeFlashcards = $derived.by(() => {
    if (isTauriRuntime() && appStore.activeSession?.mode === 'flashcard') {
      return appStore.activeSession.items.map((it) =>
        mapSessionFlashcardItem(it, sessionChapterLabel),
      );
    }
    if (activeTopic?.flashcards.length) return activeTopic.flashcards;
    return isTauriRuntime() ? [] : FIXTURE_FLASHCARDS;
  });
  const activeQuestions = $derived.by(() => {
    if (isTauriRuntime() && appStore.activeSession?.mode === 'qa') {
      return appStore.activeSession.items.map((it) =>
        mapSessionQaItem(it, sessionChapterLabel),
      );
    }
    if (activeTopic?.questions.length) return activeTopic.questions;
    return isTauriRuntime() ? [] : FIXTURE_QA_ITEMS;
  });
  const activeGameRound = $derived.by(() => {
    if (isTauriRuntime()) {
      if (appStore.activeSession?.mode !== 'game' || appStore.activeSession.items.length === 0) {
        return null;
      }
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
      if (it.latest_outcome === 'self_partial') return 'partial' as const;
      if (it.assisted) return 'assisted' as const;
      if (it.latest_outcome === 'wrong' || it.latest_outcome === 'self_wrong') return 'wrong' as const;
      return 'todo' as const;
    });
  });
  const sessionChapterLabel = $derived(appStore.activeSession?.scope_kind === 'global'
    ? uiText('Ôn tập hằng ngày') : activeChapter?.title ?? activeTopic?.title ?? uiText('Chương 1'));

  const realSessionSummary = $derived.by(() => {
    if (!isTauriRuntime() || !appStore.activeSession) return null;
    const s = appStore.activeSession;
    const rs = s.result_summary;
    const total = rs?.planned_count ?? s.planned_count;
    const ratings = ['again', 'hard', 'good', 'easy'];
    const distinct = new Map<string, typeof s.items[number]>();
    for (const item of s.items) {
      const previous = distinct.get(item.entity_id);
      if (!previous || (s.mode === 'flashcard' && ratings.includes(item.latest_outcome ?? '')) ||
          (s.mode === 'game' && !previous.first_outcome && item.first_outcome)) {
        distinct.set(item.entity_id, item);
      }
    }
    const fallbackGoodEasy = [...distinct.values()].filter(item => ['good', 'easy'].includes(item.latest_outcome ?? '')).length;
    const fallbackAgainHard = [...distinct.values()].filter(item => ['again', 'hard'].includes(item.latest_outcome ?? '')).length;
    const flashCounts = rs?.flashcard_counts;
    const correct = s.mode === 'flashcard' ? (flashCounts?.good_easy ?? fallbackGoodEasy) : (rs?.independent_correct ?? 0);
    const wrong = s.mode === 'flashcard' ? (flashCounts?.again_hard ?? fallbackAgainHard) : (rs?.independent_wrong ?? 0);
    const detailItems = [...distinct.values()].map((item, index) => {
      const outcome = s.mode === 'game' ? item.first_outcome : item.latest_outcome;
      const templateLabel = item.item_kind === 'G-T01' ? uiText('Ghép cặp')
        : item.item_kind === 'G-T02' ? uiText('Sắp xếp quy trình') : null;
      const label = item.public_payload.question ?? item.public_payload.statement ?? item.public_payload.term ??
        item.public_payload.sentence ?? item.public_payload.text ?? item.public_payload.instruction;
      const fallback = templateLabel ? `${templateLabel} · ${uiText(`Vòng ${item.ordinal + 1}`)}` : uiText(`Mục ${index + 1}`);
      return {
        id: item.entity_id,
        text: typeof label === 'string' && label.trim() ? label : fallback,
        correct: ['correct', 'self_correct', 'good', 'easy'].includes(outcome ?? '') ? true
          : ['wrong', 'self_wrong', 'again', 'hard'].includes(outcome ?? '') ? false : null,
        status: outcome === 'assisted' || item.assisted ? uiText('Có trợ giúp')
          : outcome === 'self_partial' ? uiText('Đúng một phần')
          : item.phase === 'skipped' ? uiText('Đã bỏ qua') : undefined,
      };
    });
    return {
      total,
      processedCount: rs?.processed_count ?? (correct + wrong),
      gradedCount: s.mode === 'flashcard' ? (flashCounts?.graded_unique ?? correct + wrong) : undefined,
      practicedCount: flashCounts?.practiced_unique,
      correct,
      wrong,
      skipped: rs?.skipped_count ?? 0,
      assisted: rs?.assisted_count ?? 0,
      accuracyPercent: rs?.accuracy_percent ?? null,
      canUndoLast: rs?.can_undo_last ?? false,
      durationMinutes: Math.max(1, Math.round((s.active_duration_ms || Date.now() - sessionStartedAt) / 60000)),
      detailItems,
    };
  });

  function notifyError(err: unknown, fallback: string) {
    const msg = err instanceof IpcCallError ? err.message : err instanceof ContentValidationError ? translateUi(err.message, settingsStore.values['appearance.locale']) : fallback;
    toastStore.push({ title: msg, variant: 'error' });
  }

  let reprocessContext = 0;
  let reprocessPassword = $state<{ filename: string; wrong: boolean; answer: (password: string | null) => void } | null>(null);
  function cancelReprocess() {
    reprocessContext += 1;
    reprocessPassword?.answer(null);
    reprocessPassword = null;
  }
  async function reprocessWithPassword(
    topicId: string,
    sourceId: string | null,
    filename: string,
    includeSlides = true,
    includePractice = true,
  ) {
    const context = ++reprocessContext;
    let password: string | null = null;
    for (;;) {
      if (context !== reprocessContext) return null;
      try {
        const result = await ipcCommands.reprocessDocument(topicId, sourceId, password, includeSlides, includePractice);
        password = null;
        return context === reprocessContext ? result : null;
      } catch (error) {
        password = null;
        if (context !== reprocessContext) return null;
        if (!(error instanceof IpcCallError) || !['PDF_PASSWORD_REQUIRED', 'PDF_PASSWORD_INVALID'].includes(error.code)) throw error;
        const wrong = error.code === 'PDF_PASSWORD_INVALID';
        password = await new Promise<string | null>(answer => { reprocessPassword = { filename, wrong, answer }; });
        if (context !== reprocessContext) return null;
        reprocessPassword = null;
        if (password === null) return null;
      }
    }
  }

  async function openSettings(deepLink?: string) {
    const openedNative = await openSettingsNativeWindow(deepLink);
    if (!openedNative) {
      if (isTauriRuntime()) {
        toastStore.push({ title: translateUi('Không thể mở cửa sổ Cài đặt.', settingsStore.values['appearance.locale']), variant: 'error' });
        return;
      }
      if (deepLink === 'ai') appStore.fallbackSettingsGroup = 'ai';
      else if (deepLink === 'data') appStore.fallbackSettingsGroup = 'data';
      else appStore.fallbackSettingsGroup = 'general';
      appStore.fallbackSettingsOpen = true;
    }
  }

  let searchNavigationSequence = 0;
  let searchSelection = $state<{ topicId:string; entityId:string; label:string } | null>(null);
  async function openSearchResult(row: SearchResultRow) {
    const intent = beginNavigationIntent();
    const sequence=++searchNavigationSequence;
    const current = () => isCurrentNavigation(intent) && sequence === searchNavigationSequence;
    searchSelection=null;
    try {
      if ((appStore.inLearningSession || pendingPause || pendingPausePromise) && !pauseMayContinue(await pauseActiveSessionIfOpen())) return;
      if(!current())return;
      appStore.exitLearningSession();
      appStore.openTopicDetail(row.topicId,false);
      const topic=await appStore.refreshTopicDetailForNavigation(row.topicId,current);
      if(!topic || !current() || appStore.selectedTopicId!==row.topicId || appStore.activeTab!=='library')return;
      if(row.kind==='topic')return;
      const id=row.entityId;
      if(!id)throw new IpcCallError({code:'CONTENT_NOT_FOUND',message_key:'Nội dung không còn tồn tại.',retryable:false});
      if(row.kind==='source') {
        const source=topic.sources.find(source=>source.id===id);
        if(!source)throw new IpcCallError({code:'CONTENT_NOT_FOUND',message_key:'Tài liệu nguồn không còn tồn tại.',retryable:false});
        appStore.librarySubTab='content';appStore.openSourceDocument(id,source.filename,1);
      } else if(row.kind==='lesson') {
        if(!topic.chapters.some(chapter=>chapter.lessons.some(lesson=>lesson.id===id || lesson.slides.some(slide=>slide.id===id))))throw new IpcCallError({code:'CONTENT_NOT_FOUND',message_key:'Bài học không còn tồn tại.',retryable:false});
        appStore.librarySubTab='content';appStore.libraryEditorLessonId=id;
      } else {
        const tab=topic.flashcards.some(item=>item.id===id) ? 'flashcards' : topic.questions.some(item=>item.id===id) ? 'qa' : topic.games?.some(item=>item.entityId===id) ? 'games' : null;
        if(!tab)throw new IpcCallError({code:'CONTENT_NOT_FOUND',message_key:'Nội dung ôn luyện không còn tồn tại.',retryable:false});
        appStore.libraryAdvancedMode=false;appStore.librarySubTab=tab;
        searchSelection={topicId:row.topicId,entityId:id,label:row.title};
      }
    } catch(error) {
      if(current())notifyError(error,uiText('Không thể mở kết quả tìm kiếm. Vui lòng thử lại.'));
    }
  }

  async function pickAndStageImportPaths(paths?: string[]) {
    if (importSubmitting || hasBlockingModalOpen(true)) return;
    const epoch = importEpoch;
    const generation = getDatabaseGenerationId();
    if (!importOpen) importDefaultTarget = 'auto';
    if (!isTauriRuntime()) {
      importOpen = true;
      return;
    }
    const chosen = paths ?? (await openNativeImportPicker());
    if (epoch !== importEpoch || generation !== getDatabaseGenerationId() || importSubmitting || hasBlockingModalOpen(true)) return;
    if (!chosen || chosen.length === 0) {
      importOpen = true;
      return;
    }
    try {
      const handles = await ipcCommands.registerImportPaths(chosen);
      if (epoch !== importEpoch || generation !== getDatabaseGenerationId() || importSubmitting || hasBlockingModalOpen(true)) {
        void ipcCommands.releaseImportHandles(handles.map((handle) => handle.handle_id)).catch(() => {});
        return;
      }
      const mapped: PendingImportFile[] = handles.map((h) => ({
        id: h.handle_id,
        name: h.display_name,
        sizeLabel: formatBytesLabel(h.byte_length, settingsStore.values['appearance.locale']),
        error: h.error === 'IMPORT_PATH_FORBIDDEN' ? uiText('Không thể nhập tệp nội bộ nằm trong thư mục dữ liệu ứng dụng.') : h.error ?? undefined,
      }));
      const prev = stagedImportFiles ?? [];
      const merged = [...prev];
      for (const item of mapped) {
        // Re-probing a fixed file reuses its handle id, so refresh that row in place.
        const index = merged.findIndex((x) => x.id === item.id);
        if (index >= 0) merged[index] = item; else merged.push(item);
      }
      stagedImportFiles = merged;
      importOpen = true;
    } catch (err) {
      if (epoch === importEpoch && generation === getDatabaseGenerationId()) notifyError(err, uiText('Không thể đăng ký tệp tài liệu.'));
    }
  }

  async function exportTopics(topicIds: string[]) {
    if (topicIds.length === 0) return;
    if (!isTauriRuntime()) {
      toastStore.push({ title: uiText('Mở hộp thoại xuất kiến thức (UI preview)'), variant: 'info' });
      return;
    }
    const dest = await openNativeSavePicker('knowledge-export.json', 'Xuất gói kiến thức');
    if (!dest) return;
    try {
      const count = await ipcCommands.exportKnowledge(topicIds, dest);
      toastStore.push({ title: uiText(`Đã xuất ${count} chủ đề ra tệp JSON`), variant: 'success' });
    } catch (err) {
      notifyError(err, uiText('Không thể xuất kiến thức.'));
    }
  }

  async function startSmartContinue(topicOverride?: TopicItem | null) {
    const intent = beginNavigationIntent();
    let t: TopicItem | null = topicOverride ?? activeTopic;
    if (!t) return;
    if (t.catalogueOnly) {
      try {
        t = await appStore.refreshTopicDetailForNavigation(t.id, () => isCurrentNavigation(intent));
      } catch (error) {
        if (isCurrentNavigation(intent)) notifyError(error, uiText('Không thể đọc dữ liệu lúc này. Vui lòng thử lại.'));
        return;
      }
      if (!t || !isCurrentNavigation(intent)) return;
    }
    if (t.validLessons === 0) {
      appStore.learningTopicId = t.id;
      const kind = t.flashcards.some(c => !c.locked) ? 'flashcard' : t.questions.some(q => !q.locked) ? 'qa' : (t.games?.length ?? 0) > 0 ? 'game' : null;
      if (kind) void startRealPracticeSession(kind, undefined, { scopeKind: 'topic', submode: 'practice' });
      else toastStore.push({ title: uiText('Không có nội dung phù hợp để học.'), variant: 'warning' });
      return;
    }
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
    } else if (t.chapters.length > 0) {
      // Every chapter is complete: land on the final chapter summary instead of slide 1 of chapter 1.
      targetChIdx = t.chapters.length - 1;
      targetLesIdx = Math.max(0, t.chapters[targetChIdx].lessons.length - 1);
      goSummary = true;
    }
    appStore.learningChapterIndex = targetChIdx;
    appStore.learningLessonIndex = targetLesIdx;
    const les = t.chapters[targetChIdx]?.lessons[targetLesIdx];
    slideIndex = Math.max(0, Math.min((les?.slideCount ?? 1) - 1, (les?.currentSlideIndex ?? 1) - 1));
    appStore.startLearningMode(goSummary ? 'summary' : 'slide', t.id);
  }

  const qaAnswerCache = new Map<string, Record<string, unknown>>();
  const qaAnswerKey = (session: SessionSnapshot, itemId: string) => `${getDatabaseGenerationId()}:${session.id}:${itemId}`;
  const isQaAnswerable = (phase: string) => ['front', 'ready', 'skipped'].includes(phase);
  function qaAnswerValues() {
    return { option_id: qaSelectedOpt, value: qaBoolean, text: qaFreeText, blanks: { ...qaClozeAnswers } };
  }

  function navigateQaItem(idx: number) {
    const session = appStore.activeSession;
    if (idx === qaIndex || idx < 0 || idx >= activeQuestions.length) return;
    const current = session?.items[qaIndex];
    if (session && current && isQaAnswerable(current.phase)) {
      qaAnswerCache.set(qaAnswerKey(session, current.id), qaAnswerValues());
    }
    syncQaItemState(idx);
  }

  function syncQaItemState(idx: number) {
    qaIndex = idx;
    const session = isTauriRuntime() ? appStore.activeSession : null;
    const item = session?.items[idx];
    const answer = item && session ? item.submitted_answer ?? qaAnswerCache.get(qaAnswerKey(session, item.id)) : undefined;
    qaSelectedOpt = typeof answer?.option_id === 'string' ? answer.option_id : null;
    qaBoolean = typeof answer?.value === 'boolean' ? answer.value : null;
    qaFreeText = typeof answer?.text === 'string' ? answer.text : '';
    qaClozeAnswers = answer?.blanks && typeof answer.blanks === 'object'
      ? Object.fromEntries(Object.entries(answer.blanks).filter((entry): entry is [string, string] => typeof entry[1] === 'string'))
      : {};
    qaSelfRating = null;
    if (!item) {
      qaPhase = 'before';
    } else if (item.phase === 'self_compare' || item.phase === 'self_assessed') {
      qaPhase = 'self-compare';
      if (item.latest_outcome === 'self_correct') qaSelfRating = 'correct';
      else if (item.latest_outcome === 'self_partial') qaSelfRating = 'partial';
      else if (item.latest_outcome === 'self_wrong') qaSelfRating = 'wrong';
    } else if (item.phase === 'feedback' || item.phase === 'resolved') {
      const correct = item.latest_outcome === 'correct' ||
        (item.latest_outcome === 'assisted' && Boolean(answer) && assistedQaAnswerMatches(item.public_payload, item.item_kind, qaAnswerValues()));
      qaPhase = correct ? 'after-correct' : 'after-wrong';
    } else if (item.phase === 'skipped' && !item.assisted) {
      qaPhase = 'skipped';
    } else {
      qaPhase = item.assisted ? 'assisted' : 'before';
    }
  }

  $effect(() => {
    const blocked = Boolean(
      learningPopup ||
        libraryPopup ||
        searchOpen ||
        importOpen ||
        topicPickerOpen ||
        activeImportPrompt ||
        appStore.reviewPanelOpen ||
        appStore.folderManagerOpen ||
        appStore.fallbackSettingsOpen,
    );
    if (blocked && !isTimerBlockedByOverlay) {
      // Flush pre-modal study time BEFORE blocking the timer (RULE-TIME H-09)
      flushForegroundSegment();
      isTimerBlockedByOverlay = true;
    } else if (!blocked && isTimerBlockedByOverlay) {
      isTimerBlockedByOverlay = false;
      foregroundSegmentStart = Date.now();
    }
  });

  $effect(() => {
    if (fcWaitingOnly) {
      if (!wasFcWaitingOnly) {
        flushForegroundSegment();
        wasFcWaitingOnly = true;
      }
      const timer = window.setInterval(() => {
        const now = Date.now();
        waitingClockNow = now;
        const items = appStore.activeSession?.items ?? [];
        const dueIdx = items.findIndex((i) => i.phase === 'waiting' && (i.waiting_until ?? 0) <= now);
        if (dueIdx >= 0) {
          fcIndex = dueIdx;
          fcFlipped = false;
        }
      }, 1000);
      return () => window.clearInterval(timer);
    }
    if (wasFcWaitingOnly) {
      wasFcWaitingOnly = false;
      foregroundSegmentStart = Date.now();
    }
  });

  async function syncSessionLocation(snapshot: SessionSnapshot, intent: NavigationIntent) {
    const topicId = snapshot.topic_id;
    const chapterId = snapshot.chapter_id;
    let topic = appStore.topics.find(candidate => candidate.id === topicId);
    if (topicId && (!topic || topic.catalogueOnly || (chapterId && !topic.chapters.some(chapter => chapter.id === chapterId)))) {
      topic = await appStore.refreshTopicDetailForNavigation(topicId, () => isCurrentNavigation(intent)) ?? undefined;
    }
    if (!isCurrentNavigation(intent)) return;
    const chapterIndex = chapterId ? topic?.chapters.findIndex(chapter => chapter.id === chapterId) ?? -1 : -1;
    if ((topicId && !topic) || (chapterId && chapterIndex < 0)) {
      throw new IpcCallError({ code: 'CONTENT_NOT_FOUND', message_key: 'CONTENT_NOT_FOUND', retryable: true });
    }
    if (topicId) appStore.learningTopicId = topicId;
    appStore.learningChapterIndex = chapterIndex;
    const chapter = topic?.chapters[chapterIndex];
    const currentEntity = snapshot.items[snapshot.cursor_index]?.entity_id;
    const mappedItem = topic && (snapshot.mode === 'flashcard'
      ? topic.flashcards.find(item => item.id === currentEntity)
      : snapshot.mode === 'qa' ? topic.questions.find(item => item.id === currentEntity)
      : topic.games?.find(item => item.entityId === currentEntity));
    appStore.learningLessonIndex = chapter?.lessons.findIndex(lesson => lesson.id === mappedItem?.lessonId) ?? -1;
  }

  async function startRealPracticeSession(
    kind: 'flashcard' | 'qa' | 'game',
    gameType?: GameTemplateId | string,
    options?: {
      scopeKind?: string;
      submode?: string;
      maxCount?: number;
      forceNew?: boolean;
      resumeSessionId?: string | null;
      retrySourceSessionId?: string;
      topicId?: string | null;
      chapterId?: string | null;
    },
    inheritedIntent?: NavigationIntent,
  ) {
    if (sourceApprovalBusy) return;
    const intent = inheritedIntent ?? beginNavigationIntent();
    const reqSeq = ++practiceStartSeq;
    const current = () => reqSeq === practiceStartSeq && isCurrentNavigation(intent);
    const topic = options?.topicId ? appStore.topics.find(candidate => candidate.id === options.topicId) : activeTopic;
    const ch = options?.chapterId ? topic?.chapters.find(chapter => chapter.id === options.chapterId) : activeChapter;
    const resolvedScope = options?.scopeKind ??
      (appStore.learningMode === 'total-review' || !ch ? 'topic' : 'chapter');
    const targetChapterId = resolvedScope === 'chapter' || (resolvedScope === 'retry' && options?.chapterId) ? ch?.id ?? null : null;
    if (isTauriRuntime() && !options?.resumeSessionId && (
      (resolvedScope !== 'global' && !topic) ||
      (resolvedScope === 'chapter' && !targetChapterId) ||
      (options?.chapterId && !ch)
    )) {
      toastStore.push({ title: uiText('Không còn nội dung phù hợp'), variant: 'warning' });
      return;
    }
    if (pendingPause || pendingPausePromise) {
      if (!pauseMayContinue(await pauseActiveSessionIfOpen()) || !current()) return;
    }
    fcBusy = false; qaBusy = false; gameBusy = false;
    previewPartial = false;
    if (kind === 'game' && !gameType && !options?.resumeSessionId) {
      pendingGameScope = resolvedScope;
      if (resolvedScope !== 'chapter') {
        appStore.learningChapterIndex = -1;
        appStore.learningLessonIndex = -1;
      }
      appStore.startLearningMode('game-select', topic?.id);
      return;
    }
    if (!isTauriRuntime()) {
      sessionStartedAt = Date.now();
      resetForegroundSegment();
      if (kind === 'flashcard') {
        fcIndex = 0;
        fcFlipped = false;
        appStore.startLearningMode('flashcard');
      } else if (kind === 'qa') {
        syncQaItemState(0);
        appStore.startLearningMode('qa');
      } else {
        appStore.startLearningMode('game-select');
      }
      return;
    }
    try {
      if (options?.forceNew && appStore.activeSession && !isSessionTerminal(appStore.activeSession.status)) {
        if (!await confirmSessionExit('finish-now', false)) return;
      }
      if (!current()) return;
      sessionStartedAt = Date.now();
      resetForegroundSegment();
      const previousStart = practiceStartTask;
      let releaseStart!: () => void;
      const ownStart = new Promise<void>(resolve => { releaseStart = resolve; });
      practiceStartTask = ownStart;
      let snap: SessionSnapshot | null = null;
      try {
        if (previousStart) await previousStart;
        if (!current()) return;
        if ((pendingPause || pendingPausePromise) && (!pauseMayContinue(await pauseActiveSessionIfOpen()) || !current())) return;
        const startContext = {requestId:generateRequestId(),generation:intent.generation!};
        const sendStart = () => ipcCommands.startOrResumeSession({
          scopeKind: resolvedScope,
          topicId: resolvedScope === 'global' ? null : (topic?.id ?? null),
          chapterId: targetChapterId,
          mode: kind,
          submode: options?.submode ?? (kind === 'flashcard'
            ? (resolvedScope === 'chapter' ? 'chapter_auto' : resolvedScope === 'global' ? 'due' : 'scheduled')
            : 'practice'),
          gameType: gameType ?? null,
          maxCount: options?.maxCount ?? null,
          resumeSessionId: options?.resumeSessionId ?? null,
          forceNew: options?.forceNew,
          retrySourceSessionId: options?.retrySourceSessionId,
        }, startContext);
        try { snap = await sendStart(); }
        catch (error) {
          if (!(error instanceof IpcCallError) || error.raw.details?.transport !== true || intent.generation !== getDatabaseGenerationId()) throw error;
          snap = await sendStart();
        }
        if (!current()) { await parkRetiredSnapshot(snap, intent.generation); return; }
        snap = await reconcileDeferredPause(snap, intent);
        if (!snap || !current()) return;
      } finally {
        releaseStart();
        if (practiceStartTask === ownStart) practiceStartTask = null;
      }
      try {
        await syncSessionLocation(snap, intent);
      } catch (error) {
        await parkRetiredSnapshot(snap, intent.generation);
        throw error;
      }
      if (!current()) { await parkRetiredSnapshot(snap, intent.generation); return; }
      if (appStore.activeSession?.id !== snap.id) qaAnswerCache.clear();
      appStore.activeSession = snap;
      waitingClockNow = Date.now();
      resetForegroundSegment();
      const targetTid = snap.topic_id ?? undefined;
      if (isSessionTerminal(snap.status)) {
        openSessionResult(kind === 'flashcard' ? 'flash' : kind);
        return;
      }
      if (kind === 'flashcard') {
        fcIndex = Math.min(Math.max(0, snap.cursor_index), Math.max(0, snap.items.length - 1));
        fcFlipped = snap.items[fcIndex]?.phase === 'back';
        appStore.startLearningMode('flashcard', targetTid);
      } else if (kind === 'qa') {
        syncQaItemState(Math.min(Math.max(0, snap.cursor_index), Math.max(0, snap.items.length - 1)));
        appStore.startLearningMode('qa', targetTid);
      } else {
        const resolvedGameType = (gameType ?? snap.game_type) as GameTemplateId | null;
        if (resolvedGameType) {
          activeGameId = resolvedGameType;
          gameRoundIndex = Math.min(Math.max(0, snap.cursor_index), Math.max(0, snap.items.length - 1));
          if (resolvedGameType === 'G-T01') appStore.startLearningMode('game-match', targetTid);
          else if (resolvedGameType === 'G-T02') appStore.startLearningMode('game-order', targetTid);
          else if (resolvedGameType === 'G-T03') appStore.startLearningMode('game-find', targetTid);
          else appStore.startLearningMode('game-complete', targetTid);
        } else {
          appStore.startLearningMode('game-select', targetTid);
        }
      }
    } catch (err) {
      if (!current()) return;
      if (err instanceof IpcCallError && err.raw.details?.blocked_session) {
        const blocked = err.raw.details.blocked_session as SessionSnapshot;
        try { await syncSessionLocation(blocked, intent); }
        catch (error) { if (current()) notifyError(error, uiText('Không thể tải lại phiên học.')); return; }
        if (!current()) return;
        appStore.activeSession = blocked;
        learningPopup = 'POP-24';
        toastStore.push({ title: uiText('Phiên ôn đang tạm khóa. Bạn có thể giữ phiên để học sau hoặc chủ động kết thúc phần đã làm.'), variant: 'warning' });
        return;
      }
      if (err instanceof IpcCallError && (err.code === 'LEARNING_GATE_LOCKED' || err.code === 'GATE_LOCKED')) {
        pendingLockedChapter = typeof err.raw.details?.chapter_id === 'string' ? err.raw.details.chapter_id : null;
        learningPopup = 'POP-23';
      } else if (
        err instanceof IpcCallError &&
        (err.code === 'NO_DUE_CARDS' || err.code === 'NO_ELIGIBLE_CONTENT')
      ) {
        learningPopup = 'POP-29';
      } else {
        notifyError(err, uiText('Không thể bắt đầu phiên luyện tập.'));
      }
    }
  }

  function handleMenuAction(action: string) {
    if (hasBlockingModalOpen() || hasActiveMenu() || sourceApprovalBusy) return;
    if (action === 'edit.find' && appStore.sourceViewerOpen) {
      window.dispatchEvent(new CustomEvent('knowledge:source-find')); return;
    }
    if (action === 'nav.dashboard' || action === 'view.dashboard') requestTabSwitch('dashboard');
    else if (action === 'nav.library' || action === 'view.library') requestTabSwitch('library');
    else if (action === 'nav.learning' || action === 'view.learning') requestTabSwitch('learning');
    else if (action === 'nav.search' || action === 'edit.find') {
      if (importOpen) {
        if (importSubmitting) return;
        releaseAndClearStagedImports();
        importDefaultTarget = 'auto';
        importEpoch += 1; importSubmitting = false; importOpen = false;
      }
      topicPickerOpen = false;
      searchOpen = true;
    } else if (action === 'file.import') {
      searchOpen = false;
      topicPickerOpen = false;
      libraryPopup = null;
      learningPopup = null;
      importDefaultTarget = 'auto';
      releaseAndClearStagedImports();
      stagedImportFiles = isTauriRuntime() ? [] : undefined;
      importOpen = true;
    } else if (action === 'file.new_topic') {
      searchOpen = false;
      if (importOpen) {
        if (importSubmitting) return;
        releaseAndClearStagedImports();
        importDefaultTarget = 'auto';
        importEpoch += 1; importSubmitting = false; importOpen = false;
      }
      requestTabSwitch('library');
      if (appStore.activeTab === 'library' && libraryPopup !== 'POP-20') {
        guardEditorLeave(() => {
          appStore.libraryEditorLessonId = null;
          libraryPopup = 'POP-06';
        });
      }
    } else if (action === 'file.save') {
      if (appStore.libraryEditorLessonId && lessonEditorRef) {
        lessonEditorRef.saveCurrentDraft();
      } else {
        toastStore.push({ title: uiText('Không có bài nào đang mở để lưu bản nháp.'), variant: 'info' });
      }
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
      toastStore.push({ title: uiText('Knowledge hoạt động 100% offline trên máy Mac.'), variant: 'info' });
    } else if (action === 'help.licenses') {
      void openSettings('ai');
    }
  }

  function hasVisibleChildModal(ignoredPopId?: string): boolean {
    return [...document.querySelectorAll<HTMLElement>('[role="dialog"]')].some(dialog =>
      (!ignoredPopId || dialog.dataset.popId !== ignoredPopId) && !dialog.classList.contains('k-dialog--inline') && dialog.getAttribute('aria-hidden') !== 'true' && dialog.getClientRects().length > 0);
  }
  function hasActiveMenu() {
    return [...document.querySelectorAll<HTMLElement>('[role="menu"]')].some(menu =>
      !menu.closest('[inert]') && menu.getClientRects().length > 0);
  }
  // Layer this Escape handler owns, in the same order it closes them below.
  // Search, the topic picker and the side panels are not modal layers.
  function currentOverlayPopId(): string | null {
    if (searchOpen || topicPickerOpen || appStore.sourceViewerOpen || appStore.reviewPanelOpen || appStore.folderManagerOpen) return null;
    if (importOpen) return 'POP-02';
    if (libraryPopup) return libraryPopup;
    if (learningPopup) return learningPopup;
    if (appStore.fallbackSettingsOpen) return 'POP-40';
    return null;
  }

  function hasBlockingModalOpen(ignoreIdleImport = false) {
    return Boolean((importOpen && !ignoreIdleImport) || topicPickerOpen || libraryPopup || learningPopup || activeImportPrompt || reprocessPassword || appStore.fallbackSettingsOpen || hasVisibleChildModal(ignoreIdleImport ? 'POP-02' : undefined));
  }
  function closeSourceViewer() {
    if (sourceApprovalBusy) return;
    reviewSourceOrigin = null;
    sourceAssistance = null;
    appStore.sourceViewerOpen = false;
  }
  function restoreReviewAfterMissingSource(sourceId: string) {
    if (!reviewSourceOrigin || reviewSourceOrigin.sourceId !== sourceId
      || reviewSourceOrigin.topicId !== appStore.selectedTopicId || appStore.activeSourceVersionId !== sourceId) return false;
    closeSourceViewer();
    appStore.reviewPanelOpen = appStore.activeTab === 'library' && !appStore.selectedTopic?.catalogueOnly;
    toastStore.push({ title: uiText('Nguồn không khả dụng'), variant: 'error' });
    return true;
  }
  function handleGlobalKeydown(e: KeyboardEvent) {
    if (e.isComposing || e.defaultPrevented || hasActiveMenu()) return;
    if (sourceApprovalBusy) { e.stopImmediatePropagation(); return; }
    const learningPanel = appStore.inLearningSession && (
      (appStore.slideNavOpen && ['slide', 'summary'].includes(appStore.learningMode)) ||
      (appStore.fcProgressOpen && appStore.learningMode === 'flashcard') ||
      (appStore.qaNavOpen && appStore.learningMode === 'qa') ||
      (appStore.resultDetailOpen && appStore.learningMode.startsWith('result-'))
    );
    if (appStore.sourceViewerOpen && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f' && !hasBlockingModalOpen()) {
      e.preventDefault(); e.stopImmediatePropagation();
      window.dispatchEvent(new CustomEvent('knowledge:source-find')); return;
    }
    if (e.key === 'Escape') {
      const dialogs = document.querySelectorAll<HTMLElement>('[role="dialog"]');
      const topDialog = dialogs[dialogs.length - 1];
      if (topDialog?.dataset.closeDisabled === 'true') { e.preventDefault(); e.stopImmediatePropagation(); return; }
      if (resolveEscapeOwner(topModalOwner(), currentOverlayPopId(), hasOpenModalLayer()) === 'modal') return;
      if (libraryPopupSubmitting) return;
      if (activeImportPrompt) return;
      const ownedOverlay = searchOpen || importOpen || topicPickerOpen || libraryPopup || learningPopup || appStore.sourceViewerOpen || appStore.reviewPanelOpen || appStore.folderManagerOpen || appStore.fallbackSettingsOpen;
      if (ownedOverlay) { e.preventDefault(); e.stopImmediatePropagation(); }
      if (searchOpen) { searchOpen = false; return; }
      if (importOpen) {
        if (importSubmitting) return;
        releaseAndClearStagedImports();
        importDefaultTarget = 'auto';
        importEpoch += 1; importSubmitting = false; importOpen = false;
        return;
      }
      if (topicPickerOpen) { topicPickerOpen = false; return; }
      if (libraryPopup) {
        if (libraryPopup === 'POP-20') {
          pendingTabAfterEditorLeave = null;
          pendingEditorLeaveAction = null;
        }
        libraryPopup = null;
        clearLibraryPopupTargets();
        return;
      }
      if (learningPopup) { if (!pendingFinish && !pendingReport) { learningPopup = null; pendingLockedChapter = null; newQaFromResult = false; } return; }
      if (appStore.sourceViewerOpen) {
        // The find bar sits inside the viewer, so it must close before the viewer itself.
        if (sourceFindOpen) { window.dispatchEvent(new CustomEvent('knowledge:source-close-find')); return; }
        closeSourceViewer(); return;
      }
      if (appStore.reviewPanelOpen) { appStore.reviewPanelOpen = false; return; }
      if (appStore.folderManagerOpen) { appStore.folderManagerOpen = false; return; }
      if (appStore.fallbackSettingsOpen) { appStore.fallbackSettingsOpen = false; return; }
      if (learningPanel) return; // SidePanel handles its own Escape before Focus mode.
      if (appStore.overlaySidebarOpen) {
        e.preventDefault(); e.stopImmediatePropagation();
        appStore.overlaySidebarOpen = false;
        return;
      }
      if (appStore.learningFocusMode) { appStore.learningFocusMode = false; return; }
      return;
    }

    if (learningPanel || appStore.overlaySidebarOpen) return;
    const hasModalOpen = Boolean(
      searchOpen ||
        importOpen ||
        topicPickerOpen ||
        libraryPopup ||
        learningPopup ||
        activeImportPrompt ||
        reprocessPassword || hasVisibleChildModal() ||
        appStore.sourceViewerOpen ||
        appStore.reviewPanelOpen ||
        appStore.folderManagerOpen ||
        appStore.fallbackSettingsOpen,
    );
    if (hasModalOpen) return;

    const overrides = settingsStore.values['shortcuts.overrides'];
    const typing = isTypingTarget(e.target);

    if (!typing || e.metaKey || e.ctrlKey) {
      if (matchesShortcut(e, 'nav.dashboard', overrides)) { e.preventDefault(); requestTabSwitch('dashboard'); return; }
      if (matchesShortcut(e, 'nav.library', overrides)) { e.preventDefault(); requestTabSwitch('library'); return; }
      if (matchesShortcut(e, 'nav.learning', overrides)) { e.preventDefault(); requestTabSwitch('learning'); return; }
      if (matchesShortcut(e, 'nav.search', overrides)) { e.preventDefault(); searchOpen = !searchOpen; return; }
      if (matchesShortcut(e, 'file.import', overrides)) {
        e.preventDefault();
        importDefaultTarget = 'auto';
        releaseAndClearStagedImports();
        stagedImportFiles = isTauriRuntime() ? [] : undefined;
        importOpen = true;
        return;
      }
      if (matchesShortcut(e, 'file.new_topic', overrides)) {
        e.preventDefault();
        requestTabSwitch('library');
        if (appStore.activeTab === 'library' && libraryPopup !== 'POP-20') {
          guardEditorLeave(() => {
            appStore.libraryEditorLessonId = null;
            libraryPopup = 'POP-06';
          });
        }
        return;
      }
      if (matchesShortcut(e, 'view.sidebar', overrides)) { e.preventDefault(); appStore.toggleSidebar(); return; }
    }

    if (e.metaKey || e.ctrlKey) {
      const k = e.key.toLowerCase();
      if (!e.altKey && !e.shiftKey && k === ',') { e.preventDefault(); void openSettings(); return; }
      if (!e.altKey && (k === '+' || (!e.shiftKey && k === '='))) { e.preventDefault(); settingsStore.stepUiScale(1); return; }
      if (!e.altKey && !e.shiftKey && k === '-') { e.preventDefault(); settingsStore.stepUiScale(-1); return; }
      if (!e.altKey && !e.shiftKey && k === '0') { e.preventDefault(); settingsStore.update('appearance.ui_scale', 100); return; }
    }

    if (typing && !(e.metaKey || e.ctrlKey)) return;

    if (appStore.inLearningSession) {
      if (appStore.learningMode === 'slide') {
        if (matchesShortcut(e, 'learn.slide_next', overrides) && slideIndex < activeSlides.length - 1) {
          e.preventDefault();
          slideSession?.captureVisibleSlide();
          slideIndex += 1;
        } else if (matchesShortcut(e, 'learn.slide_prev', overrides) && slideIndex > 0) {
          e.preventDefault();
          slideSession?.captureVisibleSlide();
          slideIndex -= 1;
        }
      } else if (appStore.learningMode === 'flashcard') {
        if (matchesShortcut(e, 'learn.fc_flip', overrides)) {
          e.preventDefault();
          void handleFlipFlashcard();
        } else if (fcFlipped) {
          if (matchesShortcut(e, 'learn.fc_again', overrides)) { e.preventDefault(); void handleRateFlashcard('again'); }
          else if (matchesShortcut(e, 'learn.fc_hard', overrides)) { e.preventDefault(); void handleRateFlashcard('hard'); }
          else if (matchesShortcut(e, 'learn.fc_good', overrides)) { e.preventDefault(); void handleRateFlashcard('good'); }
          else if (matchesShortcut(e, 'learn.fc_easy', overrides)) { e.preventDefault(); void handleRateFlashcard('easy'); }
        }
      } else if (appStore.learningMode === 'qa' && (qaPhase === 'before' || qaPhase === 'assisted') && !e.altKey && !e.shiftKey && !e.metaKey && !e.ctrlKey) {
        const qaChoiceBound = overrides['learn.qa_choice'] ?? 'A–D';
        if (qaChoiceBound === 'A–D') {
          const idx = ['a', 'b', 'c', 'd'].indexOf(e.key.toLowerCase());
          const q = activeQuestions[qaIndex % Math.max(1, activeQuestions.length)];
          if (idx >= 0 && q?.templateId === 'Q-T01' && q.options?.[idx]) {
            e.preventDefault();
            qaSelectedOpt = q.options[idx].id;
          }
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
    window.addEventListener('keydown', handleGlobalKeydown, true);

    const handleSourceFindState = (event: Event) => {
      sourceFindOpen = Boolean((event as CustomEvent<{ open?: boolean }>).detail?.open);
    };
    window.addEventListener('knowledge:source-find-state', handleSourceFindState);

    const handleVisibility = () => {
      if (document.visibilityState === 'hidden') {
        flushForegroundSegment();
        isWindowForeground = false;
      } else {
        isWindowForeground = document.hasFocus();
        foregroundSegmentStart = Date.now();
      }
    };
    const handleWindowBlur = () => {
      flushForegroundSegment();
      isWindowForeground = false;
      dragDepth = 0;
    };
    const handleWindowFocus = () => {
      isWindowForeground = document.visibilityState === 'visible';
      foregroundSegmentStart = Date.now();
    };
    document.addEventListener('visibilitychange', handleVisibility);
    window.addEventListener('blur', handleWindowBlur);
    window.addEventListener('focus', handleWindowFocus);

    let disposed = false;
    let unlistenMenu: () => void = () => {};
    let unlistenSync: () => void = () => {};
    let unlistenEvents: () => void = () => {};
    let unlistenDragDrop: () => void = () => {};

    void (async () => {
      // Subscribe BEFORE snapshot (Spec H §5)
      const offEvents = await subscribeDomainEvents({
        onKnowledgeChanged: () => {
          editorRefreshSeq += 1; sourceRefreshSeq += 1;
          void appStore.hydrateAll();
        },
        onSessionChanged: () => {
          void appStore.hydrateAll();
        },
        onSettingsChanged: () => {
          void settingsStore.hydrateFromBackend();
        },
        onTaskUpdated: (ev) => {
          if (ev.payload?.kind === 'model_download') return;
          void tasksStore.hydrateFromBackend(true);
        },
        onTaskFinished: (ev) => {
          if (ev.payload?.kind === 'model_download') return;
          void tasksStore.hydrateFromBackend(false);
          void appStore.hydrateAll();
          const st = typeof ev.payload?.state === 'string' ? ev.payload.state : undefined;
          if (ev.payload?.ok !== false && st !== 'failed' && st !== 'cancelled') {
            playSoundCue('task');
          }
        },
        onGenerationReset: () => {
          cancelReprocess(); pendingLockedChapter = null;
          learningPopupOperation++; learningPopupBusy = false; pendingFinish = null; pendingReport = null;
          pendingPause = null; pendingPausePromise = null; deferredPauses.clear(); pauseTasks.clear(); practiceStartTask = null;
          beginNavigationIntent(); searchNavigationSequence++; searchSelection=null;
          resetForegroundSegment(0);
          fcBusy = false; qaBusy = false; gameBusy = false;
          libraryPopupEpoch++; libraryPopupSubmitting = false;
          pendingGameScope = null; newQaFromResult = false; needsPracticeFilter = false;
          practiceStartSeq += 1;
          qaAnswerCache.clear();
          libraryPopup = null;
          clearLibraryPopupTargets();
          learningPopup = null;
          lastReportPayload = null;
          pendingLessonDraft = null;
          sourceAssistance = null; sourceApprovalBusy = false;
          searchOpen = false;
          importDefaultTarget = 'auto';
        importEpoch += 1; importSubmitting = false; importOpen = false;
          dismissedImportPromptIds = {};
          wrongPasswordJobId = null;
          lessonEditorDirty = false;
          lessonEditorSession = null;
          pendingLessonDraft = null;
          pendingTabAfterEditorLeave = null;
          pendingEditorLeaveAction = null;
          releaseAndClearStagedImports();
          topicPickerOpen = false;
          appStore.resetAfterGenerationChange();
          settingsStore.resetAfterGenerationChange();
        },
      });
      if (disposed) {
        offEvents();
        return;
      }
      unlistenEvents = offEvents;

      if (isTauriRuntime()) {
        try {
          const { getCurrentWebview } = await import('@tauri-apps/api/webview');
          const offDrag = await getCurrentWebview().onDragDropEvent((event) => {
            if (importSubmitting || hasBlockingModalOpen(true)) { dragDepth = 0; return; }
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
          if (disposed) {
            offDrag();
          } else {
            unlistenDragDrop = offDrag;
          }
        } catch {
          // webview drag-drop optional
        }
        if (disposed) return;
        try {
          await bootstrapApp();
          if (disposed) return;
          await Promise.all([settingsStore.hydrateFromBackend(), appStore.hydrateAll()]);
        } catch (err) {
          if (!disposed) {
            appStore.hydrateError = err instanceof Error ? err.message : 'Không thể khởi tạo dữ liệu ứng dụng.';
            notifyError(err, uiText('Không thể khởi tạo dữ liệu ứng dụng.'));
          }
          return;
        }
      }
    })();

    void listenNativeMenu(handleMenuAction).then((fn) => {
      if (disposed) fn();
      else unlistenMenu = fn;
    });
    void listenSettingsSync((_payload, generation) => {
      if (!isCurrentDatabaseGeneration(generation)) return;
      void settingsStore.hydrateFromBackend();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenSync = fn;
    });

    return () => {
      disposed = true;
      cancelReprocess();
      stopTheme();
      document.removeEventListener('visibilitychange', handleVisibility);
      window.removeEventListener('blur', handleWindowBlur);
      window.removeEventListener('focus', handleWindowFocus);
      window.removeEventListener('resize', updateSize);
      window.removeEventListener('keydown', handleGlobalKeydown, true);
      window.removeEventListener('knowledge:source-find-state', handleSourceFindState);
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
        : waiting.errorCode === 'PDF_PASSWORD_INVALID' || wrongPasswordJobId === waiting.id
          ? 'POP-04-wrong'
          : 'POP-04';
    return { job: waiting, kind };
  });

  function mapTopicMenuAction(action: string, topic: TopicItem) {
    bulkTargetTopicIds = [];
    popupTargetEntityId = null;
    popupTargetTopic = topic;
    if (action === 'edit') libraryPopup = 'POP-08';
    else if (action === 'move') libraryPopup = 'POP-09';
    else if (action === 'duplicate') libraryPopup = 'POP-10';
    else if (action === 'reprocess') libraryPopup = 'POP-18';
    else if (action === 'delete') openDeleteTopicsPopup([topic.id], topic);
    else if (action === 'export') void exportTopics([topic.id]);
  }

  function mapTopicDetailPopup(popId: string, targetEntityId?: string | null) {
    bulkTargetTopicIds = [];
    popupTargetTopic = appStore.selectedTopic;
    popupTargetEntityId = targetEntityId ?? null;
    popupEditorProjection = null;
    const practiceEditor = /^POP-1[456](?:$|-)/.test(popId);
    if (isTauriRuntime() && practiceEditor && targetEntityId) {
      if (!editorTopic || !activeEditorProjection?.entities.some((entity) => entity.id === targetEntityId)) {
        toastStore.push({ title: uiText('Nội dung biên tập chưa sẵn sàng.'), variant: 'warning' });
        clearLibraryPopupTargets();
        return;
      }
      popupTargetTopic = editorTopic;
      popupEditorProjection = activeEditorProjection;
    }
    if (popId === 'POP-21') {
      const t = appStore.selectedTopic;
      if (t) {
        void exportTopics([t.id]);
      } else {
        toastStore.push({ title: uiText('Chưa chọn chủ đề để xuất.'), variant: 'warning' });
      }
      return;
    }
    if (popId === 'POP-11' && popupTargetTopic) {
      openDeleteTopicsPopup([popupTargetTopic.id], popupTargetTopic);
      return;
    }
    const allowed: LibraryPopupSpec[] = [
      'POP-06', 'POP-08', 'POP-09', 'POP-10', 'POP-11', 'POP-12', 'POP-13',
      'POP-14', 'POP-15', 'POP-16', 'POP-16-order', 'POP-16-find', 'POP-16-complete',
      'POP-17', 'POP-18', 'POP-19', 'POP-20',
    ];
    if (allowed.includes(popId as LibraryPopupSpec)) {
      libraryPopup = popId as LibraryPopupSpec;
    }
  }

  function resolveEditorSlideEntity(topic: TopicItem | null, targetId = appStore.libraryEditorLessonId) {
    if (!topic) return { entityId: null as string | null, title: '', markdown: '', keywords: '', templateId: 'S-T03', chapterLabel: '' };
    for (const ch of topic.chapters) {
      if (ch.summaryEntityId && ch.summaryEntityId === targetId) {
        return {
          entityId: ch.summaryEntityId,
          revisionId: ch.summaryRevisionId,
          title: ch.summarySlide.title,
          markdown: slideMarkdownOf(ch.summarySlide),
          keywords: slideKeywordsOf(ch.summarySlide),
          templateId: 'S-T08',
          chapterLabel: ch.title,
        };
      }
      for (const les of ch.lessons) {
        if (les.id === targetId || les.slides.some((s) => s.id === targetId)) {
          const sl = les.slides.find((s) => s.id === targetId) ?? les.slides[0];
          const bodyText = slideMarkdownOf(sl?.payload) || `## ${les.title}`;
          return {
            entityId: sl?.id ?? null,
            revisionId: sl?.revisionId,
            title: sl?.title ?? les.title,
            markdown: bodyText,
            keywords: slideKeywordsOf(sl?.payload),
            templateId: sl?.templateId ?? 'S-T03',
            chapterLabel: ch.title,
          };
        }
      }
    }
    return { entityId: null as string | null, title: '', markdown: '', keywords: '', templateId: 'S-T03', chapterLabel: '' };
  }

  async function originalEditorPayload(
    topicId: string, entityId: string, templateId: string, revisionId?: string, preservePayload = false,
  ) {
    if (!preservePayload && templateId !== 'S-T06' && templateId !== 'S-T08') return undefined;
    const detail = await ipcCommands.getTopicDetail(topicId, { forEditor: true });
    const entity = detail.entities.find(entry => entry.id === entityId);
    if (!entity || (revisionId && entity.current_revision_id !== revisionId)) {
      throw new IpcCallError({ code: entity ? 'REVISION_CONFLICT' : 'CONTENT_NOT_FOUND',
        message_key: entity ? 'REVISION_CONFLICT' : 'CONTENT_NOT_FOUND', retryable: true });
    }
    return entity.payload;
  }

  function findSlideInTopic(topic: TopicItem | null, slideId: string | null) {
    if (!topic || !slideId) return null;
    for (const chapter of topic.chapters) {
      for (const lesson of chapter.lessons) {
        const slide = lesson.slides.find((item) => item.id === slideId);
        if (slide) return { chapter, lesson, slide };
      }
    }
    return null;
  }

  function draftPopupInitialValues(raw: Record<string, unknown>): Record<string, unknown> | null {
    const templateId = String(raw.template_id ?? '');
    if (templateId === 'F-T01') {
      return { templateId, front: String(raw.question ?? ''), back: String(raw.answer ?? ''), explanation: String(raw.explanation ?? '') };
    }
    if (templateId === 'F-T02') {
      return { templateId, front: String(raw.term ?? ''), back: String(raw.definition ?? ''), explanation: String(raw.distinction ?? '') };
    }
    if (templateId === 'F-T03') {
      const clozeBlanks = readFlashcardClozeBlanks(raw.blanks);
      return {
        templateId,
        front: String(raw.text ?? ''),
        back: clozeBlanks.map(({ answer }) => answer).join(', '),
        clozeBlanks,
        explanation: String(raw.explanation ?? ''),
      };
    }
    if (templateId === 'Q-T01') {
      const options = Array.isArray(raw.options) ? (raw.options as Array<Record<string, unknown>>) : [];
      return {
        templateId,
        question: String(raw.question ?? ''),
        options: options.map((option) => String(option.text ?? '')),
        optionIds: options.map((option) => String(option.id ?? '')),
        correctIndex: options.findIndex((option) => option.id === raw.correct_id),
        explanation: String(raw.explanation ?? ''),
      };
    }
    if (templateId === 'Q-T02') {
      return { templateId, question: String(raw.statement ?? ''), correctBoolean: Boolean(raw.correct), explanation: String(raw.explanation ?? '') };
    }
    if (templateId === 'Q-T03') {
      return {
        templateId,
        question: String(raw.question ?? ''),
        refAnswer: String(raw.reference_answer ?? ''),
        explanation: String(raw.explanation ?? ''),
      };
    }
    if (templateId === 'Q-T04') {
      const blanks = Array.isArray(raw.blanks) ? (raw.blanks as Array<Record<string, unknown>>) : [];
      const accepted = Array.isArray(blanks[0]?.accepted_answers) ? (blanks[0].accepted_answers as unknown[]) : [];
      return {
        templateId,
        question: String(raw.text ?? ''),
        clozeAnswer: String(accepted[0] ?? ''),
        clozeAccepted: blanks.map((blank) => {
          const values = Array.isArray(blank.accepted_answers) ? (blank.accepted_answers as unknown[]) : [];
          return String(values[0] ?? '');
        }),
        explanation: String(raw.explanation ?? ''),
      };
    }
    return null;
  }

  const popupInitialValues = $derived.by<Record<string, unknown> | null>(() => {
    const topic = popupTargetTopic ?? appStore.selectedTopic;
    const id = popupTargetEntityId;
    if (!topic || !id || !libraryPopup) return null;
    if (libraryPopup === 'POP-13') {
      const found = findSlideInTopic(topic, id);
      return found ? { templateId: found.slide.templateId } : null;
    }
    if (libraryPopup.startsWith('POP-14')) {
      const card = topic.flashcards.find((item) => item.id === id);
      if (!card) return null;
      return {
        entityId: id,
        templateId: card.templateId,
        front: card.term ?? card.clozeText ?? card.frontPrompt,
        back: card.backAnswer,
        clozeBlanks: card.clozeBlanks,
        explanation: card.distinction ?? card.explanation ?? '',
      };
    }
    if (libraryPopup.startsWith('POP-15')) {
      const question = topic.questions.find((item) => item.id === id);
      if (!question) return null;
      return {
        entityId: id,
        templateId: question.templateId,
        question: question.question,
        explanation: question.explanation ?? '',
        correctBoolean: question.correctBoolean ?? false,
        refAnswer: question.referenceAnswer ?? '',
        clozeAnswer: question.clozeBlanks?.[0]?.accepted?.[0] ?? '',
        clozeAccepted: question.clozeBlanks?.map((blank) => blank.accepted[0] ?? '') ?? [],
        options: question.options?.map((option) => option.text) ?? [],
        optionIds: question.options?.map((option) => option.id) ?? [],
        correctIndex: question.options?.findIndex((option) => option.id === question.correctOptionId) ?? -1,
      };
    }
    if (libraryPopup.startsWith('POP-16')) {
      const game = topic.games?.find((item) => item.entityId === id);
      if (!game) return null;
      return { entityId: id, templateId: game.templateId, gameInput: gameRawFromRound(game) };
    }
    return null;
  });

  async function startAddSlide(lessonId?: string) {
    const topic = popupTargetTopic ?? appStore.selectedTopic;
    let targetLessonId = lessonId ?? null;
    if (!targetLessonId && topic) {
      for (const chapter of topic.chapters) {
        if (chapter.lessons[0]) {
          targetLessonId = chapter.lessons[0].id;
          break;
        }
      }
    }
    if (!topic || !targetLessonId) {
      toastStore.push({ title: uiText('Chưa có bài học để thêm slide.'), variant: 'warning' });
      return;
    }
    if (!isTauriRuntime()) {
      appStore.libraryEditorLessonId = targetLessonId;
      toastStore.push({ title: uiText('Thêm Slide (UI preview)'), variant: 'info' });
      return;
    }
    try {
      const created = await ipcCommands.createPracticeEntity(
        topic.id,
        targetLessonId,
        'Slide mới',
        buildSlidePayload('S-T03', 'Slide mới', ''),
      );
      await appStore.refreshTopicDetail(topic.id);
      appStore.libraryEditorLessonId = created.id;
    } catch (err) {
      notifyError(err, uiText('Không thể tạo slide mới.'));
    }
  }

  function startEditSlide(slideId: string) {
    beginNavigationIntent();
    if (!slideId) {
      toastStore.push({ title: uiText('Chưa chọn slide để chỉnh sửa.'), variant: 'warning' });
      return;
    }
    appStore.libraryEditorLessonId = slideId;
  }

  $effect(() => {
    const popup = libraryPopup;
    const entityId = popupTargetEntityId;
    const genSnap = appStore.generationSeq;
    const seq = ++popupDraftSeq;
    popupDraftValues = null;
    if (!popup || !entityId || !isTauriRuntime()) return;
    if (!popup.startsWith('POP-14') && !popup.startsWith('POP-15')) return;
    const revision = popupPracticeRevision;
    if (!revision) return;
    let cancelled = false;
    void ipcCommands
      .loadContentDraft(entityId, revision)
      .then((payload) => {
        if (!cancelled && seq === popupDraftSeq && appStore.generationSeq === genSnap && payload) {
          popupDraftValues = {
            ...draftPopupInitialValues(payload),
            entityId,
            draftKey: `${genSnap}:${entityId}:${seq}`,
          };
        }
      })
      .catch(() => {
        if (!cancelled && seq === popupDraftSeq) popupDraftValues = null;
      });
    return () => {
      cancelled = true;
    };
  });

  function isCurrentLessonEditor(editor: LessonEditorSession) {
    return lessonEditorSession === editor && appStore.activeTab === 'library' &&
      editor.generationSeq === appStore.generationSeq &&
      editor.generation === getDatabaseGenerationId() &&
      editor.topicId === appStore.selectedTopicId && editor.targetId === appStore.libraryEditorLessonId;
  }

  function lessonEditorWriteKey(editor: LessonEditorSession) {
    return `${editor.generationSeq}:${editor.entityId}`;
  }

  $effect(() => {
    const topic = appStore.activeTab === 'library' ? appStore.selectedTopic : null;
    const targetId = appStore.libraryEditorLessonId;
    const existing = lessonEditorSession;
    // A catalogue-only projection has no chapters yet, so it must not seed an editor session.
    if (!topic || !targetId || topic.catalogueOnly) {
      if (existing) lessonEditorSession = null;
      return;
    }
    const sameEditor = existing && isCurrentLessonEditor(existing);
    if (sameEditor && existing.entityId && (existing.revisionId || !isTauriRuntime())) return;
    const target = resolveEditorSlideEntity(topic, targetId);
    if (sameEditor && (!target.entityId || (isTauriRuntime() && !target.revisionId))) return;
    lessonEditorSession = {
      ...target,
      generation: getDatabaseGenerationId(), generationSeq: appStore.generationSeq,
      topicId: topic.id, targetId,
    };
  });

  $effect(() => {
    const editor = lessonEditorSession;
    editorDraft = null;
    pendingEditorRefs = null;
    const revisionId = editor?.revisionId;
    if (!editor?.entityId || !revisionId || !isTauriRuntime()) return;
    let cancelled = false;
    const entityId = editor.entityId;
    const pendingWrite = dispatchedLessonEditorWrites.get(lessonEditorWriteKey(editor));
    void Promise.resolve(pendingWrite).catch(() => false).then(() => {
      if (cancelled || !isCurrentLessonEditor(editor)) return null;
      return ipcCommands.loadContentEditorDraft(entityId, revisionId);
    }).then((stored) => {
      if (cancelled || !isCurrentLessonEditor(editor) || !stored || editorDraft?.editor === editor) return;
      editorDraft = { editor, payload: stored.payload, sourceRefs: stored.source_refs, key: revisionId };
    }).catch((error) => {
      if (!cancelled && isCurrentLessonEditor(editor) && editorDraft?.editor !== editor) {
        notifyError(error, uiText('Không thể tải bản nháp.'));
      }
    });
    return () => { cancelled = true; };
  });

  async function writeLessonEditor(editor: LessonEditorSession, draft: LessonDraft, publish: boolean) {
    const { topicId, entityId, templateId, revisionId } = editor;
    if (!isCurrentLessonEditor(editor)) return false;
    if (!entityId || !revisionId) {
      throw new IpcCallError({code: 'CONTENT_NOT_FOUND', message_key: 'CONTENT_NOT_FOUND', retryable: true});
    }
    const key = lessonEditorWriteKey(editor);
    const { title, markdown, keywords } = draft;
    const queued = lessonEditorWrites.get(key);
    // A new session waits only for writes that actually reached IPC, not for a retired read.
    const previous = queued?.editor === editor ? queued.task : dispatchedLessonEditorWrites.get(key);
    // Keep the read and write together so requests for the same revision commit in click order.
    const operation = Promise.resolve(previous).catch(() => false).then(async () => {
      if (!isCurrentLessonEditor(editor)) return false;
      const refs = pendingEditorRefs?.editor === editor ? pendingEditorRefs.refs : [];
      const hasSources = refs.length > 0 || savedEditorRefs.length > 0;
      // A citation-only edit must not rebuild the template or change its recall target.
      const originalUntouched = hasSources && title.trim() === editor.title.trim() &&
        markdown === editor.markdown && keywords === editor.keywords;
      const savedPayload = editorDraftPayload;
      const draftUntouched = hasSources && savedPayload && editorDraftSlide &&
        title.trim() === String(savedPayload.title ?? editor.title).trim() &&
        markdown === slideMarkdownOf(editorDraftSlide) && keywords === slideKeywordsOf(savedPayload);
      const original = await originalEditorPayload(topicId, entityId, templateId, revisionId, originalUntouched);
      if (!isCurrentLessonEditor(editor)) return false;
      const payload = (draftUntouched ? savedPayload : originalUntouched ? original : undefined)
        ?? buildSlidePayload(templateId, title, markdown, keywords, original);
      const write = publish
        ? ipcCommands.publishContentRevision(entityId, title, payload, revisionId, refs)
        : ipcCommands.saveContentDraft(entityId, payload, revisionId, refs);
      dispatchedLessonEditorWrites.set(key, write);
      try {
        await write;
      } finally {
        if (dispatchedLessonEditorWrites.get(key) === write) dispatchedLessonEditorWrites.delete(key);
      }
      if (!isCurrentLessonEditor(editor)) return false;
      if (!publish) {
        editorDraft = { editor, payload, sourceRefs: [...savedEditorRefs, ...refs], key: editorDraftKey };
        if (pendingEditorRefs?.editor === editor) {
          pendingEditorRefs = { editor, refs: pendingEditorRefs.refs.filter((ref) => !refs.includes(ref)) };
        }
      }
      return true;
    });
    lessonEditorWrites.set(key, { editor, task: operation });
    try {
      return await operation;
    } finally {
      if (lessonEditorWrites.get(key)?.task === operation) lessonEditorWrites.delete(key);
    }
  }

  async function handleLibraryPopupConfirm(payload?: Record<string, unknown>) {
    const spec = libraryPopup;
    const targetTopic = popupTargetTopic ?? appStore.selectedTopic;
    const targetIds = bulkTargetTopicIds.length > 0 ? [...bulkTargetTopicIds] : targetTopic ? [targetTopic.id] : [];
    if (!spec || libraryPopupSubmitting) return;
    const practiceRevision = popupPracticeRevision;
    if (isTauriRuntime() && popupTargetEntityId && /^POP-1[456](?:$|-)/.test(spec) && !practiceRevision) {
      toastStore.push({ title: uiText('Nội dung biên tập chưa sẵn sàng.'), variant: 'warning' });
      return;
    }

    const epoch = libraryPopupEpoch;
    const closePopup = () => {
      if (epoch !== libraryPopupEpoch) return;
      libraryPopup = null;
      clearLibraryPopupTargets();
    };

    if (!isTauriRuntime() && spec !== 'POP-17') {
      closePopup();
      toastStore.push({ title: uiText('Đã lưu thay đổi (UI preview)'), variant: 'success' });
      return;
    }

    libraryPopupSubmitting = true;
    try {
      if (spec === 'POP-06-folder') {
        const name = String(payload?.name ?? '').trim();
        if (!name) {
          toastStore.push({ title: uiText('Vui lòng nhập tên thư mục.'), variant: 'warning' });
          return;
        }
        await ipcCommands.createFolder(name);
        closePopup();
        await appStore.hydrateAll();
        toastStore.push({ title: uiText(`Đã tạo thư mục “${name}”`), variant: 'success' });
      } else if (spec === 'POP-06') {
        const title = String(payload?.name ?? '').trim();
        const description = String(payload?.description ?? '').trim();
        const folderId = payload?.folderId ? String(payload.folderId) : null;
        if (!title) {
          toastStore.push({ title: uiText('Vui lòng nhập tên chủ đề.'), variant: 'warning' });
          return;
        }
        const generation = getDatabaseGenerationId();
        const intent = navigationIntentSeq;
        const current = () => epoch === libraryPopupEpoch && generation === getDatabaseGenerationId() && intent === navigationIntentSeq;
        const created = await ipcCommands.createTopic(title, description, folderId);
        if (!current()) return;
        closePopup();
        await appStore.hydrateAll();
        if (!current() || appStore.activeTab !== 'library') return;
        appStore.openTopicDetail(created.id);
        toastStore.push({ title: uiText(`Đã tạo chủ đề “${title}”`), variant: 'success' });
      } else if (spec === 'POP-08-folder' && popupTargetFolderId) {
        const name = String(payload?.name ?? '').trim();
        if (!name) {
          toastStore.push({ title: uiText('Vui lòng nhập tên thư mục.'), variant: 'warning' });
          return;
        }
        await ipcCommands.renameFolder(popupTargetFolderId, name, popupFolderMetadataRev);
        closePopup();
        await appStore.hydrateAll();
        toastStore.push({ title: uiText('Đã đổi tên thư mục'), variant: 'success' });
      } else if (spec === 'POP-08' && targetTopic) {
        const title = String(payload?.name ?? targetTopic.title).trim();
        const desc = String(payload?.description ?? targetTopic.description).trim();
        if (!title) {
          toastStore.push({ title: uiText('Tên chủ đề không được để trống.'), variant: 'warning' });
          return;
        }
        await ipcCommands.updateTopicMetadata(targetTopic.id, title, desc, targetTopic.metadataRev);
        closePopup();
        await appStore.hydrateAll();
        toastStore.push({ title: uiText('Đã cập nhật thông tin chủ đề'), variant: 'success' });
      } else if (spec === 'POP-09' && targetIds.length > 0) {
        const destFolderId = String(payload?.folderId ?? '');
        if (!destFolderId) {
          toastStore.push({ title: uiText('Vui lòng chọn thư mục đích.'), variant: 'warning' });
          return;
        }
        await ipcCommands.moveTopics(targetIds, destFolderId);
        librarySelectionReset += 1;
        closePopup();
        await appStore.hydrateAll();
        toastStore.push({ title: uiText(`Đã di chuyển ${targetIds.length} chủ đề`), variant: 'success' });
      } else if (spec === 'POP-10' && targetTopic) {
        const newTitle = payload?.name ? String(payload.name).trim() : null;
        const folderId = payload?.folderId ? String(payload.folderId) : null;
        if (!newTitle) {
          toastStore.push({ title: uiText('Vui lòng nhập tên bản sao.'), variant: 'warning' });
          return;
        }
        await ipcCommands.duplicateTopic(targetTopic.id, newTitle, folderId);
        closePopup();
        await appStore.hydrateAll();
        toastStore.push({ title: uiText('Đã nhân bản chủ đề'), variant: 'success' });
      } else if (spec === 'POP-11-folder' && popupTargetFolderId) {
        await ipcCommands.deleteFolder(popupTargetFolderId);
        closePopup();
        await appStore.hydrateAll();
        toastStore.push({ title: uiText('Đã xóa thư mục'), variant: 'info' });
      } else if (spec === 'POP-11' && targetIds.length > 0) {
        if (deleteImpactLoading || !deleteImpact) {
          toastStore.push({ title: uiText('Đang tải số liệu tác động. Vui lòng chờ.'), variant: 'warning' });
          return;
        }
        try {
          await ipcCommands.deleteTopics(targetIds, deleteImpact.token);
        } catch (error) {
          if (error instanceof IpcCallError && error.code === 'STALE_IMPACT' && epoch === libraryPopupEpoch) {
            notifyError(error, uiText('Dữ liệu chủ đề vừa thay đổi; vui lòng xác nhận lại thao tác.'));
            deleteImpact = null;
            void loadDeleteImpact([...targetIds], deleteImpactEpoch);
            return;
          }
          throw error;
        }
        closePopup();
        await appStore.hydrateAll();
        toastStore.push({ title: uiText(`Đã xóa ${targetIds.length} chủ đề`), variant: 'info' });
      } else if (spec === 'POP-12' && targetTopic) {
        const sourceId = String(payload?.sourceId ?? popupTargetEntityId ?? targetTopic.sources[0]?.id ?? '');
        if (!sourceId) {
          toastStore.push({ title: uiText('Không tìm thấy tài liệu nguồn cần gỡ.'), variant: 'warning' });
          return;
        }
        await ipcCommands.detachSource(targetTopic.id, sourceId);
        closePopup();
        await appStore.refreshTopicDetail(targetTopic.id);
        toastStore.push({ title: uiText('Đã gỡ liên kết nguồn'), variant: 'info' });
      } else if (spec === 'POP-13' && targetTopic) {
        const tplId = String(payload?.templateId ?? 'S-T03');
        const found = findSlideInTopic(targetTopic, popupTargetEntityId);
        const ed = found
          ? { entityId: found.slide.id, revisionId: found.slide.revisionId, title: found.slide.title, markdown: slideMarkdownOf(found.slide.payload), keywords: slideKeywordsOf(found.slide.payload), templateId: found.slide.templateId }
          : resolveEditorSlideEntity(targetTopic);
        if (!ed.entityId) {
          toastStore.push({ title: uiText('Chưa chọn slide để đổi template.'), variant: 'warning' });
          return;
        }
        const original = tplId === ed.templateId ? await originalEditorPayload(targetTopic.id, ed.entityId, tplId, ed.revisionId) : undefined;
        if (epoch !== libraryPopupEpoch) return;
        await ipcCommands.publishContentRevision(
          ed.entityId,
          ed.title,
          buildSlidePayload(tplId, ed.title, ed.markdown, ed.keywords, original),
          ed.revisionId,
        );
        closePopup();
        await appStore.refreshTopicDetail(targetTopic.id);
        toastStore.push({ title: uiText(`Đã đổi template sang ${tplId}`), variant: 'success' });
      } else if (spec.startsWith('POP-14') && targetTopic) {
        const tplId = String(payload?.templateId ?? 'F-T01');
        const front = String(payload?.front ?? '').trim();
        const back = String(payload?.back ?? '').trim();
        const explanation = String(payload?.explanation ?? '').trim() || undefined;
        if (!front || (tplId !== 'F-T03' && !back)) {
          toastStore.push({ title: uiText('Cần nhập đầy đủ mặt trước và mặt sau cho Flashcard.'), variant: 'warning' });
          return;
        }
        const entityPayload = buildFlashcardPayload(tplId, {
          front, back, clozeBlanks: readFlashcardClozeBlanks(payload?.clozeBlanks),
          explanation, draft: Boolean(payload?.draft),
        });
        const existing = popupTargetEntityId
          ? targetTopic.flashcards.find((card) => card.id === popupTargetEntityId)
          : undefined;
        if (payload?.draft) {
          if (!existing) {
            toastStore.push({ title: uiText('Chưa thể lưu nháp cho Flashcard mới.'), variant: 'warning' });
            return;
          }
          await ipcCommands.saveContentDraft(existing.id, entityPayload, practiceRevision);
          closePopup();
          toastStore.push({ title: uiText('Đã lưu bản nháp Flashcard'), variant: 'success' });
          return;
        }
        if (existing) {
          await ipcCommands.publishContentRevision(existing.id, front || existing.frontPrompt, entityPayload, practiceRevision);
          toastStore.push({ title: uiText('Đã cập nhật Flashcard'), variant: 'success' });
        } else {
          await ipcCommands.createPracticeEntity(targetTopic.id, targetTopic.chapters[0]?.lessons[0]?.id ?? null, front, entityPayload);
          toastStore.push({ title: uiText('Đã lưu Flashcard mới'), variant: 'success' });
        }
        closePopup();
        editorRefreshSeq += 1;
        await appStore.refreshTopicDetail(targetTopic.id);
      } else if (spec.startsWith('POP-15') && targetTopic) {
        const qText = String(payload?.question ?? '').trim();
        if (!qText) {
          toastStore.push({ title: uiText('Cần nhập nội dung câu hỏi.'), variant: 'warning' });
          return;
        }
        const tplId = String(payload?.templateId ?? 'Q-T01');
        const existing = popupTargetEntityId
          ? targetTopic.questions.find((question) => question.id === popupTargetEntityId)
          : undefined;
        const originalEntity = popupEditorProjection?.entities.find((entity) => entity.id === popupTargetEntityId);
        const rawExistingBlanks = Array.isArray(originalEntity?.payload?.blanks)
          ? (originalEntity.payload.blanks as Array<{ id: string; accepted_answers?: string[] }>)
          : existing?.clozeBlanks;
        const entityPayload = buildQaPayload(tplId, {
          question: qText,
          explanation: String(payload?.explanation ?? '').trim(),
          correctBoolean: Boolean(payload?.correctBoolean),
          refAnswer: String(payload?.refAnswer ?? ''),
          clozeAnswer: String(payload?.clozeAnswer ?? ''),
          clozeAnswers: Array.isArray(payload?.clozeAccepted) ? payload.clozeAccepted.map((item) => String(item)) : undefined,
          existingBlanks: rawExistingBlanks,
          options: Array.isArray(payload?.options) ? payload.options.map((item) => String(item)) : undefined,
          correctIndex: typeof payload?.correctIndex === 'number' ? payload.correctIndex : null,
          optionIds: Array.isArray(payload?.optionIds) ? payload.optionIds.map((id) => typeof id === 'string' && id ? id : null) : undefined,
          draft: Boolean(payload?.draft),
        });
        if (payload?.draft) {
          if (!existing) {
            toastStore.push({ title: uiText('Chưa thể lưu nháp cho câu hỏi mới.'), variant: 'warning' });
            return;
          }
          await ipcCommands.saveContentDraft(existing.id, entityPayload, practiceRevision);
          closePopup();
          toastStore.push({ title: uiText('Đã lưu bản nháp câu hỏi Q&A'), variant: 'success' });
          return;
        }
        if (existing) {
          await ipcCommands.publishContentRevision(existing.id, qText || existing.question, entityPayload, practiceRevision);
          toastStore.push({ title: uiText('Đã cập nhật câu hỏi Q&A'), variant: 'success' });
        } else {
          await ipcCommands.createPracticeEntity(targetTopic.id, targetTopic.chapters[0]?.lessons[0]?.id ?? null, qText, entityPayload);
          toastStore.push({ title: uiText('Đã lưu câu hỏi Q&A mới'), variant: 'success' });
        }
        closePopup();
        editorRefreshSeq += 1;
        await appStore.refreshTopicDetail(targetTopic.id);
      } else if (spec.startsWith('POP-16') && targetTopic) {
        const tplId = String(payload?.templateId ?? 'G-T01');
        const raw = String(payload?.raw ?? '');
        const existing = popupTargetEntityId
          ? targetTopic.games?.find((game) => game.entityId === popupTargetEntityId)
          : undefined;
        const unchanged = existing && existing.templateId === tplId && gameRawFromRound(existing) === raw;
        if (!unchanged) {
          let validationError: string | null = null;
          if (tplId === 'G-T04') {
            if (!parseGameCompletionInput(raw)) validationError = GAME_COMPLETION_INPUT_ERROR;
          } else if (tplId !== 'G-T01' && tplId !== 'G-T02') {
            const validLines = raw
              .split('\n')
              .map((line) => line.split('|').map((part) => part.trim()).filter(Boolean))
              .filter((parts) => parts.length >= 2);
            if (validLines.length < 2) validationError = 'Cần tối thiểu 2 dòng phân tách bằng dấu “|”.';
          }
          if (validationError) {
            toastStore.push({ title: uiText(validationError), variant: 'warning' });
            return;
          }
        }
        const original = popupEditorProjection?.entities.find((entity) => entity.id === popupTargetEntityId);
        if (unchanged && (!original || original.template_id !== tplId)) {
          toastStore.push({ title: uiText('Không tìm thấy dữ liệu Mini Game gốc.'), variant: 'warning' });
          return;
        }
        const entityPayload = unchanged && original ? original.payload : buildGamePayload(tplId, raw);
        if (existing) {
          await ipcCommands.publishContentRevision(existing.entityId ?? '', original?.title ?? existing.roundLabel, entityPayload, practiceRevision);
          toastStore.push({ title: uiText('Đã cập nhật dữ liệu Mini Game'), variant: 'success' });
        } else {
          await ipcCommands.createPracticeEntity(
            targetTopic.id,
            targetTopic.chapters[0]?.lessons[0]?.id ?? null,
            `Mini Game ${tplId}`,
            entityPayload,
          );
          toastStore.push({ title: uiText('Đã tạo dữ liệu Mini Game'), variant: 'success' });
        }
        closePopup();
        editorRefreshSeq += 1;
        await appStore.refreshTopicDetail(targetTopic.id);
      } else if (spec === 'POP-17') {
        const editor = lessonEditorSession;
        const selection = payload?.selection as EditorSourceSelection | undefined;
        if (!editor || !isCurrentLessonEditor(editor) || targetTopic?.id !== editor.topicId || !selection) return;
        if (isTauriRuntime()) await ipcCommands.validateEditorSourceSelection(editor.topicId, selection);
        if (epoch !== libraryPopupEpoch || !isCurrentLessonEditor(editor)) return;
        const sameSelection = (ref: EditorSourceSelection) =>
          ref.source_version_id === selection.source_version_id &&
          (ref.quote ?? null) === (selection.quote ?? null) &&
          JSON.stringify(ref.locator) === JSON.stringify(selection.locator);
        if (!lessonSourceRefs.some(sameSelection)) {
          pendingEditorRefs = { editor, refs: [...unsavedEditorRefs, selection] };
        }
        closePopup();
      } else if (spec === 'POP-18' && targetTopic) {
        const sourceId = String(payload?.sourceId ?? popupTargetEntityId ?? targetTopic.sources[0]?.id ?? '') || null;
        const wantSlides = payload?.reprocSlides !== false;
        const wantPractice = payload?.reprocPractice !== false;
        const proposals = await reprocessWithPassword(
          targetTopic.id,
          sourceId,
          targetTopic.sources.find(source => source.id === sourceId)?.filename ?? 'PDF',
          wantSlides,
          wantPractice,
        );
        if (proposals === null) return;
        const keptCount = proposals.length;
        closePopup();
        await appStore.refreshTopicDetail(targetTopic.id);
        toastStore.push({
          title: uiText(keptCount > 0
            ? `Đã tạo ${keptCount} đề xuất cập nhật (xem trong Rà soát)`
            : 'Không có đề xuất phù hợp để cập nhật'),
          variant: keptCount > 0 ? 'success' : 'info',
        });
      } else if (spec === 'POP-19') {
        if (payload?.review) {
          pendingLessonDraft = null;
          closePopup();
          toastStore.push({
            title: uiText('Xem lại nội dung trước khi áp dụng'),
            description: uiText('Nội dung mới chỉ được lưu khi bạn chọn “Lưu áp dụng”.'),
            variant: 'info',
          });
          return;
        }
        const pending = pendingLessonDraft;
        if (!pending) {
          toastStore.push({ title: uiText('Không có nội dung để áp dụng.'), variant: 'warning' });
          return;
        }
        if (!await writeLessonEditor(pending.editor, pending.draft, true) || epoch !== libraryPopupEpoch) return;
        closePopup();
        lessonEditorDirty = false;
        appStore.libraryEditorLessonId = null;
        await appStore.refreshTopicDetail(pending.editor.topicId);
        toastStore.push({ title: uiText('Đã áp dụng nội dung bài học mới'), variant: 'success' });
      } else if (spec === 'POP-20') {
        if (payload?.saveDraft) {
          const pending = pendingLessonDraft;
          if (pending) {
            if (!await writeLessonEditor(pending.editor, pending.draft, false) || epoch !== libraryPopupEpoch) return;
            toastStore.push({ title: uiText('Đã lưu bản nháp bài học'), variant: 'success' });
          } else if (!await lessonEditorRef?.saveCurrentDraft() || epoch !== libraryPopupEpoch) {
            return;
          }
        }
        const nextTab = pendingTabAfterEditorLeave;
        const nextAction = pendingEditorLeaveAction;
        pendingTabAfterEditorLeave = null;
        pendingEditorLeaveAction = null;
        closePopup();
        pendingLessonDraft = null;
        lessonEditorDirty = false;
        appStore.libraryEditorLessonId = null;
        if (nextTab) {
          appStore.setTab(nextTab);
        } else if (nextAction) {
          nextAction();
        }
      } else {
        closePopup();
        toastStore.push({ title: uiText('Đã lưu thay đổi'), variant: 'success' });
      }
    } catch (err) {
      if (epoch === libraryPopupEpoch) notifyError(err, uiText('Không thể thực hiện thao tác.'));
    } finally {
      if (epoch === libraryPopupEpoch) libraryPopupSubmitting = false;
    }
  }

  async function handleFlipFlashcard() {
    if (fcWaitingOnly || fcBusy) return;
    const willFlipToBack = !fcFlipped;
    if (isTauriRuntime() && appStore.activeSession && willFlipToBack) {
      const sessionId = appStore.activeSession.id;
      const leaseId = appStore.activeSession.lease_id ?? null;
      const sessionVersion = appStore.activeSession.session_version;
      const durationBeforeReveal = appStore.activeSession.active_duration_ms;
      const item = appStore.activeSession.items[fcIndex];
      if (!item) return;
      const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
      fcBusy = true;
      try {
        const revealed = await ipcCommands.revealFlashcard(sessionId, item.id, leaseId, sessionVersion);
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId) return;
        // Retire raw idle already processed by Reveal, including the portion excluded by its cap.
        if (revealed.active_duration_ms > durationBeforeReveal) resetForegroundSegment(revealed.active_duration_ms);
        appStore.activeSession = revealed;
        fcFlipped = true;
        playSoundCue('flip');
      } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
        notifyError(err, uiText('Không thể lật thẻ.'));
      } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) fcBusy = false; }
      return;
    }
    fcFlipped = willFlipToBack;
    playSoundCue('flip');
  }

  async function handleRateFlashcard(rating: 'again' | 'hard' | 'good' | 'easy') {
    if (fcBusy) return;
    const ratingNum: 1 | 2 | 3 | 4 =
      rating === 'again' ? 1 : rating === 'hard' ? 2 : rating === 'good' ? 3 : 4;
    if (isTauriRuntime() && appStore.activeSession) {
      const sessionId = appStore.activeSession.id;
      const leaseId = appStore.activeSession.lease_id ?? null;
      const sessionVersion = appStore.activeSession.session_version;
      const item = appStore.activeSession.items[fcIndex];
      if (!item) return;
      const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
      fcBusy = true;
      try {
        const next = await ipcCommands.gradeFlashcard(sessionId, item.id, ratingNum, leaseId, sessionVersion);
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId) return;
        resetForegroundSegment(next.active_duration_ms);
        appStore.activeSession = next;
        playSoundCue(rating === 'again' ? 'wrong' : 'correct');
        if (isSessionTerminal(next.status)) {
          playSoundCue('complete');
          openSessionResult('flash');
          return;
        }
        fcIndex = Math.min(Math.max(0, next.cursor_index), Math.max(0, next.items.length - 1));
        fcFlipped = next.items[fcIndex]?.phase === 'back';
      } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
        if (err instanceof IpcCallError && (err.code === 'QUOTE_EXPIRED' || err.code === 'QUOTE_STALE_REVISION')) {
          try {
            const refreshed = await ipcCommands.revealFlashcard(sessionId, item.id, leaseId, sessionVersion);
            if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId) return;
            if (refreshed.active_duration_ms > (appStore.activeSession?.active_duration_ms ?? 0)) {
              resetForegroundSegment(refreshed.active_duration_ms);
            }
            appStore.activeSession = refreshed;
            fcFlipped = true;
            toastStore.push({ title: uiText('Khoảng ôn đã thay đổi, đã cập nhật lại lịch ôn.'), variant: 'info' });
            return;
          } catch (refreshErr) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
            notifyError(refreshErr, uiText('Không thể cập nhật lại lịch ôn.'));
            return;
          }
        }
        notifyError(err, uiText('Không thể chấm thẻ.'));
      } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) fcBusy = false; }
      return;
    }
    playSoundCue(rating === 'again' ? 'wrong' : 'correct');
    fcFlipped = false;
    fcIndex = (fcIndex + 1) % Math.max(1, activeFlashcards.length);
  }

  async function handleUndoFlashcard(): Promise<boolean> {
    if (fcBusy) return false;
    if (isTauriRuntime() && appStore.activeSession) {
      const sessionId = appStore.activeSession.id;
      const leaseId = appStore.activeSession.lease_id ?? null;
      const sessionVersion = appStore.activeSession.session_version;
      const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
      fcBusy = true;
      try {
        const prev = await ipcCommands.undoFlashcardGrade(sessionId, leaseId, sessionVersion);
        const current = appStore.activeSession;
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()
          || current?.id !== sessionId || (current.lease_id ?? null) !== leaseId
          || prev.session_version < current.session_version) return false;
        resetForegroundSegment(prev.active_duration_ms);
        appStore.activeSession = prev;
        fcIndex = Math.min(Math.max(0, prev.cursor_index), Math.max(0, prev.items.length - 1));
        fcFlipped = prev.items[fcIndex]?.phase === 'back';
        return true;
      } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return false;
        notifyError(err, uiText('Không thể hoàn tác.'));
        return false;
      } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) fcBusy = false; }
    }
    fcFlipped = false;
    fcIndex = Math.max(0, fcIndex - 1);
    return true;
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
      void startRealPracticeSession('game', id, { scopeKind: pendingGameScope ?? (activeChapter ? 'chapter' : 'topic') });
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
    if (appStore.activeSession?.scope_kind === 'global' && (m === 'flashcard' || m === 'result-session')) {
      return uiText('Ôn tập hằng ngày / Flashcard');
    }
    if (appStore.activeSession && !activeChapter && ['flashcard', 'qa', 'result-session'].includes(m)) {
      return `${activeTopic?.title ?? uiText('Chủ đề')} / ${m === 'qa' ? 'Q&A' : m === 'flashcard' ? 'Flashcard' : uiText('Kết quả')}`;
    }
    if (m === 'slide') return uiText(`Chương ${chNum} / Bài ${lesNum}`);
    if (m === 'summary') return uiText(`Chương ${chNum} / Tổng kết`);
    if (m === 'post-chapter') return uiText(`Chương ${chNum} / Ôn luyện`);
    if (m === 'flashcard') return uiText(`Chương ${chNum} / Flashcard`);
    if (m === 'qa') return uiText(`Chương ${chNum} / Q&A`);
    if (m.startsWith('game')) {
      const session = m === 'game-select' ? null : appStore.activeSession;
      const chapter = session?.mode === 'game'
        ? activeTopic?.chapters.find(candidate => candidate.id === session.chapter_id)
        : pendingGameScope === 'topic' ? undefined : activeChapter;
      return chapter
        ? uiText(`Chương ${chapter.order} / Mini Game`)
        : `${activeTopic?.title ?? uiText('Chủ đề')} / Mini Game`;
    }
    return uiText(`Chương ${chNum} / Kết quả`);
  });

  const sessionActiveKey = $derived.by(() => {
    const m = appStore.learningMode;
    if (m === 'summary') return 'summary';
    if (m === 'flashcard') return 'flashcard';
    if (m === 'qa') return 'qa';
    if (m.startsWith('game')) return 'game';
    return activeLesson?.id ?? 'none';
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
    if (isTauriRuntime() || importSubmitting || hasBlockingModalOpen(true)) return;
    if (!Array.from(e.dataTransfer?.types ?? []).includes('Files')) return;
    e.preventDefault();
    dragDepth += 1;
  }}
  ondragover={(e) => {
    if (isTauriRuntime() || importSubmitting || hasBlockingModalOpen(true)) return;
    if (!Array.from(e.dataTransfer?.types ?? []).includes('Files')) return;
    e.preventDefault();
  }}
  ondragleave={() => {
    if (isTauriRuntime()) return;
    dragDepth = Math.max(0, dragDepth - 1);
  }}
  ondragend={() => {
    dragDepth = 0;
  }}
  ondrop={(e) => {
    if (isTauriRuntime() || importSubmitting || hasBlockingModalOpen(true)) return;
    e.preventDefault();
    dragDepth = 0;
    if (Array.from(e.dataTransfer?.types ?? []).includes('Files')) importOpen = true;
  }}
>
  {#if appStore.inLearningSession && appStore.learningMode !== 'total-review' && activeTopic}
    {@const sessionProgressPercent = (() => {
      if (isTauriRuntime() && appStore.activeSession && ['flashcard', 'qa', 'game-match', 'game-order', 'game-find', 'game-complete'].includes(appStore.learningMode)) {
        const total = Math.max(1, appStore.activeSession.items.length);
        const done = appStore.activeSession.items.filter((i) => !['front', 'ready', 'self_compare', 'waiting'].includes(i.phase)).length;
        return Math.round((done / total) * 100);
      }
      if (appStore.learningMode === 'slide' && activeSlides.length > 0) {
        return Math.round(((slideIndex + 1) / activeSlides.length) * 100);
      }
      if (activeTopic.validLessons > 0) {
        return Math.round((activeTopic.completedLessons / activeTopic.validLessons) * 100);
      }
      return 0;
    })()}
    <SessionShell
      canManagePractice={Boolean((!isTauriRuntime() || appStore.activeSession) && ['flashcard', 'qa', 'game-match', 'game-order', 'game-find', 'game-complete'].includes(appStore.learningMode))}
      bind:stage={learningStage}
      topic={activeTopic}
      breadcrumb={sessionBreadcrumb}
      activeItemKey={sessionActiveKey}
      activeChapterIndex={appStore.learningChapterIndex}
      progressPercent={sessionProgressPercent}
      focusMode={appStore.learningFocusMode}
      outlineOpen={appStore.learningOutlineOpen}
      compact={appStore.layout.isCompact}
      practiceUnlocked={isTauriRuntime() ? undefined : practiceUnlocked}
      allLessonsDone={isTauriRuntime()
        ? undefined
        : Boolean(activeChapter?.lessons.every((l) => l.completed)) || appStore.learningMode !== 'slide'}
      summaryDone={isTauriRuntime()
        ? undefined
        : Boolean(activeChapter?.summaryCompleted) || practiceUnlocked}
      onBack={() => void pauseActiveSessionAndExit()}
      onToggleFocus={() => { appStore.learningFocusMode = !appStore.learningFocusMode; }}
      onToggleOutline={() => { appStore.learningOutlineOpen = !appStore.learningOutlineOpen; }}
      onSelectLesson={(lessonId, chapterId) => {
        beginNavigationIntent();
        practiceStartSeq += 1;
        void leaveActivePracticeSession(false);
        const chIdx = activeTopic.chapters.findIndex((c) => c.id === chapterId);
        if (chIdx >= 0) {
          appStore.learningChapterIndex = chIdx;
          const lIdx = activeTopic.chapters[chIdx].lessons.findIndex((l) => l.id === lessonId);
          if (lIdx >= 0) appStore.learningLessonIndex = lIdx;
        } else if (activeChapter) {
          const idx = activeChapter.lessons.findIndex((l) => l.id === lessonId);
          if (idx >= 0) appStore.learningLessonIndex = idx;
        }
        slideIndex = 0;
        appStore.startLearningMode('slide');
      }}
      onSelectSummary={(chapterId) => {
        beginNavigationIntent();
        practiceStartSeq += 1;
        void leaveActivePracticeSession(false);
        const chIdx = activeTopic.chapters.findIndex((c) => c.id === chapterId);
        if (chIdx >= 0) appStore.learningChapterIndex = chIdx;
        appStore.startLearningMode('summary');
      }}
      onSelectPractice={(kind, chapterId) => {
        const chIdx = activeTopic.chapters.findIndex((c) => c.id === chapterId);
        const targetCh = chIdx >= 0 ? activeTopic.chapters[chIdx] : activeChapter;
        const targetUnlocked = Boolean(targetCh?.practiceUnlocked) || (!isTauriRuntime() && practiceUnlocked);
        if (!targetUnlocked) {
          pendingLockedChapter = targetCh?.id ?? null;
          learningPopup = 'POP-23';
          return;
        }
        if (chIdx >= 0) appStore.learningChapterIndex = chIdx;
        const intent = beginNavigationIntent();
        const leavePromise = leaveActivePracticeSession(false, intent);
        const expectedSeq = practiceStartSeq;
        void leavePromise.then(() => {
          if (expectedSeq !== practiceStartSeq || !isCurrentNavigation(intent)) return;
          void startRealPracticeSession(kind, undefined, undefined, intent);
        });
      }}
      onMenuAction={(id) => {
        if (id === 'source') {
          if (appStore.learningMode === 'flashcard') openPracticeSource('flashcard');
          else if (appStore.learningMode === 'qa') openPracticeSource('qa');
          else if (appStore.learningMode.startsWith('game-')) openPracticeSource('game');
          else {
            const src = activeTopic.sources[0];
            appStore.openSourceDocument(src?.id ?? null, src?.filename ?? '', 1);
          }
        }
        else if (id === 'options') learningPopup = 'POP-28';
        else if (id === 'report') learningPopup = 'POP-26';
        else if (id === 'restart') learningPopup = 'POP-25';
        else if (id === 'finish') learningPopup = 'POP-24';
      }}
    >
      {#if appStore.learningMode === 'slide' || appStore.learningMode === 'summary'}
        <SlideSessionView
          bind:this={slideSession}
          mode={appStore.learningMode === 'summary' ? 'summary' : 'slide'}
          lessonKey={`${appStore.generationSeq}:${activeLesson?.id ?? ''}`}
          stage={learningStage}
          slides={activeSlides}
          summarySlide={activeChapter?.summarySlide}
          currentIndex={slideIndex}
          navOpen={appStore.slideNavOpen}
          compact={appStore.layout.isCompact}
          onIndexChange={(i) => {
            slideIndex = i;
            if (appStore.learningMode === 'summary') {
              appStore.startLearningMode('slide');
            }
          }}
          onToggleNav={(v) => { appStore.slideNavOpen = v; }}
          onComplete={async (seenSlides) => {
            const intent = beginNavigationIntent();
            const mode = appStore.learningMode;
            const lesson = activeLesson;
            const topic = activeTopic;
            const chapter = activeChapter;
            const current = () => isCurrentNavigation(intent) && appStore.activeTab === 'learning' &&
              appStore.learningTopicId === topic?.id && appStore.learningMode === mode;
            if (!topic || !chapter) return;
            if (mode === 'slide' && isTauriRuntime() && lesson) {
              try {
                await ipcCommands.completeLesson(
                  lesson.id,
                  lesson.revisionId ?? '',
                  seenSlides.map((slide) => ({ slideId: slide.id, revisionId: slide.revisionId ?? '' })),
                );
                if (!current()) return;
                const fresh = await appStore.refreshTopicDetailForNavigation(topic.id, current);
                if (!fresh || !current()) return;
                const updatedChapterIndex = fresh.chapters.findIndex(candidate => candidate.id === chapter.id);
                const updated = fresh.chapters[updatedChapterIndex];
                if (!updated?.lessons.some(candidate => candidate.id === lesson.id && candidate.completed)) {
                  throw new IpcCallError({ code: 'READ_FAILED', message_key: 'READ_FAILED', retryable: true });
                }
                const completedIndex = updated.lessons.findIndex(candidate => candidate.id === lesson.id);
                let next = updated.lessons.findIndex((candidate, index) => index > completedIndex && !candidate.completed);
                if (next < 0) next = updated.lessons.findIndex(candidate => candidate.id !== lesson.id && !candidate.completed);
                appStore.learningChapterIndex = updatedChapterIndex;
                appStore.learningLessonIndex = next >= 0 ? next : completedIndex;
                playSoundCue('complete');
                if (next >= 0) { slideIndex = 0; return; }
                appStore.startLearningMode('summary');
              } catch (error) {
                if (!current()) return;
                if (error instanceof IpcCallError && ['REVISION_CONFLICT', 'SLIDES_NOT_ALL_SEEN'].includes(error.code)) {
                  try {
                    await appStore.refreshTopicDetailForNavigation(topic.id, current);
                    await tick();
                    if (current() && activeLesson?.id === lesson.id) slideSession?.goToFirstUnread();
                  } catch (refreshError) {
                    if (current()) notifyError(refreshError, uiText('Không thể tải lại bài học.'));
                    return;
                  }
                }
                if (current()) notifyError(error, uiText('Không thể lưu tiến độ bài học.'));
              }
            } else if (mode === 'summary') {
              if (isTauriRuntime()) {
                try {
                  await ipcCommands.completeChapterSummary(chapter.id);
                  if (!current()) return;
                  const fresh = await appStore.refreshTopicDetailForNavigation(topic.id, current);
                  if (!fresh || !current()) return;
                  const index = fresh.chapters.findIndex(candidate => candidate.id === chapter.id);
                  if (!fresh.chapters[index]?.summaryCompleted) {
                    throw new IpcCallError({ code: 'READ_FAILED', message_key: 'READ_FAILED', retryable: true });
                  }
                  appStore.learningChapterIndex = index;
                } catch (error) {
                  if (current()) notifyError(error, uiText('Không thể hoàn thành tổng kết chương.'));
                  return;
                }
              }
              if (!current()) return;
              playSoundCue('complete');
              appStore.startLearningMode('post-chapter');
              if (isTauriRuntime()) void appStore.hydrateAll();
            } else if (!isTauriRuntime() && current()) {
              playSoundCue('complete');
              appStore.startLearningMode('summary');
            }
          }}
          onOpenSource={(sourceId) => {
            const src = activeTopic.sources.find(source => source.id === sourceId);
            if (src) appStore.openSourceDocument(src.id, src.filename, 1);
          }}
        />
      {:else if appStore.learningMode === 'post-chapter'}
        {@const chGames = (activeTopic.games ?? []).filter((g) => isTauriRuntime()
          ? g.practiceEligible === true && g.chapterId === activeChapter?.id
          : !activeChapter || !g.chapterId || g.chapterId === activeChapter.id)}
        {@const chQuestions = activeTopic.questions.filter((q) => q.practiceEligible === true && q.chapterId === activeChapter?.id)}
        {@const chGameTypes = new Set(chGames.map((g) => g.templateId)).size}
        {@const chapterReview = activeChapter && appStore.dashboardSnapshot?.chapter_flashcard_review?.[activeChapter.id]}
        <PostChapterReviewView
          chapterOrder={activeChapter?.order ?? appStore.learningChapterIndex + 1}
          flashcardCount={isTauriRuntime() ? (chapterReview?.eligible_count ?? 0) : (activeChapter?.flashcardCount ?? activeTopic.flashcards.length)}
          flashcardAction={isTauriRuntime() ? (chapterReview?.action ?? 'unavailable') : undefined}
          qaCount={isTauriRuntime() ? chQuestions.length : activeChapter?.qaCount ?? activeTopic.questions.length}
          gameTypeCount={chGameTypes}
          onStartFlashcard={() => void startRealPracticeSession('flashcard', undefined, { scopeKind: 'chapter', submode: 'chapter_auto' })}
          onStartQa={() => void startRealPracticeSession('qa')}
          onStartGame={() => void startRealPracticeSession('game')}
          onReplayContent={() => {
            beginNavigationIntent();
            slideIndex = 0;
            appStore.startLearningMode('slide');
          }}
          onViewResults={() => navigate(() => appStore.startLearningMode('result-progress'))}
          onNextChapter={() => {
            beginNavigationIntent();
            if (appStore.learningChapterIndex + 1 < activeTopic.chapters.length) {
              appStore.learningChapterIndex += 1;
              appStore.learningLessonIndex = 0;
              slideIndex = 0;
              appStore.startLearningMode('slide');
            } else {
              appStore.startLearningMode('total-review');
            }
          }}
        />
      {:else if appStore.learningMode === 'flashcard'}
        {@const fcItems = appStore.activeSession?.items ?? []}
        {@const fcReviewed = realSessionSummary?.gradedCount ?? 0}
        {@const fcAgain = new Set(fcItems.filter((i) => i.latest_outcome === 'again').map(i => i.entity_id)).size}
        {@const fcSkipped = realSessionSummary?.skipped ?? 0}
        <FlashcardSessionView
          cards={activeFlashcards}
          chapterLabel={sessionChapterLabel}
          currentIndex={fcIndex}
          totalCount={isTauriRuntime() ? Math.max(1, appStore.activeSession?.planned_count ?? activeFlashcards.length) : 24}
          flipped={fcFlipped}
          busy={fcBusy}
          canUndo={isTauriRuntime() ? Boolean(appStore.activeSession?.result_summary?.can_undo_last) : fcIndex > 0}
          compact={appStore.layout.isCompact}
          showIntervals={settingsStore.values['advanced.show_fsrs_intervals']}
          progressOpen={appStore.fcProgressOpen}
          isRealSession={isTauriRuntime()}
          reviewedCount={isTauriRuntime() ? fcReviewed : 8}
          againCount={isTauriRuntime() ? fcAgain : 2}
          skippedCount={isTauriRuntime() ? fcSkipped : 1}
          waitingOnly={fcWaitingOnly}
          waitingUntilLabel={fcWaitingUntilLabel}
          onFlip={() => void handleFlipFlashcard()}
          onRate={(r) => void handleRateFlashcard(r)}
          onUndo={() => void handleUndoFlashcard()}
          onSkip={async () => {
            if (fcBusy) return;
            if (isTauriRuntime() && appStore.activeSession) {
              const sessionId = appStore.activeSession.id;
              const item = appStore.activeSession.items[fcIndex];
              if (item) {
                const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
                fcBusy = true;
                try {
                  const next = await ipcCommands.skipSessionItem(
                    sessionId,
                    item.id,
                    appStore.activeSession.lease_id ?? null,
                    appStore.activeSession.session_version,
                  );
                  if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId) return;
                  resetForegroundSegment(next.active_duration_ms);
                  appStore.activeSession = next;
                  if (isSessionTerminal(next.status)) {
                    openSessionResult('flash');
                    return;
                  }
                  fcIndex = Math.min(Math.max(0, next.cursor_index), Math.max(0, next.items.length - 1));
                  fcFlipped = next.items[fcIndex]?.phase === 'back';
                  return;
                } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
                  notifyError(err, uiText('Không thể bỏ qua thẻ.'));
                  return;
                } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) fcBusy = false; }
              }
            }
            fcFlipped = false;
            fcIndex = (fcIndex + 1) % Math.max(1, activeFlashcards.length);
          }}
          onOpenSource={() => openPracticeSource('flashcard')}
          onPause={() => { learningPopup = 'POP-24'; }}
          onFinish={async () => {
            if (fcBusy) return;
            if (isTauriRuntime() && appStore.activeSession) {
              if (!await confirmSessionExit('finish-now', false)) return;
            }
            playSoundCue('complete');
            openSessionResult('flash');
          }}
          onToggleProgress={(v) => { appStore.fcProgressOpen = v; }}
        />
      {:else if appStore.learningMode === 'qa'}
        <QaSessionView
          questions={activeQuestions}
          chapterLabel={sessionChapterLabel}
          currentIndex={qaIndex}
          totalCount={Math.max(1, activeQuestions.length)}
          phase={qaPhase}
          compact={appStore.layout.isCompact}
          navOpen={appStore.qaNavOpen}
          busy={qaBusy}
          navStatuses={qaNavStatuses}
          selectedOptionId={qaSelectedOpt}
          selectedBoolean={qaBoolean}
          freeText={qaFreeText}
          clozeAnswers={qaClozeAnswers}
          selfRating={qaSelfRating}
          onSelectOption={(id) => { qaSelectedOpt = id; }}
          onSelectBoolean={(val) => { qaBoolean = val; }}
          onFreeTextChange={(val) => { qaFreeText = val; }}
          onClozeChange={(blankId, val) => { qaClozeAnswers = { ...qaClozeAnswers, [blankId]: val }; }}
          onCheck={async () => {
            if (qaBusy) return;
            const q = activeQuestions[qaIndex % Math.max(1, activeQuestions.length)];
            if (!q) return;
            if (isTauriRuntime() && appStore.activeSession) {
              const sessionId = appStore.activeSession.id;
              const item = appStore.activeSession.items[qaIndex];
              if (item) {
                let answerPayload: Record<string, unknown> = {};
                if (q.templateId === 'Q-T01') answerPayload = { option_id: qaSelectedOpt };
                else if (q.templateId === 'Q-T02') answerPayload = { value: qaBoolean };
                else if (q.templateId === 'Q-T03') answerPayload = { text: qaFreeText };
                else {
                  const blanks: Record<string, string> = {};
                  for (const blank of q.clozeBlanks ?? []) {
                    blanks[blank.id] = qaClozeAnswers[blank.id] ?? '';
                  }
                  answerPayload = { blanks };
                }
                const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
                qaBusy = true;
                try {
                  const snap = await ipcCommands.submitQaAnswer(
                    sessionId,
                    item.id,
                    answerPayload,
                    appStore.activeSession.lease_id ?? null,
                    appStore.activeSession.session_version,
                  );
                  if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId || appStore.activeSession?.items[qaIndex]?.id !== item.id) return;
                  resetForegroundSegment(snap.active_duration_ms);
                  qaAnswerCache.set(qaAnswerKey(snap, item.id), answerPayload);
                  appStore.activeSession = snap;
                  syncQaItemState(qaIndex);
                  const phase = String(qaPhase);
                  playSoundCue(phase === 'self-compare' ? 'flip' : phase === 'after-correct' ? 'correct' : 'wrong');
                  return;
                } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
                  notifyError(err, uiText('Không thể kiểm tra câu trả lời.'));
                  return;
                } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) qaBusy = false; }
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
            if (qaBusy || qaSelfRating || (isTauriRuntime() && appStore.activeSession?.items[qaIndex]?.phase !== 'self_compare')) return;
            const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
            qaBusy = true;
            const generation = appStore.generationSeq;
            const ratingSession = appStore.activeSession?.id;
            try {
            const prevRating = qaSelfRating;
            qaSelfRating = level;
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[qaIndex];
              if (item) {
                const backendLevel =
                  level === 'correct' ? 'self_correct' : level === 'partial' ? 'self_partial' : 'self_wrong';
                const sessionId = appStore.activeSession.id;
                try {
                  const snap = await ipcCommands.submitSelfAssessment(
                    sessionId,
                    item.id,
                    backendLevel,
                    appStore.activeSession.lease_id ?? null,
                    appStore.activeSession.session_version,
                  );
                  if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId || appStore.activeSession?.items[qaIndex]?.id !== item.id) return;
                  appStore.activeSession = snap;
                  resetForegroundSegment();
                } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
                  if (appStore.generationSeq !== generation || appStore.activeSession?.id !== ratingSession) return;
                  qaSelfRating = prevRating;
                  notifyError(err, uiText('Không thể lưu tự đánh giá.'));
                }
              }
            }
            } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) qaBusy = false; }
          }}
          onPrev={() => {
            if (qaBusy) return;
            navigateQaItem(qaIndex - 1);
          }}
          onSkip={async () => {
            if (qaBusy) return;
            if (isTauriRuntime() && appStore.activeSession) {
              const sessionId = appStore.activeSession.id;
              const item = appStore.activeSession.items[qaIndex];
              if (item) {
                const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
                qaBusy = true;
                try {
                  const next = await ipcCommands.skipSessionItem(
                    sessionId,
                    item.id,
                    appStore.activeSession.lease_id ?? null,
                    appStore.activeSession.session_version,
                  );
                  if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId) return;
                  resetForegroundSegment(next.active_duration_ms);
                  appStore.activeSession = next;
                  if (isSessionTerminal(next.status)) {
                    openSessionResult('qa');
                    return;
                  }
                  syncQaItemState(Math.min(Math.max(0, next.cursor_index), Math.max(0, next.items.length - 1)));
                  return;
                } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
                  notifyError(err, uiText('Không thể bỏ qua câu hỏi.'));
                  return;
                } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) qaBusy = false; }
              }
            }
            navigateQaItem((qaIndex + 1) % Math.max(1, activeQuestions.length));
          }}
          onNext={async () => {
            if (isTauriRuntime() && appStore.activeSession) {
              const items = appStore.activeSession.items;
              const isUnresolved = (p: string) => p === 'front' || p === 'ready' || p === 'self_compare';
              const nextAfter = items.findIndex((it, i) => i > qaIndex && isUnresolved(it.phase));
              const nextAny = nextAfter >= 0 ? nextAfter : items.findIndex((it) => isUnresolved(it.phase));
              if (nextAny >= 0 && nextAny !== qaIndex) {
                navigateQaItem(nextAny);
                return;
              }
              if (nextAny === qaIndex && items[qaIndex]?.phase === 'self_compare') {
                toastStore.push({ title: uiText('Hãy chọn mức tự đánh giá trước khi tiếp tục.'), variant: 'warning' });
                return;
              }
              if (qaIndex < items.length - 1 && nextAny < 0 && !isSessionTerminal(appStore.activeSession.status)) {
                navigateQaItem(qaIndex + 1);
                return;
              }
              if (nextAny < 0 || isSessionTerminal(appStore.activeSession.status)) {
                if (qaBusy) return;
                if (!await confirmSessionExit('finish-now', false)) return;
                playSoundCue('complete');
                openSessionResult('qa');
                return;
              }
              return;
            }
            if (qaIndex >= activeQuestions.length - 1) {
              playSoundCue('complete');
              openSessionResult('qa');
            } else {
              navigateQaItem(qaIndex + 1);
            }
          }}
          onJumpTo={(idx) => {
            if (qaBusy) return;
            navigateQaItem(idx);
          }}
          onToggleNav={(v) => { appStore.qaNavOpen = v; }}
          onOpenSource={() => openPracticeSource('qa')}
          onBackToRoadmap={() => void pauseActiveSessionAndExit()}
        />
      {:else if appStore.learningMode === 'game-select'}
        <GameSessionView
          view="select"
          showFourGames={true}
          chapterLabel={sessionChapterLabel}
          compact={appStore.layout.isCompact}
          gameCounts={isTauriRuntime()
            ? (() => {
                const chapterGames = (activeTopic.games ?? []).filter(
                  (g) => g.practiceEligible !== false && (pendingGameScope !== 'chapter' || g.chapterId === activeChapter?.id),
                );
                return {
                  'G-T01': chapterGames.filter((g) => g.templateId === 'G-T01').length,
                  'G-T02': chapterGames.filter((g) => g.templateId === 'G-T02').length,
                  'G-T03': chapterGames.filter((g) => g.templateId === 'G-T03').length,
                  'G-T04': chapterGames.filter((g) => g.templateId === 'G-T04').length,
                };
              })()
            : undefined}
          onSelectGame={startGame}
        />
      {:else if appStore.learningMode.startsWith('game-')}
        <GameSessionView
          view="play"
          visualMode={appStore.activeSession?.items[gameRoundIndex]?.phase === 'resolved' ? 'after' : 'before'}
          chapterLabel={sessionChapterLabel}
          roundData={activeGameRound ?? undefined}
          roundKey={isTauriRuntime()
            ? (appStore.activeSession?.items[gameRoundIndex]?.id ?? `${activeGameId}-${gameRoundIndex}`)
            : `${activeGameId}-${gameRoundIndex}`}
          compact={appStore.layout.isCompact}
          roundIndex={gameRoundIndex}
          totalRounds={isTauriRuntime() ? Math.max(1, appStore.activeSession?.items.length ?? 1) : 1}
          onSubmitAction={async (action) => {
            if (gameBusy) return null;
            if (isTauriRuntime() && appStore.activeSession) {
              const sessionId = appStore.activeSession.id;
              const item = appStore.activeSession.items[gameRoundIndex];
              if (item) {
                const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
                gameBusy = true;
                try {
                  const snap = await ipcCommands.submitGameAction(
                    sessionId,
                    item.id,
                    action,
                    appStore.activeSession.lease_id ?? null,
                    appStore.activeSession.session_version,
                  );
                  if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId) return null;
                  resetForegroundSegment(snap.active_duration_ms);
                  appStore.activeSession = snap;
                  const updated = snap.items.find((x) => x.id === item.id);
                  const resolved = updated?.phase === 'resolved';
                  const pairCorrect = typeof updated?.public_payload.last_correct === 'boolean' ? updated.public_payload.last_correct : resolved;
                  playSoundCue(pairCorrect ? 'correct' : 'wrong');
                  return pairCorrect;
                } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return null;
                  notifyError(err, uiText('Không thể lưu kết quả vòng chơi.'));
                  return null;
                } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) gameBusy = false; }
              }
            }
            return undefined;
          }}
          onAssist={async () => {
            if (isTauriRuntime() && appStore.activeSession) {
              const item = appStore.activeSession.items[gameRoundIndex];
              if (item) {
                try {
                  const marked = await ipcCommands.markItemAssisted(
                    appStore.activeSession.id,
                    item.id,
                    appStore.activeSession.lease_id ?? null,
                    appStore.activeSession.session_version,
                  );
                  if (marked) item.assisted = true;
                } catch {
                  // non-fatal
                }
              }
            }
          }}
          onSkip={async () => {
            if (gameBusy) return;
            if (isTauriRuntime() && appStore.activeSession) {
              const sessionId = appStore.activeSession.id;
              const item = appStore.activeSession.items[gameRoundIndex];
              if (item) {
                const operationSeq = practiceStartSeq; const operationGeneration = getDatabaseGenerationId();
                gameBusy = true;
                try {
                  const next = await ipcCommands.skipSessionItem(
                    sessionId,
                    item.id,
                    appStore.activeSession.lease_id ?? null,
                    appStore.activeSession.session_version,
                  );
                  if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId() || appStore.activeSession?.id !== sessionId) return;
                  resetForegroundSegment(next.active_duration_ms);
                  appStore.activeSession = next;
                  if (isSessionTerminal(next.status)) {
                    playSoundCue('complete');
                    openSessionResult('game');
                    return;
                  }
                  gameRoundIndex = Math.min(Math.max(0, next.cursor_index), Math.max(0, next.items.length - 1));
                  return;
                } catch (err) {
        if (operationSeq !== practiceStartSeq || operationGeneration !== getDatabaseGenerationId()) return;
                  notifyError(err, uiText('Không thể bỏ qua vòng chơi.'));
                  return;
                } finally { if (operationSeq === practiceStartSeq && operationGeneration === getDatabaseGenerationId()) gameBusy = false; }
              }
              const nextAfter = appStore.activeSession.items.findIndex((item,index) => index > gameRoundIndex && ['ready','front','feedback'].includes(item.phase));
              const nextRound = nextAfter >= 0 ? nextAfter : appStore.activeSession.items.findIndex(item => ['ready','front','feedback'].includes(item.phase));
              if (nextRound >= 0) { gameRoundIndex = nextRound; return; }
            }
            playSoundCue('complete');
            openSessionResult('game');
          }}
          onPause={() => { learningPopup = 'POP-24'; }}
          onFinish={async () => {
            if (gameBusy) return;
            if (isTauriRuntime() && appStore.activeSession) {
              if (!await confirmSessionExit('finish-now', false)) return;
            }
            playSoundCue('complete');
            openSessionResult('game');
          }}
          onNextRound={async () => {
            if (gameBusy) return;
            playSoundCue('game');
            if (isTauriRuntime() && appStore.activeSession) {
              if (isSessionTerminal(appStore.activeSession.status)) {
                playSoundCue('complete');
                openSessionResult('game');
                return;
              }
              const nextAfter = appStore.activeSession.items.findIndex((item,index) => index > gameRoundIndex && ['ready','front','feedback'].includes(item.phase));
              const nextRound = nextAfter >= 0 ? nextAfter : appStore.activeSession.items.findIndex(item => ['ready','front','feedback'].includes(item.phase));
              if (nextRound >= 0) { gameRoundIndex = nextRound; return; }
              if (!await confirmSessionExit('finish-now', false)) return;
            }
            openSessionResult('game');
          }}
        />
      {:else if appStore.learningMode === 'result-session'}
        <ResultAndTotalViews
          view="result-session"
          variant={resultVariant}
          isPartial={resultIsPartial}
          topic={activeTopic}
          chapterIndex={appStore.learningChapterIndex}
          sessionSummary={realSessionSummary}
          detailOpen={appStore.resultDetailOpen}
          {needsPracticeFilter}
          onPrimaryAction={() => {
            const session = appStore.activeSession;
            const scopeKind = session?.scope_kind === 'retry' ? (session.chapter_id ? 'chapter' : 'topic') : session?.scope_kind;
            const target = { topicId: session?.topic_id, chapterId: session?.chapter_id };
            if (resultVariant === 'flash') {
              const submode = scopeKind === 'chapter' && session?.submode === 'scheduled'
                ? 'chapter_auto'
                : session?.submode;
              void startRealPracticeSession('flashcard', undefined, { ...target, scopeKind, submode });
            } else if (resultVariant === 'game') {
              void startRealPracticeSession('game', activeGameId, { ...target, scopeKind });
            } else if (!isTauriRuntime() || (session && (realSessionSummary?.wrong ?? 0) > 0)) {
              void startRealPracticeSession('qa', session?.game_type ?? undefined, {
                ...target, scopeKind: 'retry', retrySourceSessionId: session?.id,
              });
            }
          }}
          onSecondaryAction={() => {
            if (resultIsPartial) {
              navigate(() => appStore.exitLearningSession());
            } else if (resultVariant === 'game') {
              const session = appStore.activeSession;
              const scopeKind = session?.scope_kind === 'retry' ? (session.chapter_id ? 'chapter' : 'topic') : session?.scope_kind;
              void startRealPracticeSession('game', undefined, { scopeKind, topicId: session?.topic_id, chapterId: session?.chapter_id });
            } else if (resultVariant === 'flash') {
              needsPracticeFilter = true;
              appStore.resultDetailOpen = true;
            } else {
              newQaFromResult = true;
              learningPopup = 'POP-28';
            }
          }}
          onUndoLastCard={async () => {
            const intent = beginNavigationIntent();
            const ok = await handleUndoFlashcard();
            if (ok && isCurrentNavigation(intent)) {
              fcFlipped = true;
              appStore.startLearningMode('flashcard');
            }
          }}
          onToggleDetail={(v) => { needsPracticeFilter = false; appStore.resultDetailOpen = v; }}
          onBackToLearning={() => navigate(() => appStore.exitLearningSession())}
        />
      {:else if appStore.learningMode === 'result-progress'}
        <ResultAndTotalViews
          view="result-progress"
          variant="slide"
          topic={activeTopic}
          chapterIndex={appStore.learningChapterIndex}
          detailOpen={appStore.resultDetailOpen}
          onPrimaryAction={() => {
            appStore.resultDetailOpen = false;
            if (activeTopic.questions.length > 0) void startRealPracticeSession('qa');
            else if (activeTopic.flashcards.length > 0) void startRealPracticeSession('flashcard');
            else appStore.startLearningMode('slide');
          }}
          onSecondaryAction={() => navigate(() => appStore.startLearningMode('slide'))}
          onNextChapter={() => {
            beginNavigationIntent();
            if (appStore.learningChapterIndex + 1 < activeTopic.chapters.length) {
              appStore.learningChapterIndex += 1;
              appStore.learningLessonIndex = 0;
              slideIndex = 0;
              appStore.startLearningMode('slide');
            } else {
              appStore.startLearningMode('total-review');
            }
          }}
          onToggleDetail={(v) => { appStore.resultDetailOpen = v; }}
          onBackToLearning={() => navigate(() => appStore.exitLearningSession())}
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
      onSelectTab={(tab) => requestTabSwitch(tab)}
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
            importDefaultTarget = 'auto';
            stagedImportFiles = isTauriRuntime() ? [] : undefined;
            importOpen = true;
          }}
        >
          {getMessages(settingsStore.values['appearance.locale']).common.importDocs.replace(/^\+\s*/, '')}
        </Button>
      {/snippet}

      {#if appStore.activeTab === 'dashboard'}
        <DashboardPage
          topics={appStore.topics}
          layout={appStore.layout}
          snapshot={appStore.dashboardSnapshot}
          variant={appStore.hydrateError && appStore.topics.length === 0 ? 'error' : isTauriRuntime() && !appStore.hydrated ? 'loading' : 'default'}
          dueCount={isTauriRuntime() ? (appStore.dashboardSnapshot?.due_count ?? 0) : 24}
          dueTopicCount={isTauriRuntime() ? (appStore.dashboardSnapshot?.due_topic_count ?? 0) : 3}
          onRetry={() => void retryBootstrap()}
          onImport={() => {
            importDefaultTarget = 'auto';
            stagedImportFiles = isTauriRuntime() ? [] : undefined;
            importOpen = true;
          }}
          onContinueStudy={async (topicId, kind) => {
            const intent = beginNavigationIntent();
            if (kind === 'OpenLibrary') {
              appStore.setTab('library');
              return;
            }
            if (kind === 'PickTopic') {
              topicPickerFromDashboard = true;
              topicPickerOpen = true;
              return;
            }
            if (kind === 'ImportFirst') {
              importDefaultTarget = 'auto';
              stagedImportFiles = isTauriRuntime() ? [] : undefined;
              importOpen = true;
              return;
            }
            let target = appStore.topics.find((t) => t.id === topicId);
            if (target?.catalogueOnly) {
              try {
                target = await appStore.refreshTopicDetailForNavigation(topicId, () => isCurrentNavigation(intent)) ?? undefined;
              } catch (error) {
                if (isCurrentNavigation(intent)) notifyError(error, uiText('Không thể đọc dữ liệu lúc này. Vui lòng thử lại.'));
                return;
              }
              if (!target || !isCurrentNavigation(intent)) return;
            }
            const resume = appStore.dashboardSnapshot?.resume;

            if (kind === 'TotalReview') {
              if (target) appStore.learningTopicId = target.id;
              appStore.startLearningMode('total-review', target?.id);
              return;
            }

            if (kind === 'FinishSummary') {
              if (!target) return;
              appStore.learningTopicId = target.id;
              const chIdx = Math.max(
                0,
                target.chapters.findIndex((c) => !c.summaryCompleted),
              );
              const chapter = target.chapters[chIdx] ?? target.chapters[target.chapters.length - 1];
              if (!chapter) return;
              appStore.learningChapterIndex = chIdx;
              appStore.learningLessonIndex = Math.max(0, chapter.lessons.length - 1);
              appStore.startLearningMode('summary', target.id);
              return;
            }

            if (kind === 'StartPractice') {
              if (resume?.action === 'resume_session' && resume.session_id) {
                if (target) appStore.learningTopicId = target.id;
                const mode = resume.mode ?? 'flashcard';
                if (mode === 'qa') {
                  void startRealPracticeSession('qa', undefined, {
                    scopeKind: 'topic',
                    submode: 'practice',
                    resumeSessionId: resume.session_id,
                  });
                } else if (mode === 'game') {
                  void startRealPracticeSession('game', undefined, {
                    scopeKind: 'topic',
                    submode: 'practice',
                    resumeSessionId: resume.session_id,
                  });
                } else {
                  void startRealPracticeSession('flashcard', undefined, {
                    scopeKind: 'topic',
                    submode: 'scheduled',
                    resumeSessionId: resume.session_id,
                  });
                }
                return;
              }
              if (target) {
                appStore.learningTopicId = target.id;
                const mode = resume?.mode;
                if (mode === 'qa') {
                  void startRealPracticeSession('qa', undefined, { scopeKind: 'topic' });
                } else if (mode === 'game') {
                  void startRealPracticeSession('game', undefined, { scopeKind: 'topic' });
                } else {
                  void startRealPracticeSession('flashcard', undefined, { scopeKind: 'topic', submode: 'scheduled' });
                }
                return;
              }
            }

            startSmartContinue(target);
          }}
          onStartReview={(actionId) => {
            const daily = appStore.dashboardSnapshot?.daily_review;
            const action = daily?.action;
            const submode =
              action === 'start_new' || action === 'resume_new'
                ? 'new'
                : action === 'start_extra' || action === 'resume_extra'
                  ? 'extra'
                  : 'due';
            if (actionId === 'DSH-08') {
              void startRealPracticeSession('flashcard', undefined, {
                scopeKind: 'global',
                submode: 'new',
                resumeSessionId: action === 'resume_new' ? (daily?.session_id ?? null) : null,
              });
              return;
            }
            if (actionId === 'DSH-05' && daily?.session_id) {
              void startRealPracticeSession('flashcard', undefined, {
                scopeKind: 'global',
                submode,
                resumeSessionId: daily.session_id,
              });
              return;
            }
            void startRealPracticeSession('flashcard', undefined, {
              scopeKind: 'global',
              submode,
              resumeSessionId: daily?.session_id ?? null,
            });
          }}
          onOpenTopic={(topicId) => navigate(() => appStore.openTopicDetail(topicId))}
          onViewLibrary={() => navigate(() => appStore.setTab('library'))}
        />
      {:else if appStore.activeTab === 'library'}
        {#if appStore.hydrateError && appStore.topics.length === 0}
          <StateView
            variant="error"
            description={appStore.hydrateError}
            onPrimary={() => void retryBootstrap()}
          />
        {:else if lessonEditorSession && isCurrentLessonEditor(lessonEditorSession) && !appStore.selectedTopic?.catalogueOnly}
          {@const edTarget = lessonEditorSession}
          {@const published = resolveEditorSlideEntity(appStore.selectedTopic, edTarget.entityId)}
          <LessonEditorPage
            bind:this={lessonEditorRef}
            bind:toolbar={lessonEditorToolbar}
            entityId={edTarget.entityId}
            templateId={edTarget.templateId as SlideTemplateId}
            revisionId={edTarget.revisionId ?? null}
            layout={appStore.layout}
            chapterLabel={edTarget.chapterLabel}
            initialTitle={String(editorDraftPayload?.title ?? edTarget.title)}
            initialMarkdown={editorDraftSlide ? slideMarkdownOf(editorDraftSlide) : edTarget.markdown}
            publishedMarkdown={published.entityId ? published.markdown : edTarget.markdown}
            publishedTitle={published.entityId ? published.title : edTarget.title}
            initialKeywords={editorDraftPayload ? slideKeywordsOf(editorDraftPayload) : edTarget.keywords}
            draftKey={editorDraftKey}
            sourceRefs={lessonSourceRefs}
            sourceDocuments={appStore.selectedTopic?.sources}
            sourceRefsDirty={unsavedEditorRefs.length > 0}
            sourceVersionId={appStore.selectedTopic?.sources[0]?.id ?? null}
            sourceFilename={appStore.selectedTopic?.sources[0]?.filename ?? ''}
            onDirtyChange={(dirty) => { lessonEditorDirty = dirty; }}
            onBack={(dirty, draft) => {
              if (dirty && isTauriRuntime()) {
                popupTargetTopic = appStore.selectedTopic;
                pendingLessonDraft = draft ? { editor: edTarget, draft } : null;
                libraryPopup = 'POP-20';
              } else {
                lessonEditorDirty = false;
                pendingLessonDraft = null;
                appStore.libraryEditorLessonId = null;
              }
            }}
            onSaveDraft={async (draft) => {
              if (isTauriRuntime()) {
                try {
                  if (!await writeLessonEditor(edTarget, draft, false)) return false;
                } catch (error) {
                  if (isCurrentLessonEditor(edTarget)) notifyError(error, uiText('Không thể lưu bản nháp.'));
                  return false;
                }
              }
              toastStore.push({ title: uiText('Đã lưu bản nháp bài học'), variant: 'success' });
              return true;
            }}
            onApply={(draft) => {
              popupTargetTopic = appStore.selectedTopic;
              pendingLessonDraft = { editor: edTarget, draft };
              libraryPopup = 'POP-19';
            }}
            onOpenSourceRef={() => {
              popupTargetTopic = appStore.selectedTopic;
              libraryPopup = 'POP-17';
            }}
            onOpenExternal={async () => {
              const srcId = appStore.selectedTopic?.sources[0]?.id;
              if (isTauriRuntime() && srcId) {
                try {
                  await ipcCommands.openSourceExternal(srcId);
                } catch (err) {
                  notifyError(err, uiText('Không thể mở tài liệu ngoài ứng dụng.'));
                }
              } else {
                toastStore.push({ title: uiText('Mở tài liệu gốc ngoài ứng dụng (UI preview)'), variant: 'info' });
              }
            }}
            onCompareVersion={() => {
              const hasIssues = Boolean(
                appStore.selectedTopic?.issues.some((i) => i.targetEntityId === edTarget.entityId),
              );
              if (hasIssues) {
                appStore.reviewPanelOpen = true;
                return true;
              }
              return false;
            }}
          />
        {:else if appStore.selectedTopic?.catalogueOnly}
          {#if appStore.selectedTopicDetailFailed}
            <StateView
              variant="error"
              secondaryLabel={uiText('← Quay lại')}
              onPrimary={appStore.loadSelectedTopicDetail}
              onSecondary={() => navigate(() => appStore.backToLibraryList())}
            />
          {:else}
            <StateView variant="loading" />
          {/if}
        {:else if appStore.selectedTopic}
          <TopicDetailPage
            topic={editorTopic ?? appStore.selectedTopic}
            selectedEntityId={searchSelection?.topicId === appStore.selectedTopicId ? searchSelection.entityId : null}
            selectedEntityLabel={searchSelection?.label ?? ''}
            activeSubTab={appStore.librarySubTab}
            advancedMode={appStore.libraryAdvancedMode}
            onBack={() => navigate(() => appStore.backToLibraryList())}
            onSelectSubTab={(tab) => navigate(() => { appStore.librarySubTab = tab; })}
            onToggleAdvanced={() => { appStore.libraryAdvancedMode = !appStore.libraryAdvancedMode; }}
            onStartStudy={(lessonId) => {
              beginNavigationIntent();
              const target = appStore.selectedTopic;
              if (lessonId && target) {
                const chIdx = target.chapters.findIndex((c) => c.lessons.some((l) => l.id === lessonId));
                if (chIdx >= 0) {
                  const lesIdx = target.chapters[chIdx].lessons.findIndex((l) => l.id === lessonId);
                  appStore.learningTopicId = target.id;
                  appStore.learningChapterIndex = chIdx;
                  appStore.learningLessonIndex = Math.max(0, lesIdx);
                  slideIndex = 0;
                  appStore.startLearningMode('slide', target.id);
                  return;
                }
              }
              startSmartContinue(target);
            }}
            onStartPractice={(kind, gameType) => {
              const target = appStore.selectedTopic;
              if (!target) return;
              if (kind === 'slide') {
                startSmartContinue(target);
                return;
              }
              appStore.learningTopicId = target.id;
              appStore.learningChapterIndex = 0;
              appStore.learningLessonIndex = 0;
              void startRealPracticeSession(kind, gameType, {
                scopeKind: 'topic',
              });
            }}
            onAddDocument={() => {
              importDefaultTarget = appStore.selectedTopic ? `existing:${appStore.selectedTopic.id}` : 'auto';
              stagedImportFiles = isTauriRuntime() ? [] : undefined;
              importOpen = true;
            }}
            onOpenSourceViewer={(srcId) => {
              beginNavigationIntent();
              const src = appStore.selectedTopic?.sources.find((s) => s.id === srcId) ?? appStore.selectedTopic?.sources[0];
              appStore.openSourceDocument(src?.id ?? null, src?.filename ?? '', 1);
            }}
            onOpenExternalSource={async (srcId) => {
              if (isTauriRuntime()) {
                try {
                  await ipcCommands.openSourceExternal(srcId);
                } catch (err) {
                  notifyError(err, uiText('Không thể mở tài liệu ngoài ứng dụng.'));
                }
              } else {
                toastStore.push({ title: uiText('Mở tài liệu gốc ngoài ứng dụng (UI preview)'), variant: 'info' });
              }
            }}
            onExportOriginalSource={async (srcId) => {
              const src = appStore.selectedTopic?.sources.find((s) => s.id === srcId) ?? appStore.selectedTopic?.sources[0];
              if (!src) return;
              if (!isTauriRuntime()) {
                toastStore.push({ title: uiText(`Đã xuất bản gốc ${src.filename} (UI preview)`), variant: 'info' });
                return;
              }
              const dest = await openNativeSavePicker(src.filename, 'Xuất bản gốc tài liệu');
              if (!dest) return;
              try {
                await ipcCommands.exportSourceOriginal(src.id, dest);
                toastStore.push({ title: uiText(`Đã xuất bản gốc “${src.filename}”`), variant: 'success' });
              } catch (err) {
                notifyError(err, uiText('Không thể xuất bản gốc tài liệu.'));
              }
            }}
            onOpenReviewPanel={() => { appStore.reviewPanelOpen = true; }}
            onOpenLessonEditor={(lessonId) => navigate(() => { appStore.libraryEditorLessonId = lessonId; })}
            onOpenPopup={mapTopicDetailPopup}
            onAddSlide={(lessonId) => void startAddSlide(lessonId)}
            onEditSlide={startEditSlide}
          />
        {:else}
          <LibraryListPage
            selectionReset={librarySelectionReset}
            topics={appStore.topics}
            folders={appStore.folders}
            layout={appStore.layout}
            onOpenTopic={(id) => navigate(() => appStore.openTopicDetail(id))}
            onQuickAction={(topic) => {
              const intent = beginNavigationIntent();
              if (topic.readiness === 'processing') {
                if (isTauriRuntime()) {
                  void tasksStore.hydrateFromBackend(true).then(() => {
                    if (!isCurrentNavigation(intent)) return;
                    if (tasksStore.jobs.length > 0) tasksStore.openPanel();
                    else appStore.openTopicDetail(topic.id);
                  });
                } else {
                  if (tasksStore.jobs.length === 0) {
                    tasksStore.setJobs([{
                      id: `task-${topic.id}`,
                      filename: topic.sources[0]?.filename ?? topic.title,
                      stageLabel: 'Đang tách cấu trúc chương/bài',
                      status: 'running',
                      progressPercent: 45,
                      topicId: topic.id,
                    }]);
                  }
                  tasksStore.openPanel();
                }
              } else if (topic.readiness === 'no_lessons') {
                appStore.openTopicDetail(topic.id);
              } else if (topic.readiness === 'needs_review') {
                appStore.openTopicDetail(topic.id);
                appStore.reviewPanelOpen = true;
              } else {
                startSmartContinue(topic);
              }
            }}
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
              const first = appStore.topics.find((t) => selectedIds.includes(t.id)) ?? null;
              if (action === 'move') libraryPopup = 'POP-09';
              else if (action === 'delete') openDeleteTopicsPopup(selectedIds, first);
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
            onBackToLearning={() => navigate(() => appStore.exitLearningSession())}
            topic={activeTopic}
            onStartPractice={(kind) => void startRealPracticeSession(kind)}
          />
        {:else if activeTopic}
          <LearningHomePage
            topic={activeTopic}
            activeChapterIndex={appStore.learningChapterIndex}
            compact={appStore.layout.isCompact}
            dueCount={isTauriRuntime() ? (appStore.dashboardSnapshot?.due_count ?? activeTopic.flashcards.length) : 24}
            dueTopicCount={isTauriRuntime() ? (appStore.dashboardSnapshot?.due_topic_count ?? 0) : 3}
            onChangeTopic={() => navigate(() => { topicPickerOpen = true; })}
            onContinueLearning={() => startSmartContinue()}
            onStartDueReview={() => void startRealPracticeSession('flashcard', undefined, { scopeKind: 'global', submode: 'due' })}
            onOpenChapter={(chId) => {
              beginNavigationIntent();
              const idx = activeTopic.chapters.findIndex((c) => c.id === chId);
              if (idx >= 0) appStore.learningChapterIndex = idx;
              appStore.learningLessonIndex = 0;
              slideIndex = 0;
              appStore.startLearningMode('slide');
            }}
            onOpenProgress={() => navigate(() => appStore.startLearningMode('result-progress'))}
            onOpenTotalReview={() => navigate(() => appStore.startLearningMode('total-review'))}
          />
        {:else}
          <DashboardPage
            topics={[]}
            variant={appStore.hydrateError ? 'error' : isTauriRuntime() && !appStore.hydrated ? 'loading' : 'default'}
            errorDescription={appStore.hydrateError ?? undefined}
            onRetry={() => void retryBootstrap()}
            layout={appStore.layout}
            onImport={() => {
              importDefaultTarget = 'auto';
              stagedImportFiles = isTauriRuntime() ? [] : undefined;
              importOpen = true;
            }}
            onContinueStudy={() => {}}
            onStartReview={() => {}}
            onOpenTopic={() => {}}
            onViewLibrary={() => navigate(() => appStore.setTab('library'))}
          />
        {/if}
      {/if}
    </AppShell>
  {/if}

  {#if appStore.sourceViewerOpen}
    <div class="overlay-drawer">
      <SourceViewer
        handlesGlobalFind
        refreshKey={sourceRefreshSeq}
        sourceVersionId={appStore.activeSourceVersionId}
        filename={appStore.activeSourceFilename}
        page={appStore.activeSourcePage}
        onContentReady={sourceAssistance ? approveDisplayedSource : undefined}
        onSourceUnavailable={reviewSourceOrigin ? restoreReviewAfterMissingSource : undefined}
        closeDisabled={sourceApprovalBusy}
        onOpenExternal={(!isTauriRuntime() || appStore.activeSourceVersionId) ? async () => {
          if (isTauriRuntime() && appStore.activeSourceVersionId) {
            try {
              await ipcCommands.openSourceExternal(appStore.activeSourceVersionId);
            } catch (err) {
              notifyError(err, uiText('Không thể mở tài liệu ngoài ứng dụng.'));
            }
          } else {
            toastStore.push({ title: uiText('Mở tài liệu gốc ngoài ứng dụng (UI preview)'), variant: 'info' });
          }
        } : undefined}
        onOpenLibrary={() => {
          if (sourceApprovalBusy) return;
          closeSourceViewer();
          requestTabSwitch('library');
        }}
        onClose={closeSourceViewer}
      />
    </div>
  {/if}

  {#if appStore.activeTab === 'library' && appStore.reviewPanelOpen && appStore.selectedTopic && !appStore.selectedTopic.catalogueOnly}
    <div
      class="overlay-backdrop"
      role="presentation"
      onclick={() => { appStore.reviewPanelOpen = false; }}
    >
      <div
        class="overlay-drawer overlay-drawer--panel"
        role="presentation"
        onclick={(e) => e.stopPropagation()}
      >
        <ReviewIssuesPanel
          issues={appStore.selectedTopic.issues}
          onOpenEditor={async (issue) => {
            if (issue.kind === 'source') {
              const context = issue.sourceContext;
              const topic = appStore.selectedTopic;
              const source = topic?.sources.find((s) => s.id === context?.sourceVersionId);
              if (!context || !topic || !source || source.format !== context.format || source.status === 'missing'
                || !Number.isSafeInteger(context.page) || context.page < 1
                || (source.pageCount !== undefined && context.page > source.pageCount)) {
                toastStore.push({ title: uiText('Nguồn không khả dụng'), variant: 'error' });
                return;
              }
              if (isTauriRuntime() && context.format === 'docx' && context.locator) {
                const intent = beginNavigationIntent();
                try {
                  await ipcCommands.validateEditorSourceSelection(topic.id, {
                    source_version_id: source.id, locator: context.locator,
                  });
                } catch {
                  if (isCurrentNavigation(intent) && appStore.selectedTopicId === topic.id && appStore.reviewPanelOpen) {
                    toastStore.push({ title: uiText('Nguồn không khả dụng'), variant: 'error' });
                  }
                  return;
                }
                if (!isCurrentNavigation(intent) || appStore.selectedTopicId !== topic.id || !appStore.reviewPanelOpen) return;
              }
              reviewSourceOrigin = { topicId: topic.id, sourceId: source.id };
              appStore.openSourceDocument(source.id, source.filename, context.page);
              appStore.reviewPanelOpen = false;
              return;
            }
            appStore.reviewPanelOpen = false;
            const entityId = issue?.targetEntityId ?? null;
            if (issue?.kind === 'flashcard' || issue?.kind === 'qa' || issue?.kind === 'game') {
              const targetPop = issue.kind === 'flashcard' ? 'POP-14' : issue.kind === 'qa' ? 'POP-15' : 'POP-16';
              const topicId = appStore.selectedTopic?.id;
              if (isTauriRuntime() && topicId) {
                appStore.libraryAdvancedMode = true;
                if (!activeEditorProjection || (entityId && !activeEditorProjection.entities.some((e) => e.id === entityId))) {
                  try {
                    const gen = appStore.generationSeq;
                    const proj = await ipcCommands.getTopicDetail(topicId, { forEditor: true });
                    if (appStore.selectedTopicId !== topicId || appStore.generationSeq !== gen) return;
                    editorSnapshot = { generation: gen, projection: proj };
                  } catch (err) {
                    notifyError(err, uiText('Không thể tải nội dung biên tập.'));
                    return;
                  }
                }
              }
              popupTargetTopic = appStore.selectedTopic;
              mapTopicDetailPopup(targetPop, entityId);
            } else {
              const topic = appStore.selectedTopic;
              if (!entityId || !resolveEditorSlideEntity(topic, entityId).entityId) {
                toastStore.push({ title: uiText('Không tìm thấy nội dung cần sửa.'), variant: 'error' });
                return;
              }
              appStore.libraryEditorLessonId = entityId;
            }
          }}
          onDismissProposal={isTauriRuntime() ? async (issue) => {
            const topicId = appStore.selectedTopicId;
            const generation = getDatabaseGenerationId();
            const current = () => generation === getDatabaseGenerationId() && topicId === appStore.selectedTopicId;
            if (!topicId || issue.kind !== 'proposal') return;
            try {
              await ipcCommands.resolveReviewIssue(issue.id, 'dismiss');
              if (!current()) return;
              await appStore.refreshTopicDetailForNavigation(topicId, current);
              if (current()) toastStore.push({ title: uiText('Đã bỏ đề xuất'), variant: 'success' });
            } catch (error) {
              if (current()) notifyError(error, uiText('Không thể bỏ đề xuất.'));
            }
          } : undefined}
          onResolveIssue={isTauriRuntime() ? async (issue, action) => {
            const topicId = appStore.selectedTopicId;
            const generation = getDatabaseGenerationId();
            const current = () => generation === getDatabaseGenerationId() && topicId === appStore.selectedTopicId;
            if (!topicId || issue.kind === 'proposal') return;
            try {
              await ipcCommands.resolveReviewIssue(issue.id, action);
              if (!current()) return;
              await appStore.refreshTopicDetailForNavigation(topicId, current);
              if (current()) {
                toastStore.push({ title: uiText(action === 'resolve' ? 'Đã đánh dấu đã xử lý' : 'Đã bỏ qua mục cần kiểm tra'), variant: 'success' });
              }
            } catch (error) {
              if (current()) notifyError(error, uiText('Không thể cập nhật mục cần kiểm tra.'));
            }
          } : undefined}
          onApplySelected={async (selection) => {
            const topic = appStore.selectedTopic;
            const topicId = topic?.id;
            const selectedIds = selection.filter(id => topic?.issues.some(
              issue => issue.id === id && issue.kind === 'proposal',
            ));
            if (!selectedIds.length) return;
            appStore.reviewPanelOpen = false;
            if (isTauriRuntime() && topicId) {
              const editor = lessonEditorSession;
              const generation = getDatabaseGenerationId();
              const canRebase = () => editor && isCurrentLessonEditor(editor) && !lessonEditorDirty &&
                !lessonEditorWrites.has(lessonEditorWriteKey(editor)) &&
                !dispatchedLessonEditorWrites.has(lessonEditorWriteKey(editor));
              const rebaseCleanEditor = canRebase();
              let appliedToEditor = false;
              let applied = 0;
              const failures: string[] = [];
              for (const id of selectedIds) {
                try {
                  if (await ipcCommands.resolveReviewIssue(id, 'apply')) {
                    applied += 1;
                    if (editor && topic.issues.some(issue => issue.id === id && issue.targetEntityId === editor.entityId)) {
                      appliedToEditor = true;
                    }
                  }
                } catch (err) {
                  const code = err instanceof IpcCallError ? err.code : '';
                  const message = err instanceof Error ? err.message : String(err);
                  failures.push(code ? `${code}: ${message}` : message);
                }
              }
              const refreshed = await appStore.refreshTopicDetail(topicId);
              if (generation !== getDatabaseGenerationId() || appStore.selectedTopicId !== topicId) return;
              let rebased = false;
              if (editor && appliedToEditor && rebaseCleanEditor && canRebase() && refreshed) {
                const target = resolveEditorSlideEntity(refreshed, editor.entityId);
                if (target.entityId === editor.entityId && target.revisionId && target.revisionId !== editor.revisionId) {
                  lessonEditorSession = { ...editor, ...target };
                  rebased = true;
                }
              }
              if (failures.length > 0) {
                toastStore.push({
                  title: uiText(`Đã áp dụng ${applied}/${selectedIds.length} đề xuất`),
                  description: failures[0],
                  variant: 'warning',
                });
              } else if (appliedToEditor && !rebased && !refreshed) {
                // The editor keeps its previous revision, so the revision check blocks a stale save.
                toastStore.push({
                  title: uiText('Đã áp dụng đề xuất nhưng chưa tải lại được nội dung bài học. Hãy thử lại.'),
                  variant: 'warning',
                });
              } else {
                toastStore.push({ title: uiText(`Đã áp dụng ${applied} đề xuất`), variant: 'success' });
              }
            } else {
              toastStore.push({ title: uiText('Đã áp dụng đề xuất đã chọn (UI preview)'), variant: 'success' });
            }
          }}
          onClose={() => { appStore.reviewPanelOpen = false; }}
        />
      </div>
    </div>
  {/if}

  {#if appStore.folderManagerOpen}
    <div
      class="overlay-backdrop"
      role="presentation"
      onclick={() => { appStore.folderManagerOpen = false; }}
    >
      <div
        class="overlay-drawer overlay-drawer--panel"
        role="presentation"
        onclick={(e) => e.stopPropagation()}
      >
        <FolderManagerPanel
          folders={appStore.folders}
          onAddFolder={() => { libraryPopup = 'POP-06-folder'; }}
          onRenameFolder={(folder) => {
            popupTargetFolderId = folder.id;
            popupFolderMetadataRev = folder.metadataRev;
            libraryPopup = 'POP-08-folder';
          }}
          onDeleteFolder={(folder) => {
            popupTargetFolderId = folder.id;
            libraryPopup = 'POP-11-folder';
          }}
          onClose={() => { appStore.folderManagerOpen = false; }}
        />
      </div>
    </div>
  {/if}

  {#if searchOpen}
    <GlobalSearch
      topics={appStore.topics}
      onSelect={(row) => {
        searchOpen = false;
        guardEditorLeave(() => { void openSearchResult(row); });
      }}
      onClose={() => { searchOpen = false; }}
    />
  {/if}

  {#if importOpen}
    {#key importEpoch}
    {@const modalEpoch = importEpoch}
    <SmartImportModal
      onBusyChange={(busy) => { if (modalEpoch === importEpoch) importSubmitting = busy; }}
      folders={appStore.folders}
      topics={appStore.topics}
      defaultTarget={importDefaultTarget}
      initialFiles={stagedImportFiles}
      onAddFiles={() => void pickAndStageImportPaths()}
      onRemoveFile={(fileId) => {
        stagedImportFiles = (stagedImportFiles ?? []).filter((f) => f.id !== fileId);
        if (isTauriRuntime()) {
          void ipcCommands.releaseImportHandles([fileId]).catch(() => {});
        }
      }}
      onOpenAiSettings={() => {
        if (importSubmitting) return;
        const toRelease = (stagedImportFiles ?? []).map((f) => f.id);
        stagedImportFiles = undefined;
        importDefaultTarget = 'auto';
        importEpoch += 1; importSubmitting = false; importOpen = false;
        if (isTauriRuntime() && toRelease.length > 0) {
          void ipcCommands.releaseImportHandles(toRelease).catch(() => {});
        }
        void openSettings('ai');
      }}
      onSubmit={async (files, target, folderId) => {
        const epoch = importEpoch;
        const generation = getDatabaseGenerationId();
        if (isTauriRuntime()) {
          const validIds = files.filter((f) => !f.error).map((f) => f.id);
          const errorIds = files.filter((f) => Boolean(f.error)).map((f) => f.id);
          if (validIds.length === 0) return;
          const targetMode: 'separate' | 'existing' | 'group' = target.startsWith('existing:')
            ? 'existing'
            : target === 'group'
              ? 'group'
              : 'separate';
          const targetTopicId = target.startsWith('existing:') ? target.slice('existing:'.length) : null;
          try {
            const res = await ipcCommands.startImport({
              handle_ids: validIds,
              target_mode: targetMode,
              target_folder_id: folderId,
              target_topic_id: targetTopicId,
              group_title: targetMode === 'group' ? 'Chủ đề gộp mới' : null,
            });
            if (epoch !== importEpoch || generation !== getDatabaseGenerationId()) {
              void ipcCommands.releaseImportHandles([...validIds, ...errorIds]).catch(() => {});
              return;
            }
            importDefaultTarget = 'auto';
            importEpoch += 1; importSubmitting = false; importOpen = false;
            stagedImportFiles = [];
            const allHandles = [...validIds, ...errorIds];
            if (allHandles.length > 0) {
              void ipcCommands.releaseImportHandles(allHandles).catch(() => {});
            }
            await tasksStore.hydrateFromBackend(true);
            if (res.job_ids.length > 0) {
              toastStore.push({ title: uiText(`Đang nhập ${res.job_ids.length} tài liệu…`), variant: 'info' });
            }
            if (res.rejected_rows.length > 0) {
              const firstRej = res.rejected_rows[0];
              toastStore.push({
                title: uiText(`${res.rejected_rows.length} tệp bị từ chối khi nhập`),
                description: firstRej ? `${firstRej[0]}: ${firstRej[1]}` : undefined,
                variant: 'warning',
              });
            }
          } catch (err) {
            if (epoch === importEpoch && generation === getDatabaseGenerationId()) notifyError(err, uiText('Không thể bắt đầu nhập tài liệu.'));
          }
          return;
        }
        importDefaultTarget = 'auto';
        importEpoch += 1; importSubmitting = false; importOpen = false;
        tasksStore.setJobs(
          files.map((f, idx) => ({
            id: `job-${Date.now()}-${idx}`,
            filename: f.name,
            stageLabel: idx === 0 ? 'Đang tách cấu trúc chương/bài' : 'Đang chờ trong hàng đợi',
            status: idx === 0 ? 'running' : 'queued',
            progressPercent: idx === 0 ? 42 : null,
          })),
        );
        toastStore.push({ title: uiText(`Đã đưa ${files.length} tài liệu vào hàng đợi (UI preview)`), variant: 'info' });
      }}
      onClose={() => {
        if (importSubmitting) return;
        releaseAndClearStagedImports();
        importDefaultTarget = 'auto';
        importEpoch += 1; importSubmitting = false; importOpen = false;
      }}
    />
    {/key}
  {/if}

  <DropOverlay
    visible={draggingOver}
    contentInset={!appStore.layout.isCompact && !appStore.inLearningSession}
    sidebarCollapsed={appStore.layout.sidebarMode === 'collapsed'}
  />

  <TopicPickerPanel
    open={topicPickerOpen}
    topics={appStore.topics}
    selectedTopicId={appStore.learningTopicId}
    onSelect={async (id) => {
      const intent = beginNavigationIntent();
      const fromDashboard = topicPickerFromDashboard;
      if (appStore.topics.some(topic => topic.id === id && topic.catalogueOnly)) {
        try {
          if (!await appStore.refreshTopicDetailForNavigation(id, () => isCurrentNavigation(intent))) return;
        } catch (error) {
          if (isCurrentNavigation(intent)) notifyError(error, uiText('Không thể đọc dữ liệu lúc này. Vui lòng thử lại.'));
          return;
        }
      }
      topicPickerFromDashboard = false;
      appStore.learningTopicId = id;
      appStore.learningChapterIndex = 0;
      appStore.learningLessonIndex = 0;
      slideIndex = 0;
      if (fromDashboard || appStore.activeTab === 'dashboard') {
        const picked = appStore.topics.find((t) => t.id === id);
        if (picked && picked.validLessons > 0) {
          startSmartContinue(picked);
        } else {
          appStore.setTab('learning');
        }
      }
    }}
    onClose={() => {
      topicPickerOpen = false;
      topicPickerFromDashboard = false;
    }}
  />

  {#if libraryPopup}
    <LibraryPopups
      spec={libraryPopup}
      folders={appStore.folders}
      targetTopic={popupTargetTopic ?? appStore.selectedTopic}
      targetFolder={appStore.folders.find((f) => f.id === popupTargetFolderId) ?? null}
      targetSourceId={popupTargetEntityId}
      bulkCount={bulkTargetTopicIds.length}
      deleteImpactCounts={deleteImpact?.counts ?? null}
      deleteImpactLoading={deleteImpactLoading}
      deleteImpactError={deleteImpactError}
      submitting={libraryPopupSubmitting}
      initialValues={popupDraftValues ?? popupInitialValues}
      onClose={() => {
        if (libraryPopupSubmitting) return;
        libraryPopup = null;
        pendingTabAfterEditorLeave = null;
        pendingEditorLeaveAction = null;
        clearLibraryPopupTargets();
      }}
      onConfirm={(payload) => void handleLibraryPopupConfirm(payload)}
    />
  {/if}

  {#if activeImportPrompt}
    <ImportDialogs
      kind={activeImportPrompt.kind}
      jobId={activeImportPrompt.job.id}
      filename={activeImportPrompt.job.filename}
      existingTopicTitle={activeImportPrompt.job.detailLabel ?? uiText('Chủ đề đã tồn tại')}
      onClose={() => {
        dismissedImportPromptIds = {
          ...dismissedImportPromptIds,
          [activeImportPrompt.job.id]: true,
        };
      }}
      onAction={async (action, payload) => {
        const prompt = activeImportPrompt;
        if (!prompt || !isTauriRuntime()) return;
        const { job, kind } = prompt;
        try {
          if (kind === 'POP-03') {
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
              await ipcCommands.submitPdfPassword(job.id, null, true);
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
          if (kind !== 'POP-03' && action === 'unlock') {
            wrongPasswordJobId = job.id;
          }
          notifyError(err, uiText('Không thể xử lý hộp thoại nhập tài liệu.'));
        }
      }}
    />
  {/if}

  <LearningPopups
    spec={learningPopup}
    busy={learningPopupBusy}
    pendingAction={pendingFinish?.action ?? (pendingReport ? 'retry-report' : null)}
    reportLocked={Boolean(pendingReport)}
    chapterLabel={popupChapter?.title ?? activeTopic?.title ?? uiText('Chủ đề')}
    lockedTopicLevel={learningPopup === 'POP-23' && !pendingLockedChapter}
    scopeOptions={startScopeOptions}
    topicTitle={activeTopic?.title ?? 'AI & Prompt'}
    lessonChecklist={popupChapter
      ? [
          ...popupChapter.lessons.map((l) => ({ title: l.title, done: l.completed })),
          ...(popupChapter.summaryEntityId || (!isTauriRuntime() && popupChapter.lessons.length)
            ? [{ title: uiText('Tổng kết chương'), done: popupChapter.summaryCompleted }] : []),
        ]
      : isTauriRuntime() && learningPopup === 'POP-23' ? [] : undefined}
    processedCount={appStore.activeSession
      ? appStore.activeSession.items.filter((i) => !['front', 'ready', 'self_compare', 'waiting'].includes(i.phase)).length
      : 0}
    totalCount={appStore.activeSession?.items.length ?? 0}
    contextLabel={`${sessionChapterLabel} · ${practiceCaption}`}
    sessionMode={popupPracticeMode}
    onReport={(payload) => {
      lastReportPayload = payload;
    }}
    onStartOptions={(opts) => {
      const session = appStore.activeSession;
      const sc = startScopeOptions === undefined
        ? (opts.scope === 'learned' ? 'topic' : opts.scope === 'wrong' ? 'retry' : 'chapter')
        : opts.scope;
      if (startScopeOptions && !startScopeOptions.some(scope => scope.value === sc)) return;
      const maxCount = opts.count === '5' ? 5 : opts.count === '20' ? 20 : 10;
      const mode = popupPracticeMode;
      const templateFilter = mode === 'qa'
        ? ({ mcq: 'Q-T01', tf: 'Q-T02', free: 'Q-T03', cloze: 'Q-T04' }[opts.type] as string | undefined)
        : mode === 'game' ? activeGameId : undefined;
      const chapterId = sc === 'chapter' ? activeChapter?.id : sc === 'retry' ? session?.chapter_id : null;
      if (isTauriRuntime() && sc !== 'global') {
        const candidates = mode === 'qa' ? activeTopic?.questions : mode === 'game' ? activeTopic?.games : activeTopic?.flashcards;
        const retryIds = sc === 'retry' ? new Set(session?.items.filter(item => mode === 'game'
          ? item.first_outcome === 'wrong'
          : ['wrong', 'self_wrong'].includes(item.latest_outcome ?? '')).map(item => item.entity_id)) : null;
        const eligible = candidates?.some(item => item.practiceEligible === true &&
          (!chapterId || item.chapterId === chapterId) && (!templateFilter || item.templateId === templateFilter) &&
          (!retryIds || retryIds.has('id' in item ? item.id : item.entityId ?? '')));
        if (!eligible) {
          toastStore.push({ title: uiText('Không còn nội dung phù hợp'), variant: 'warning' });
          return;
        }
      }
      learningPopup = null;
      newQaFromResult = false;
      void startRealPracticeSession(mode, templateFilter, {
        scopeKind: sc,
        topicId: session?.topic_id,
        chapterId,
        retrySourceSessionId: sc === 'retry' ? session?.id : undefined,
        maxCount,
        forceNew: true,
        submode: mode === 'flashcard' ? session?.submode : undefined,
      });
    }}
    onClose={() => {
      if (learningPopupBusy || pendingFinish || pendingReport) return;
      learningPopup = null; pendingLockedChapter = null; newQaFromResult = false;
    }}
    onConfirm={async (action) => {
      if (learningPopupBusy) return;
      const current = learningPopup;
      if (isTauriRuntime() && (current === 'POP-24' || action === 'roadmap')) { await confirmSessionExit(action ?? 'save-resume'); return; }
      if (current === 'POP-26' && pendingReport) { await sendPendingReport(); return; }
      // Capture pre-modal study segment BEFORE unblocking the overlay timer (H-09)
      const pendingSegmentMs =
        action === 'finish-now' || action === 'save-resume' || action === 'roadmap'
          ? consumeForegroundSegmentMs()
          : 0;
      if (current !== 'POP-26') learningPopup = null;
      if (current === 'POP-25' && action === 'restart') {
        const snapshot = appStore.activeSession;
        const prevScope = snapshot?.scope_kind === 'retry' ? (snapshot.chapter_id ? 'chapter' : 'topic') : snapshot?.scope_kind;
        const prevSubmode = snapshot?.submode;
        const target = { topicId: snapshot?.topic_id, chapterId: snapshot?.chapter_id };
        if (appStore.learningMode === 'flashcard') {
          void startRealPracticeSession('flashcard', undefined, {
            ...target, scopeKind: prevScope,
            submode: prevSubmode,
            forceNew: true,
          });
        } else if (appStore.learningMode === 'qa') {
          void startRealPracticeSession('qa', undefined, {
            ...target, scopeKind: prevScope,
            forceNew: true,
          });
        } else if (appStore.learningMode.startsWith('game-')) {
          void startRealPracticeSession('game', activeGameId, {
            ...target, scopeKind: prevScope,
            forceNew: true,
          });
        } else {
          slideIndex = 0;
          appStore.startLearningMode('slide');
        }
        return;
      }
      if (current === 'POP-26' && isTauriRuntime() && activeTopic) {
        const mode=appStore.learningMode;
        const practice=mode === 'flashcard' || mode === 'qa' || mode.startsWith('game-');
        if ((mode==='flashcard'&&fcBusy)||(mode==='qa'&&qaBusy)||(mode.startsWith('game-')&&gameBusy)) return;
        const session=practice ? appStore.activeSession : null;
        const index=mode==='qa'?qaIndex:mode.startsWith('game-')?gameRoundIndex:fcIndex;
        const item=session?.items[index];
        const entityId=item?.entity_id ?? (mode==='slide'?activeSlides[slideIndex]?.id:mode==='summary'?activeChapter?.summaryEntityId:undefined);
        const generation=getDatabaseGenerationId();
        if (!entityId || !generation || (practice && (!session || !item || !session.lease_id || item.phase==='invalidated' || item.public_payload?.unavailable_reason))) {
          toastStore.push({title:uiText('Chưa tải được nội dung cần báo lỗi. Vui lòng mở lại nội dung.'),variant:'warning'});return;
        }
        const rp=lastReportPayload;
        lastReportPayload=null;
        const base=foregroundDurationBaseMs;
        const segment=session ? consumeForegroundSegmentMs() : 0;
        pendingReport={requestId:generateRequestId(),generation,sessionId:session?.id ?? null,practiceSeq:practiceStartSeq,mode,
          segmentMs:segment,durationBaseMs:base,needsRefresh:false,sourceRevisionId:item?.revision_id ?? null,sourcePhase:item?.phase ?? null,refreshRequestId:null,
          args:{entityId,reasonCode:rp?.reason || 'user_reported',note:rp?.note || 'Người dùng báo lỗi nội dung trong phiên học.',
            sessionId:session?.id ?? null,itemId:item?.id ?? null,skipCurrent:rp?.skipCurrent ?? (action==='skip-and-report'),
            ...(session ? {timeContext:{activeSegmentMs:segment,durationBaseMs:base,leaseId:session.lease_id!,expectedSessionVersion:session.session_version}} : {})},
          resume:session ? {scopeKind:session.scope_kind,topicId:session.topic_id,chapterId:session.chapter_id,mode:session.mode,
            submode:session.submode,gameType:session.game_type,resumeSessionId:session.id} : null};
        await sendPendingReport();return;
      }
      if (action === 'finish-now') {
        if (!appStore.activeSession && isTauriRuntime()) return;
        const curMode = appStore.activeSession?.mode ?? appStore.learningMode;
        if (isTauriRuntime() && appStore.activeSession) {
          const sessionId = appStore.activeSession.id;
          try {
            const snap = await ipcCommands.finishOrPauseSession(
              sessionId,
              true,
              pendingSegmentMs,
              appStore.activeSession.lease_id ?? null,
              appStore.activeSession.session_version,
            );
            if (appStore.activeSession?.id !== sessionId) return;
            appStore.activeSession = snap;
          } catch (err) {
            notifyError(err, uiText('Không thể kết thúc phiên học.'));
            return;
          }
        }
        openSessionResult(
          curMode === 'flashcard'
            ? 'flash'
            : curMode === 'game' || String(curMode).startsWith('game-')
              ? 'game'
              : 'qa',
          true,
        );
      } else if (action === 'save-resume' || action === 'roadmap') {
        if (isTauriRuntime() && appStore.activeSession) {
          const sessionId = appStore.activeSession.id;
          try {
            const snap = await ipcCommands.finishOrPauseSession(
              sessionId,
              false,
              pendingSegmentMs,
              appStore.activeSession.lease_id ?? null,
              appStore.activeSession.session_version,
            );
            if (appStore.activeSession?.id !== sessionId) return;
            appStore.activeSession = snap;
          } catch {
            // non-fatal
          }
        }
        appStore.exitLearningSession();
      } else if (action === 'continue') {
        const lockedChapterId = pendingLockedChapter;
        pendingLockedChapter = null;
        const topicId = activeTopic?.id;
        const findStudyTarget = () => {
          if (!activeTopic || activeTopic.id !== topicId) return null;
          const chapters = activeTopic.chapters.flatMap((chapter, index) => {
            const lessonIndex = chapter.lessons.findIndex(lesson => !lesson.completed && lesson.slides.length > 0);
            const canOpenSummary = chapter.summaryEntityId && !chapter.summaryCompleted
              && chapter.lessons.every(lesson => lesson.completed);
            return lessonIndex >= 0 || canOpenSummary ? [{ chapterId: chapter.id, index, lessonIndex }] : [];
          });
          return chapters.find(chapter => chapter.chapterId === lockedChapterId) ?? chapters[0] ?? null;
        };
        const unavailable = () => toastStore.push({ title: uiText('Không còn nội dung phù hợp'), variant: 'warning' });
        if (!findStudyTarget()) { unavailable(); return; }
        const intent = beginNavigationIntent();
        if (!pauseMayContinue(await pauseActiveSessionIfOpen()) || !isCurrentNavigation(intent)) return;
        const target = findStudyTarget();
        if (!target) { unavailable(); return; }
        appStore.learningChapterIndex = target.index;
        appStore.learningLessonIndex = Math.max(target.lessonIndex, 0);
        slideIndex = 0;
        appStore.startLearningMode(target.lessonIndex >= 0 ? 'slide' : 'summary');
      }
    }}
  />

  {#if appStore.fallbackSettingsOpen && !isTauriRuntime()}
    <ModalDialog
      title={getMessages(settingsStore.values['appearance.locale']).settings.title}
      width={860}
      popId="POP-40"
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
    onResolveWaiting={(id) => {
      const next = { ...dismissedImportPromptIds };
      delete next[id];
      dismissedImportPromptIds = next;
    }}
    onDismissCompleted={() => tasksStore.dismissCompleted()}
    onRetryJob={(job) => tasksStore.retryJob(job.id, job.jobVersion)}
    onOpenTopic={(topicId) => {
      guardEditorLeave(() => {
        if (appStore.inLearningSession) void leaveActivePracticeSession(true);
        appStore.openTopicDetail(topicId);
      });
    }}
    onOpenDetails={(job) => {
      if (job.status === 'waiting_duplicate' || job.status === 'waiting_password') {
        const next = { ...dismissedImportPromptIds };
        delete next[job.id];
        dismissedImportPromptIds = next;
        return;
      }
      if (job.topicId) {
        const tid = job.topicId;
        const st = job.status;
        guardEditorLeave(() => {
          if (appStore.inLearningSession) void leaveActivePracticeSession(true);
          appStore.openTopicDetail(tid);
          if (st === 'partial' || st === 'error') {
            appStore.reviewPanelOpen = true;
          }
        });
        return;
      }
      if (isTauriRuntime()) void tasksStore.hydrateFromBackend(true);
      toastStore.push({
        title: job.filename,
        description: job.detailLabel || job.stageLabel,
        variant: job.status === 'error' ? 'error' : 'info',
      });
    }}
  />


{#if reprocessPassword}
  <ImportDialogs kind={reprocessPassword.wrong ? 'POP-04-wrong' : 'POP-04'} filename={reprocessPassword.filename}
    onAction={(action, payload) => { reprocessPassword?.answer(action === 'unlock' ? String(payload?.password ?? '') : null); }}
    onClose={() => reprocessPassword?.answer(null)} />
{/if}

  <ToastHost avoidRegion={lessonEditorToolbar} />
</div>

<style>
  .app-root {
    width: 100%;
    height: 100vh;
    position: relative;
    overflow: hidden;
  }

  .overlay-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.22);
    z-index: 59;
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

  .overlay-drawer--panel {
    width: auto;
    max-width: 92vw;
    background: transparent;
    border: none;
    box-shadow: none;
    display: flex;
  }

  .overlay-drawer--panel > :global(.k-panel) {
    height: 100%;
    border-radius: 0;
  }
</style>
