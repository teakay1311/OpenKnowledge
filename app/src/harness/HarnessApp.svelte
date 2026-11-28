<script lang="ts">
  import { onMount } from 'svelte';
  import { computeLayoutMetrics } from '../lib/stores/layout';
  import {
    FIXTURE_FLASHCARDS,
    FIXTURE_FOLDERS,
    FIXTURE_GAMES,
    FIXTURE_QA_ITEMS,
    FIXTURE_TASKS_ACTIVE,
    FIXTURE_TOPICS,
    TEMPLATE_SLIDE_SAMPLES,
  } from '../lib/fixtures/app.fixture';
  import type { SlideTemplateId } from '../lib/types/domain';

  import AppShell from '../components/common/AppShell.svelte';
  import Button from '../components/primitives/Button.svelte';
  import ComponentStatesPreview from '../components/primitives/ComponentStatesPreview.svelte';
  import GlobalSearch from '../components/common/GlobalSearch.svelte';
  import SmartImportModal from '../components/common/SmartImportModal.svelte';
  import DropOverlay from '../components/common/DropOverlay.svelte';
  import TaskPanel from '../components/common/TaskPanel.svelte';
  import ImportDialogs, { type ImportDialogKind } from '../components/common/ImportDialogs.svelte';
  import StateView, { type CommonStateVariant } from '../components/common/StateView.svelte';
  import DashboardPage, { type DashboardVariant } from '../components/dashboard/DashboardPage.svelte';

  import LibraryListPage from '../components/library/LibraryListPage.svelte';
  import FolderManagerPanel from '../components/library/FolderManagerPanel.svelte';
  import TopicDetailPage from '../components/library/TopicDetailPage.svelte';
  import SourceViewer from '../components/library/SourceViewer.svelte';
  import LessonEditorPage, { type EditorCompactPane } from '../components/library/LessonEditorPage.svelte';
  import ReviewIssuesPanel from '../components/library/ReviewIssuesPanel.svelte';
  import LibraryPopups, { type LibraryPopupSpec } from '../components/library/LibraryPopups.svelte';

  import LearningHomePage from '../components/learning/LearningHomePage.svelte';
  import TopicPickerPanel from '../components/learning/TopicPickerPanel.svelte';
  import SessionShell from '../components/learning/SessionShell.svelte';
  import SlideSessionView from '../components/learning/SlideSessionView.svelte';
  import PostChapterReviewView from '../components/learning/PostChapterReviewView.svelte';
  import FlashcardSessionView from '../components/learning/FlashcardSessionView.svelte';
  import QaSessionView from '../components/learning/QaSessionView.svelte';
  import GameSessionView from '../components/learning/GameSessionView.svelte';
  import ResultAndTotalViews, { type ResultSessionVariant } from '../components/learning/ResultAndTotalViews.svelte';
  import LearningPopups, { type LearningPopupSpec } from '../components/learning/LearningPopups.svelte';

  import SlideTemplateRenderer from '../components/templates/SlideTemplateRenderer.svelte';
  import FlashcardTemplateRenderer from '../components/templates/FlashcardTemplateRenderer.svelte';
  import QaTemplateRenderer, { type QaPhaseState } from '../components/templates/QaTemplateRenderer.svelte';
  import GameTemplateRenderer, { type GameVisualMode } from '../components/templates/GameTemplateRenderer.svelte';

  import SettingsShell from '../components/settings/SettingsShell.svelte';
  import GeneralSection, { type GeneralAccordionKey } from '../components/settings/GeneralSection.svelte';
  import AiOfflineSection, { type AiPanelScenario } from '../components/settings/AiOfflineSection.svelte';
  import DataSection from '../components/settings/DataSection.svelte';
  import SettingsPopups, { type SettingsPopupSpec } from '../components/settings/SettingsPopups.svelte';
  import NativeSchematicCard from './NativeSchematicCard.svelte';

  const noop = () => {};

  const initParams = new URLSearchParams(typeof window !== 'undefined' ? window.location.search : '');
  let id = $state(initParams.get('id') ?? 'UI-001');
  let stateName = $state(initParams.get('state') ?? 'default');
  let theme = $state<'light' | 'dark'>(initParams.get('theme') === 'dark' ? 'dark' : 'light');
  let vpW = $state(Number(initParams.get('w') ?? '1280'));
  let vpH = $state(Number(initParams.get('h') ?? '800'));

  function applyThemeVars(t: 'light' | 'dark') {
    document.documentElement.dataset.theme = t;
    document.documentElement.dataset.reduceMotion = 'true';
    document.documentElement.style.setProperty('--ui-scale', '1');
    document.documentElement.style.setProperty('--reading-scale', '1');
  }

  onMount(() => {
    applyThemeVars(theme);
    const win = window as unknown as {
      __setHarness?: (nextId: string, nextState: string, nextTheme: 'light' | 'dark', w: number, h: number) => void;
    };
    win.__setHarness = (nextId, nextState, nextTheme, w, h) => {
      id = nextId;
      stateName = nextState;
      theme = nextTheme;
      vpW = w;
      vpH = h;
      applyThemeVars(nextTheme);
    };
    return () => {
      delete win.__setHarness;
    };
  });

  const layout = $derived(computeLayoutMetrics(vpW, vpH, 100, 'auto', null));
  const compact = $derived(vpW < 1000);
  const settingsCompact = $derived(vpW < 800);
  const primaryTopic = FIXTURE_TOPICS[0];
  const primaryChapter = primaryTopic.chapters[0];
  const primarySlides = primaryChapter.lessons[2]?.slides ?? primaryChapter.lessons[0].slides;

  function partialTaskStatus(idx: number): 'success' | 'partial' | 'error' {
    if (idx === 0) return 'success';
    if (idx === 1) return 'partial';
    return 'error';
  }

  function partialTaskStage(idx: number): string {
    if (idx === 0) return 'Hoàn tất';
    if (idx === 1) return 'Hoàn tất một phần';
    return 'Không thể đọc tệp';
  }

  function resolveLibrarySubTab(i: string): 'content' | 'slides' | 'flashcards' | 'qa' | 'games' {
    if (i === 'UI-011') return 'slides';
    if (i === 'UI-012') return 'flashcards';
    if (i === 'UI-013') return 'qa';
    if (i === 'UI-014') return 'games';
    return 'content';
  }

  const partialTasks = FIXTURE_TASKS_ACTIVE.map((j, idx) => ({
    ...j,
    status: partialTaskStatus(idx),
    progressPercent: 100,
    stageLabel: partialTaskStage(idx),
  }));

  function resolveDashboardVariant(s: string): DashboardVariant {
    if (s === 'resume-practice' || s === 'due-resume' || s === 'complete') return s;
    return 'default';
  }

  function resolveStateVariant(s: string): CommonStateVariant {
    const allowed: CommonStateVariant[] = [
      'empty', 'loading', 'error', 'no_due', 'partial', 'no_game',
      'locked', 'saved', 'save-error', 'toast-tooltip',
    ];
    return allowed.includes(s as CommonStateVariant) ? (s as CommonStateVariant) : 'empty';
  }

  function resolveEditorPane(s: string): EditorCompactPane {
    if (s === 'compact-preview') return 'preview';
    if (s === 'compact-source') return 'source';
    return 'soan';
  }

  function resolveLibraryPopup(i: string, s: string): LibraryPopupSpec | null {
    if (i === 'POP-06') {
      if (s === 'folder') return 'POP-06-folder';
      if (s === 'invalid-name') return 'POP-06-invalid';
      return 'POP-06';
    }
    if (i === 'POP-07') return s === 'source' ? 'POP-07-source' : 'POP-07';
    if (i === 'POP-08') return s === 'folder' ? 'POP-08-folder' : 'POP-08';
    if (i === 'POP-09') return 'POP-09';
    if (i === 'POP-10') return 'POP-10';
    if (i === 'POP-11') return s === 'folder' ? 'POP-11-folder' : 'POP-11';
    if (i === 'POP-12') return 'POP-12';
    if (i === 'POP-13') return 'POP-13';
    if (i === 'POP-14') {
      if (s === 'term') return 'POP-14-term';
      if (s === 'cloze') return 'POP-14-cloze';
      if (s === 'invalid-answer') return 'POP-14-invalid';
      return 'POP-14';
    }
    if (i === 'POP-15') {
      if (s === 'true-false') return 'POP-15-tf';
      if (s === 'free-text') return 'POP-15-free';
      if (s === 'cloze') return 'POP-15-cloze';
      if (s === 'invalid-options') return 'POP-15-invalid';
      return 'POP-15';
    }
    if (i === 'POP-16') {
      if (s === 'order') return 'POP-16-order';
      if (s === 'find') return 'POP-16-find';
      if (s === 'complete') return 'POP-16-complete';
      if (s === 'invalid-game') return 'POP-16-invalid';
      return 'POP-16';
    }
    if (i === 'POP-17') return 'POP-17';
    if (i === 'POP-18') return 'POP-18';
    if (i === 'POP-19') return 'POP-19';
    if (i === 'POP-20') return 'POP-20';
    return null;
  }

  function resolveImportPopup(i: string, s: string): ImportDialogKind | null {
    if (i === 'POP-03') return 'POP-03';
    if (i === 'POP-04') return s === 'wrong-password' ? 'POP-04-wrong' : 'POP-04';
    if (i === 'POP-05') return s === 'quit' ? 'POP-05-quit' : 'POP-05';
    return null;
  }

  function resolveLearningPopup(i: string): LearningPopupSpec | null {
    const allowed: LearningPopupSpec[] = [
      'POP-23', 'POP-24', 'POP-25', 'POP-26', 'POP-27', 'POP-28', 'POP-29', 'POP-30',
    ];
    return allowed.includes(i as LearningPopupSpec) ? (i as LearningPopupSpec) : null;
  }

  function resolveSettingsPopup(i: string, s: string): SettingsPopupSpec | null {
    if (i === 'POP-31') return s === 'valid' ? 'POP-31-valid' : 'POP-31';
    if (i === 'POP-32') return 'POP-32';
    if (i === 'POP-34') return 'POP-34';
    if (i === 'POP-35') return 'POP-35';
    if (i === 'POP-36') return 'POP-36';
    if (i === 'POP-37') return 'POP-37';
    if (i === 'POP-41') return 'POP-41';
    if (i === 'POP-42') return 'POP-42';
    if (i === 'POP-43') return s === 'confirmed' ? 'POP-43-confirmed' : 'POP-43';
    return null;
  }

  function resolveAiScenario(s: string): AiPanelScenario {
    const allowed: AiPanelScenario[] = [
      'default', 'confirm', 'download', 'paused', 'verify', 'ready',
      'working', 'detail', 'both', 'installed-off', 'error', 'incompatible',
    ];
    return allowed.includes(s as AiPanelScenario) ? (s as AiPanelScenario) : 'default';
  }

  function resolveGeneralAccordion(i: string): GeneralAccordionKey {
    if (i === 'UI-037') return 'sound';
    if (i === 'UI-038') return 'notifications';
    if (i === 'UI-039') return 'shortcuts';
    if (i === 'UI-040') return 'advanced';
    return 'none';
  }

  function resolveQaPhase(s: string): QaPhaseState {
    if (s === 'after') return 'after-correct';
    if (s === 'skipped' || s === 'assisted' || s === 'empty-answer') return s;
    return 'before';
  }

  function resolveGameMode(s: string): GameVisualMode {
    if (s === 'after' || s === 'wrong-retry' || s === 'incomplete') return s;
    return 'before';
  }

  function resolveResultVariant(s: string): ResultSessionVariant {
    if (s === 'slide' || s === 'flash' || s === 'qa' || s === 'game' || s === 'partial') return s;
    return 'qa';
  }

  function getFlashcardById(i: string) {
    if (i === 'F-T02') return FIXTURE_FLASHCARDS[1] ?? FIXTURE_FLASHCARDS[0];
    if (i === 'F-T03') return FIXTURE_FLASHCARDS[2] ?? FIXTURE_FLASHCARDS[0];
    return FIXTURE_FLASHCARDS[0];
  }

  function getQaById(i: string) {
    if (i === 'Q-T02') return FIXTURE_QA_ITEMS[1] ?? FIXTURE_QA_ITEMS[0];
    if (i === 'Q-T03') return FIXTURE_QA_ITEMS[2] ?? FIXTURE_QA_ITEMS[0];
    if (i === 'Q-T04') return FIXTURE_QA_ITEMS[3] ?? FIXTURE_QA_ITEMS[0];
    return FIXTURE_QA_ITEMS[0];
  }

  function getGameById(i: string) {
    if (i === 'UI-029' || i === 'G-T02') return FIXTURE_GAMES.order;
    if (i === 'UI-030' || i === 'G-T03') return FIXTURE_GAMES.find;
    if (i === 'UI-031' || i === 'G-T04') return FIXTURE_GAMES.complete;
    return FIXTURE_GAMES.matching;
  }

  const isNativeSchematic = $derived(
    id === 'UI-045' ||
      id === 'POP-21' ||
      id === 'POP-33' ||
      id === 'POP-38' ||
      id === 'POP-39' ||
      id === 'POP-40' ||
      id === 'POP-44',
  );

  const importPopup = $derived(resolveImportPopup(id, stateName));
  const libPopup = $derived(resolveLibraryPopup(id, stateName));
  const learnPopup = $derived(resolveLearningPopup(id));
  const setPopup = $derived(resolveSettingsPopup(id, stateName));
</script>

<div class="harness-root" data-harness-ready="true" data-harness-id={id} data-harness-state={stateName}>
  {#if isNativeSchematic}
    <div class="harness-center">
      <NativeSchematicCard {id} {stateName} />
    </div>

  {:else if id === 'UI-001' && stateName === 'component-states'}
    <ComponentStatesPreview />

  {:else if id === 'UI-001' || id === 'UI-005'}
    <AppShell
      activeTab="dashboard"
      headerTitle="Tổng quan"
      {layout}
      onSelectTab={noop}
      onToggleSidebar={noop}
      onCloseOverlaySidebar={noop}
      onOpenSearch={noop}
      onOpenSettings={noop}
    >
      {#snippet headerActions()}
        <Button variant="primary" size="sm">Nhập tài liệu</Button>
      {/snippet}
      <DashboardPage
        topics={FIXTURE_TOPICS}
        {layout}
        variant={resolveDashboardVariant(stateName)}
        onImport={noop}
        onContinueStudy={noop}
        onStartReview={noop}
        onOpenTopic={noop}
        onViewLibrary={noop}
      />
    </AppShell>

  {:else if id === 'UI-002' || id === 'POP-01'}
    <div class="harness-center">
      <GlobalSearch topics={FIXTURE_TOPICS} inlinePreview={true} onSelect={noop} onClose={noop} />
    </div>

  {:else if id === 'UI-003' && stateName === 'drop'}
    <AppShell
      activeTab="dashboard"
      headerTitle="Tổng quan"
      {layout}
      onSelectTab={noop}
      onToggleSidebar={noop}
      onCloseOverlaySidebar={noop}
      onOpenSearch={noop}
      onOpenSettings={noop}
    >
      {#snippet headerActions()}
        <Button variant="primary" size="sm">+ Nhập tài liệu</Button>
      {/snippet}
      <DropOverlay visible={true} contentInset={!compact} />
    </AppShell>

  {:else if id === 'UI-003' || id === 'POP-02'}
    <div class="harness-center harness-center--flush">
      <SmartImportModal
        folders={FIXTURE_FOLDERS}
        inlinePreview={true}
        onAddFiles={noop}
        onOpenAiSettings={noop}
        onSubmit={noop}
        onClose={noop}
      />
    </div>

  {:else if id === 'UI-004'}
    <div class="harness-center harness-center--flush">
      <TaskPanel
        jobs={stateName === 'completed-partial' ? partialTasks : FIXTURE_TASKS_ACTIVE}
        expanded={true}
        inlinePreview={true}
        onToggleExpand={noop}
        onCancelJob={noop}
        onCancelRemaining={noop}
        onOpenTopic={noop}
        onOpenDetails={noop}
      />
    </div>

  {:else if importPopup}
    <div class="harness-center harness-center--flush">
      <ImportDialogs kind={importPopup} inlinePreview={true} onAction={noop} onClose={noop} />
    </div>

  {:else if id === 'UI-006'}
    <AppShell
      activeTab="library"
      headerTitle="Thư viện"
      {layout}
      onSelectTab={noop}
      onToggleSidebar={noop}
      onCloseOverlaySidebar={noop}
      onOpenSearch={noop}
      onOpenSettings={noop}
    >
      {#snippet headerActions()}
        <Button variant="primary" size="sm">Nhập tài liệu</Button>
      {/snippet}
      <LibraryListPage
        topics={FIXTURE_TOPICS}
        folders={FIXTURE_FOLDERS}
        {layout}
        initialQuery={stateName === 'no-results' ? 'không tồn tại xyz' : ''}
        initialSelectedIds={stateName === 'bulk' ? ['topic-ai-prompt', 'topic-ui-ux'] : []}
        onOpenTopic={noop}
        onQuickAction={noop}
        onOpenCreateTopic={noop}
        onOpenCreateFolder={noop}
        onOpenFolderManager={noop}
        onTopicMenuAction={noop}
        onBulkAction={noop}
      />
    </AppShell>

  {:else if id === 'UI-007'}
    <div class="harness-center">
      <FolderManagerPanel
        folders={FIXTURE_FOLDERS}
        onAddFolder={noop}
        onRenameFolder={noop}
        onDeleteFolder={noop}
        onClose={noop}
      />
    </div>

  {:else if id === 'UI-008' || id === 'UI-011' || id === 'UI-012' || id === 'UI-013' || id === 'UI-014'}
    <AppShell
      activeTab="library"
      headerTitle="Thư viện"
      {layout}
      onSelectTab={noop}
      onToggleSidebar={noop}
      onCloseOverlaySidebar={noop}
      onOpenSearch={noop}
      onOpenSettings={noop}
    >
      {#snippet headerActions()}
        <Button variant="primary" size="sm">Nhập tài liệu</Button>
      {/snippet}
      <TopicDetailPage
        topic={primaryTopic}
        activeSubTab={resolveLibrarySubTab(id)}
        advancedMode={stateName === 'advanced'}
        onBack={noop}
        onSelectSubTab={noop}
        onToggleAdvanced={noop}
        onStartStudy={noop}
        onAddDocument={noop}
        onOpenSourceViewer={noop}
        onOpenReviewPanel={noop}
        onOpenLessonEditor={noop}
        onOpenPopup={noop}
      />
    </AppShell>

  {:else if id === 'UI-009'}
    {#if stateName === 'missing-source'}
      <SourceViewer missing={true} onClose={noop} />
    {:else}
      <SessionShell
        topic={primaryTopic}
        breadcrumb="Chương 1 / Bài 2"
        activeItemKey="les-2"
        outlineOpen={false}
        {compact}
      >
        <div class="harness-split-source">
          <div class="harness-split-source__main">
            <SlideTemplateRenderer payload={TEMPLATE_SLIDE_SAMPLES['S-T02']} {compact} />
          </div>
          <div class="harness-split-source__pane">
            <SourceViewer missing={false} onClose={noop} />
          </div>
        </div>
      </SessionShell>
    {/if}

  {:else if id === 'UI-010'}
    <AppShell
      activeTab="library"
      headerTitle="Thư viện"
      {layout}
      onSelectTab={noop}
      onToggleSidebar={noop}
      onCloseOverlaySidebar={noop}
      onOpenSearch={noop}
      onOpenSettings={noop}
    >
      <LessonEditorPage
        {layout}
        initialCompactPane={resolveEditorPane(stateName)}
        onBack={noop}
        onSaveDraft={noop}
        onApply={noop}
        onOpenSourceRef={noop}
        onCompareVersion={noop}
      />
    </AppShell>

  {:else if id === 'UI-015'}
    <div class="harness-center">
      <ReviewIssuesPanel
        issues={primaryTopic.issues}
        onOpenEditor={noop}
        onApplySelected={noop}
        onClose={noop}
      />
    </div>

  {:else if libPopup}
    <div class="harness-center harness-center--flush">
      <LibraryPopups spec={libPopup} folders={FIXTURE_FOLDERS} inlinePreview={true} onClose={noop} onConfirm={noop} />
    </div>

  {:else if id === 'UI-016'}
    <AppShell
      activeTab="learning"
      headerTitle="Học tập"
      {layout}
      onSelectTab={noop}
      onToggleSidebar={noop}
      onCloseOverlaySidebar={noop}
      onOpenSearch={noop}
      onOpenSettings={noop}
    >
      <LearningHomePage topic={primaryTopic} {compact} />
    </AppShell>

  {:else if id === 'UI-017' || id === 'POP-22'}
    <div class="harness-center harness-center--flush">
      <TopicPickerPanel open={true} topics={FIXTURE_TOPICS.slice(0, 3)} selectedTopicId={primaryTopic.id} inlinePreview={true} onClose={noop} />
    </div>

  {:else if id === 'UI-018' || id === 'UI-019' || id === 'UI-021' || id.startsWith('S-T')}
    <SessionShell
      topic={primaryTopic}
      breadcrumb={id === 'UI-021' || id === 'S-T08' ? 'Chương 1 / Tổng kết' : 'Chương 1 / Bài 3'}
      activeItemKey={id === 'UI-021' || id === 'S-T08' ? 'summary' : 'les-3'}
      {compact}
      allLessonsDone={id === 'UI-021' || id === 'S-T08'}
    >
      {#if id.startsWith('S-T')}
        <SlideTemplateRenderer payload={TEMPLATE_SLIDE_SAMPLES[id as SlideTemplateId]} {compact} />
      {:else}
        <SlideSessionView
          mode={id === 'UI-021' ? 'summary' : 'slide'}
          slides={primarySlides}
          summarySlide={primaryChapter.summarySlide}
          currentIndex={1}
          {compact}
        />
      {/if}
    </SessionShell>

  {:else if id === 'UI-020'}
    <div class="harness-center">
      <SlideSessionView slides={primarySlides} currentIndex={2} navOpen={true} />
    </div>

  {:else if id === 'UI-022'}
    <SessionShell
      topic={primaryTopic}
      breadcrumb="Chương 1 / Ôn luyện"
      activeItemKey="summary"
      practiceUnlocked={true}
      allLessonsDone={true}
      summaryDone={true}
    >
      <PostChapterReviewView />
    </SessionShell>

  {:else if id === 'UI-023' || id.startsWith('F-T')}
    <SessionShell
      topic={primaryTopic}
      breadcrumb="Chương 1 / Flashcard"
      activeItemKey="flashcard"
      {compact}
      practiceUnlocked={true}
      allLessonsDone={true}
      summaryDone={true}
    >
      {#if id.startsWith('F-T')}
        <FlashcardTemplateRenderer
          card={getFlashcardById(id)}
          flipped={stateName === 'back-rating'}
          ratingColumns={compact ? 2 : 4}
          onFlip={noop}
        />
      {:else}
        <FlashcardSessionView
          cards={FIXTURE_FLASHCARDS}
          flipped={stateName === 'compact-rating-2x2'}
          compact={stateName === 'compact-rating-2x2' || compact}
        />
      {/if}
    </SessionShell>

  {:else if id === 'UI-024'}
    <div class="harness-center">
      <FlashcardSessionView cards={FIXTURE_FLASHCARDS} progressOpen={true} />
    </div>

  {:else if id === 'UI-025' || id.startsWith('Q-T')}
    <SessionShell
      topic={primaryTopic}
      breadcrumb="Chương 1 / Q&A"
      activeItemKey="qa"
      {compact}
      practiceUnlocked={true}
      allLessonsDone={true}
      summaryDone={true}
    >
      {#if id.startsWith('Q-T')}
        <QaTemplateRenderer
          item={getQaById(id)}
          phase={resolveQaPhase(stateName)}
          selectedOptionId="b"
          selectedBoolean={true}
          freeText="Context cung cấp thông tin nền giúp mô hình hiểu rõ yêu cầu."
          clozeAnswers={{ b1: 'Context' }}
        />
      {:else}
        <QaSessionView
          questions={FIXTURE_QA_ITEMS}
          phase={resolveQaPhase(stateName)}
          noData={stateName === 'no-data'}
          {compact}
        />
      {/if}
    </SessionShell>

  {:else if id === 'UI-026'}
    <div class="harness-center">
      <QaSessionView questions={FIXTURE_QA_ITEMS} navOpen={true} />
    </div>

  {:else if id === 'UI-027' || id === 'UI-028' || id === 'UI-029' || id === 'UI-030' || id === 'UI-031' || id.startsWith('G-T')}
    <SessionShell
      topic={primaryTopic}
      breadcrumb="Chương 1 / Mini Game"
      activeItemKey="game"
      {compact}
      practiceUnlocked={true}
      allLessonsDone={true}
      summaryDone={true}
    >
      {#if id === 'UI-027'}
        <GameSessionView view="select" showFourGames={stateName === 'four-games'} {compact} />
      {:else if id.startsWith('G-T')}
        <GameTemplateRenderer data={getGameById(id)} mode={resolveGameMode(stateName)} {compact} />
      {:else}
        <GameSessionView view="play" roundData={getGameById(id)} {compact} />
      {/if}
    </SessionShell>

  {:else if id === 'UI-032'}
    <SessionShell
      topic={primaryTopic}
      breadcrumb="Chương 1 / Kết quả"
      activeItemKey="summary"
      outlineOpen={false}
      practiceUnlocked={true}
      allLessonsDone={true}
      summaryDone={true}
    >
      <ResultAndTotalViews view="result-session" variant={resolveResultVariant(stateName)} topic={primaryTopic} />
    </SessionShell>

  {:else if id === 'UI-033'}
    {#if stateName === 'detail'}
      <div class="harness-center">
        <ResultAndTotalViews view="result-progress" topic={primaryTopic} detailOpen={true} />
      </div>
    {:else}
      <SessionShell
        topic={primaryTopic}
        breadcrumb="Chương 1 / Kết quả"
        activeItemKey="summary"
        practiceUnlocked={true}
        allLessonsDone={true}
        summaryDone={true}
      >
        <ResultAndTotalViews view="result-progress" topic={primaryTopic} />
      </SessionShell>
    {/if}

  {:else if id === 'UI-034'}
    <AppShell
      activeTab="learning"
      headerTitle="Học tập"
      {layout}
      onSelectTab={noop}
      onToggleSidebar={noop}
      onCloseOverlaySidebar={noop}
      onOpenSearch={noop}
      onOpenSettings={noop}
    >
      <ResultAndTotalViews view="total-review" topic={primaryTopic} />
    </AppShell>

  {:else if learnPopup}
    <div class="harness-center harness-center--flush">
      <LearningPopups spec={learnPopup} inlinePreview={true} onClose={noop} onConfirm={noop} />
    </div>

  {:else if id === 'UI-035' || id === 'UI-036' || id === 'UI-037' || id === 'UI-038' || id === 'UI-039' || id === 'UI-040'}
    <SettingsShell activeGroup="general" compact={settingsCompact}>
      <GeneralSection
        compact={settingsCompact}
        initialAccordion={resolveGeneralAccordion(id)}
        showScalePreview={id === 'UI-036' && stateName === 'scale-preview'}
        notificationPermissionDenied={id === 'UI-038' && stateName === 'permission-denied'}
      />
    </SettingsShell>

  {:else if id === 'UI-041'}
    <SettingsShell activeGroup="ai" compact={settingsCompact}>
      <AiOfflineSection scenario={resolveAiScenario(stateName)} compact={settingsCompact} />
    </SettingsShell>

  {:else if id === 'UI-042' || id === 'UI-043' || id === 'UI-044'}
    <SettingsShell activeGroup="data" compact={settingsCompact}>
      <DataSection
        compact={settingsCompact}
        initialStorageExpanded={id === 'UI-042'}
        initialAutoBackupExpanded={id === 'UI-043'}
      />
    </SettingsShell>

  {:else if setPopup}
    <div class="harness-center harness-center--flush">
      <SettingsPopups spec={setPopup} inlinePreview={true} onClose={noop} onConfirm={noop} />
    </div>

  {:else if id === 'UI-046'}
    <div class="harness-center">
      <StateView variant={resolveStateVariant(stateName)} />
    </div>

  {:else}
    <div class="harness-center">
      <p>Unknown harness screen: {id} ({stateName})</p>
    </div>
  {/if}
</div>

<style>
  .harness-root {
    width: 100%;
    min-height: 100vh;
    background: var(--bg);
    color: var(--text);
  }

  .harness-center {
    width: 100%;
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    background: var(--bg);
  }

  .harness-center--flush {
    padding: 0;
    background: var(--surface);
  }

  .harness-split-source {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 420px;
    gap: 16px;
    align-items: stretch;
  }

  .harness-split-source__main {
    min-width: 0;
  }

  .harness-split-source__pane {
    height: calc(100vh - 88px);
    overflow: hidden;
    border-radius: var(--radius-card);
    border: 1px solid var(--border);
  }
</style>
