<script lang="ts">
  import { isTauriRuntime } from '../../lib/adapters/tauri-native';
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { untrack } from 'svelte';
  import { ipcCommands, type EditorSourceBlock, type EditorSourceLocator } from '../../lib/ipc/commands';
  import { flashcardClozeError, flashcardClozeIds, GAME_COMPLETION_INPUT_ERROR, GAME_PAIR_INPUT_ERROR, parseGameCompletionInput, parseGamePairRows, qaChoicesError, readFlashcardClozeBlanks } from '../../lib/content/payloads';
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import ConfirmDialog from '../primitives/ConfirmDialog.svelte';
  import ContextMenu from '../primitives/ContextMenu.svelte';
  import Button from '../primitives/Button.svelte';
  import Input from '../primitives/Input.svelte';
  import Textarea from '../primitives/Textarea.svelte';
  import Select from '../primitives/Select.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import Radio from '../primitives/Radio.svelte';
  import type { FlashcardBlankAnswer, FolderItem, TopicItem } from '../../lib/types/domain';

  export type LibraryPopupSpec =
    | 'POP-06'
    | 'POP-06-folder'
    | 'POP-06-invalid'
    | 'POP-07'
    | 'POP-07-source'
    | 'POP-08'
    | 'POP-08-folder'
    | 'POP-09'
    | 'POP-10'
    | 'POP-11'
    | 'POP-11-folder'
    | 'POP-12'
    | 'POP-13'
    | 'POP-14'
    | 'POP-14-term'
    | 'POP-14-cloze'
    | 'POP-14-invalid'
    | 'POP-15'
    | 'POP-15-tf'
    | 'POP-15-free'
    | 'POP-15-cloze'
    | 'POP-15-invalid'
    | 'POP-16'
    | 'POP-16-order'
    | 'POP-16-find'
    | 'POP-16-complete'
    | 'POP-16-invalid'
    | 'POP-17'
    | 'POP-18'
    | 'POP-19'
    | 'POP-20';

  interface Props {
    spec: LibraryPopupSpec;
    folders: readonly FolderItem[];
    targetTopic?: TopicItem | null;
    targetFolder?: FolderItem | null;
    targetSourceId?: string | null;
    bulkCount?: number;
    deleteImpactCounts?: Record<string, number> | null;
    deleteImpactLoading?: boolean;
    deleteImpactError?: boolean;
    inlinePreview?: boolean;
    submitting?: boolean;
    initialValues?: Record<string, unknown> | null;
    onConfirm?: (payload?: Record<string, unknown>) => void;
    onClose: () => void;
  }

  let {
    spec,
    folders,
    targetTopic = null,
    targetFolder = null,
    targetSourceId = null,
    bulkCount = 0,
    deleteImpactCounts = null,
    deleteImpactLoading = false,
    deleteImpactError = false,
    inlinePreview = false,
    submitting = false,
    initialValues = null,
    onConfirm,
    onClose,
  }: Props = $props();

  let createName = $state('');
  let createDesc = $state('');
  let nameInput = $state('');
  let descInput = $state('');
  let copyTitleInput = $state('');
  let folderId = $state('folder-unclassified');
  let selectedTemplate = $state('S-T03');
  let fcType = $state('F-T01');
  let fcFront = $state('');
  let fcBack = $state('');
  let fcBackFromCloze: string | null = null;
  let fcUnresolvedTransfer = $state(false);
  let fcClozeBlanks = $state<FlashcardBlankAnswer[]>([]);
  let fcExplain = $state('');
  let qaType = $state('Q-T01');
  let qaQuestion = $state('');
  let qaExplain = $state('');
  let qaOptions = $state<string[]>(['', '']);
  let qaCorrectIndex = $state<number | null>(null);
  let qaOptionIds = $state<(string | null)[]>([null, null]);
  const fcBlankIds = $derived([...new Set(flashcardClozeIds(fcFront))]);
  const orderedClozeBlanks = $derived.by(() => {
    const byId = new Map(fcClozeBlanks.map(({ id, answer }) => [id, answer]));
    return fcBlankIds.map((id) => ({ id, answer: byId.get(id) ?? '' }));
  });
  const fcDraftClozeError = $derived(fcType === 'F-T03' ? flashcardClozeError(fcFront, orderedClozeBlanks, true) : undefined);
  const fcClozeError = $derived(fcType === 'F-T03' && !inlinePreview
    ? fcUnresolvedTransfer
      ? t("Không thể tách mặt sau theo số ô trống. Hãy chỉnh đáp án từng ô hoặc quay lại mẫu trước.")
      : (flashcardClozeError(fcFront, orderedClozeBlanks) ? t(flashcardClozeError(fcFront, orderedClozeBlanks)!) : undefined)
    : undefined);

  function setClozeAnswer(id: string, answer: string) {
    fcClozeBlanks = [...fcClozeBlanks.filter((blank) => blank.id !== id), { id, answer }];
    fcUnresolvedTransfer = false;
  }

  function changeFlashcardTemplate(template: string) {
    if (template === fcType) return;
    if (fcType === 'F-T03') {
      if (!fcUnresolvedTransfer) {
        fcBack = orderedClozeBlanks.map(({ answer }) => answer).join(', ');
        fcBackFromCloze = fcBack;
      }
      fcUnresolvedTransfer = false;
    } else if (template === 'F-T03' && fcBack !== fcBackFromCloze) {
      if (fcBlankIds.length === 1) {
        setClozeAnswer(fcBlankIds[0], fcBack);
      } else if (fcBack.trim() || fcBackFromCloze !== null) {
        const answers = fcBack.split(',').map((answer) => answer.trim());
        const blanks = fcBlankIds.map((id, index) => ({ id, answer: answers[index] ?? '' }));
        fcUnresolvedTransfer = answers.length !== fcBlankIds.length || !!flashcardClozeError(fcFront, blanks);
        if (!fcUnresolvedTransfer) fcClozeBlanks = blanks;
      }
    }
    fcType = template;
  }

  function submitFlashcard(draft = false) {
    if (fcUnresolvedTransfer) return;
    onConfirm?.({
      draft, templateId: fcType, front: fcFront, back: fcBack,
      clozeBlanks: fcType === 'F-T03' ? orderedClozeBlanks : undefined,
      explanation: fcExplain,
    });
  }
  const qaChoiceError = $derived(qaType === 'Q-T01' && !inlinePreview
    ? t(qaChoicesError(qaOptions, qaCorrectIndex) ?? '') : undefined);
  let qaCorrectBoolean = $state(false);
  let qaRefAnswer = $state('');
  let qaClozeAnswer = $state('');
  let qaClozeAccepted = $state<string[]>([]);
  let gameType = $state('G-T01');
  let gameInput = $state('');
  let reprocSlides = $state(true);
  let reprocPractice = $state(true);
  let sourceRefId = $state('');
  let sourcePage = $state('1');
  let sourcePointer = $state('');
  let sourceQuote = $state('');
  let sourceBlockId = $state('');
  let sourceBlocks = $state.raw<EditorSourceBlock[]>([]);
  let sourceBlocksLoading = $state(false);
  let sourceBlocksError = $state(false);
  const sourceOptions = $derived((targetTopic?.sources ?? []).filter((source) => source.status !== 'missing'));
  const selectedSource = $derived(sourceOptions.find((source) => source.id === sourceRefId));

  $effect(() => {
    const topicId = targetTopic?.id;
    const source = selectedSource;
    sourcePage = '1';
    sourcePointer = '';
    sourceQuote = '';
    sourceBlockId = '';
    sourceBlocks = [];
    sourceBlocksError = false;
    sourceBlocksLoading = false;
    if (spec !== 'POP-17' || !topicId || !source || source.format === 'pdf' || source.format === 'json' ||
        !isTauriRuntime() || inlinePreview) return;
    let cancelled = false;
    sourceBlocksLoading = true;
    void ipcCommands.editorSourceBlocks(topicId, source.id).then((blocks) => {
      if (!cancelled) sourceBlocks = blocks;
    }).catch(() => {
      if (!cancelled) sourceBlocksError = true;
    }).finally(() => {
      if (!cancelled) sourceBlocksLoading = false;
    });
    return () => { cancelled = true; };
  });

  const sourceLocator = $derived.by<EditorSourceLocator | undefined>(() => {
    if (selectedSource?.format === 'pdf') {
      const page = Number(sourcePage);
      if (/^[1-9][0-9]*$/.test(sourcePage) && Number.isSafeInteger(page) && page <= (selectedSource.pageCount ?? 0)) {
        return { kind: 'pdf_page', page, rects: [] };
      }
      return;
    }
    if (selectedSource?.format === 'json') {
      if (sourcePointer !== '' && !sourcePointer.startsWith('/')) return;
      return { kind: 'json_pointer', pointer: sourcePointer };
    }
    return sourceBlocks.find(({ locator }) => locator.kind === 'text_block' && locator.block_id === sourceBlockId)?.locator;
  });

  function defaultTemplateForSpec(s: LibraryPopupSpec): string | null {
    if (s === 'POP-14-term') return 'F-T02';
    if (s === 'POP-14-cloze') return 'F-T03';
    if (s === 'POP-14' || s === 'POP-14-invalid') return 'F-T01';
    if (s === 'POP-15-tf') return 'Q-T02';
    if (s === 'POP-15-free') return 'Q-T03';
    if (s === 'POP-15-cloze') return 'Q-T04';
    if (s === 'POP-15' || s === 'POP-15-invalid') return 'Q-T01';
    if (s === 'POP-16-order') return 'G-T02';
    if (s === 'POP-16-find') return 'G-T03';
    if (s === 'POP-16-complete') return 'G-T04';
    if (s === 'POP-16' || s === 'POP-16-invalid') return 'G-T01';
    return null;
  }

  let lastInitKey = '';

  $effect(() => {
    const curFolderId = untrack(() => folderId);
    if (folders.length > 0 && !folders.some((f) => f.id === curFolderId)) {
      folderId = folders[0].id;
    }
  });

  $effect(() => {
    if (spec === 'POP-17' && targetTopic) {
      const sources = sourceOptions;
      const curSourceRefId = untrack(() => sourceRefId);
      if (!sources.some((source) => source.id === curSourceRefId)) {
        sourceRefId = sources[0]?.id ?? '';
      }
    }
  });

  let loadedFormSnapshot = '';

  function currentFormSnapshot(): string {
    return JSON.stringify({
      fcType,
      fcFront,
      fcBack,
      fcClozeBlanks,
      fcExplain,
      qaType,
      qaQuestion,
      qaExplain,
      qaOptions,
      qaOptionIds,
      qaCorrectIndex,
      qaCorrectBoolean,
      qaRefAnswer,
      qaClozeAnswer,
      qaClozeAccepted,
      gameType,
      gameInput,
    });
  }

  $effect(() => {
    const baseKey = `${spec}:${targetTopic?.id ?? ''}:${targetFolder?.id ?? ''}:${String(initialValues?.entityId ?? '')}:${Boolean(initialValues)}`;
    const draftTag = String(initialValues?.draftKey ?? '');
    const initKey = `${baseKey}:${draftTag}:${JSON.stringify(initialValues)}`;
    if (initKey === lastInitKey) return;
    const sameLoadedEntity = lastInitKey.startsWith(`${baseKey}:`);
    if (sameLoadedEntity && untrack(() => currentFormSnapshot()) !== loadedFormSnapshot) {
      lastInitKey = initKey;
      return;
    }
    lastInitKey = initKey;
    const specTpl = defaultTemplateForSpec(spec);
    const tplOverride = typeof initialValues?.templateId === 'string' ? initialValues.templateId : null;
    const resolvedTpl = tplOverride ?? specTpl;
    if (resolvedTpl) {
      if (spec === 'POP-13') selectedTemplate = resolvedTpl;
      else if (resolvedTpl.startsWith('F-')) fcType = resolvedTpl;
      else if (resolvedTpl.startsWith('Q-')) qaType = resolvedTpl;
      else if (resolvedTpl.startsWith('G-')) gameType = resolvedTpl;
    }
    fcBackFromCloze = null;
    fcUnresolvedTransfer = false;
      fcFront = '';
      fcBack = '';
      fcClozeBlanks = [];
      fcExplain = '';
      qaQuestion = '';
      qaExplain = '';
      qaOptions = ['', ''];
      qaCorrectIndex = null;
      qaOptionIds = [null, null];
      qaCorrectBoolean = false;
      qaRefAnswer = '';
      qaClozeAnswer = '';
      qaClozeAccepted = [];
      gameInput = '';
    if (initialValues) {
      if (typeof initialValues.front === 'string') fcFront = initialValues.front;
      if (typeof initialValues.back === 'string') fcBack = initialValues.back;
      fcClozeBlanks = readFlashcardClozeBlanks(initialValues.clozeBlanks);
      if (typeof initialValues.explanation === 'string') {
        fcExplain = initialValues.explanation;
        qaExplain = initialValues.explanation;
      }
      if (typeof initialValues.question === 'string') qaQuestion = initialValues.question;
      if (typeof initialValues.refAnswer === 'string') qaRefAnswer = initialValues.refAnswer;
      if (typeof initialValues.clozeAnswer === 'string') qaClozeAnswer = initialValues.clozeAnswer;
      if (Array.isArray(initialValues.clozeAccepted)) {
        qaClozeAccepted = initialValues.clozeAccepted.map((item) => String(item));
      }
      if (Array.isArray(initialValues.options)) {
        const opts = initialValues.options.filter((item): item is string => typeof item === 'string');
        const nextOptions = opts.length >= 2 ? [...opts] : [opts[0] ?? '', opts[1] ?? ''];
        qaOptions = nextOptions;
        const ids = Array.isArray(initialValues.optionIds) ? initialValues.optionIds : [];
        qaOptionIds = nextOptions.map((_, index) => typeof ids[index] === 'string' ? ids[index] : null);
        const index = initialValues.correctIndex;
        qaCorrectIndex = typeof index === 'number' && index >= 0 && nextOptions[index]?.trim() ? index : null;
      }
      if (typeof initialValues.correctBoolean === 'boolean') qaCorrectBoolean = initialValues.correctBoolean;
      if (typeof initialValues.gameInput === 'string') gameInput = initialValues.gameInput;
    }
    if (spec.startsWith('POP-06')) {
      createName = '';
      createDesc = '';
      if (!folderId && folders.length > 0) folderId = folders[0].id;
    }
    if (targetTopic) {
      if (spec === 'POP-08') {
        nameInput = targetTopic.title;
        descInput = targetTopic.description || '';
      } else if (spec === 'POP-09' && bulkCount <= 1) {
        folderId = targetTopic.folderId;
      } else if (spec === 'POP-10') {
        copyTitleInput = `${targetTopic.title} (Bản sao)`;
        folderId = targetTopic.folderId;
      }
    }
    if (spec === 'POP-08-folder' && targetFolder) {
      nameInput = targetFolder.name;
    }
    loadedFormSnapshot = untrack(() => currentFormSnapshot());
  });

  const folderOpts = $derived(folders.map((f) => ({ value: f.id, label: f.name })));
  const qaBlankIds = $derived(
    Array.from(qaQuestion.matchAll(/\{\{blank:([^}]+)\}\}/g)).map((match) => match[1].trim()),
  );
  const qaHasDuplicateBlankIds = $derived(
    qaType === 'Q-T04' && new Set(qaBlankIds).size !== qaBlankIds.length,
  );
  const qaHasEmptyBlankAnswer = $derived(
    qaType === 'Q-T04' &&
      !inlinePreview &&
      (qaBlankIds.length <= 1
        ? !qaClozeAnswer.trim()
        : qaBlankIds.some((_, index) => !(qaClozeAccepted[index] ?? '').trim())),
  );
  const qaHasEmptyRefAnswer = $derived(
    qaType === 'Q-T03' && !inlinePreview && !qaRefAnswer.trim(),
  );
  const sourceOpts = $derived(
    sourceOptions.map((source) => ({
      value: source.id,
      label: source.pageCount ? `${source.filename} (${t(`${source.pageCount} trang`)})` : source.filename,
    })),
  );

  const pop11IsFolder = $derived(spec === 'POP-11-folder');
  const pop11Title = $derived(
    pop11IsFolder ? t("Xóa thư mục?") : bulkCount > 1 ? (isEn ? `Delete ${bulkCount} topics?` : `Xóa ${bulkCount} chủ đề?`) : t("Xóa chủ đề?"),
  );
  const pop11Description = $derived.by(() => {
    if (pop11IsFolder) {
      const fName = targetFolder?.name ?? t("này");
      const countText = targetFolder
        ? (isEn ? `${targetFolder.topicCount} topics inside` : `${targetFolder.topicCount} chủ đề bên trong`)
        : t("Các chủ đề bên trong");
      return (isEn ? `Folder ${fName} will be deleted. ${countText} will be moved safely to Unclassified.` : `Thư mục ${fName} sẽ bị xóa. ${countText} sẽ được chuyển an toàn về Chưa phân loại.`);
    }
    if (deleteImpactLoading) {
      return (isEn ? 'Checking the affected topics before deletion…' : 'Đang kiểm tra dữ liệu sẽ bị ảnh hưởng trước khi xóa…');
    }
    if (deleteImpactError) {
      return (isEn ? 'Could not check the deletion impact. Close this dialog and try again.' : 'Không thể kiểm tra tác động của thao tác xóa. Hãy đóng hộp thoại và thử lại.');
    }
    if (bulkCount > 1) {
      return (isEn ? `${bulkCount} selected topics, their learning content and review schedules will be permanently deleted. Original files outside the app are unaffected.` : `${bulkCount} chủ đề đã chọn cùng toàn bộ nội dung học và lịch ôn liên quan sẽ bị xóa vĩnh viễn. File gốc ngoài ứng dụng không bị ảnh hưởng.`);
    }
    const tName = targetTopic?.title ?? t("này");
    return (isEn ? `Topic ${tName}, its learning content and review schedules will be permanently deleted. Original files outside the app are unaffected.` : `Chủ đề ${tName} cùng toàn bộ nội dung học và lịch ôn liên quan sẽ bị xóa vĩnh viễn. File gốc ngoài ứng dụng không bị ảnh hưởng.`);
  });
  const pop11Impacts = $derived.by(() => {
    if (pop11IsFolder) return [];
    if (deleteImpactCounts) {
      const count = (key: string) => deleteImpactCounts[key] ?? 0;
      return [
        isEn
          ? `${count('chapters')} chapters · ${count('lessons')} lessons · ${count('flashcards')} Flashcards`
          : `${count('chapters')} chương · ${count('lessons')} bài học · ${count('flashcards')} Flashcard`,
        isEn
          ? `${count('questions')} Q&A questions · ${count('games')} Mini Games`
          : `${count('questions')} câu Q&A · ${count('games')} bộ Mini Game`,
      ];
    }
    if (deleteImpactLoading || deleteImpactError) return [];
    if (targetTopic && bulkCount <= 1) {
      const slideTotal = targetTopic.chapters.reduce(
        (s, c) => s + c.lessons.reduce((ls, l) => ls + l.slideCount, 0),
        0,
      );
      return [
        (isEn ? `${targetTopic.chapters.length} chapters · ${targetTopic.validLessons} lessons · ${slideTotal} slides` : `${targetTopic.chapters.length} chương · ${targetTopic.validLessons} bài học · ${slideTotal} Slide`),
        (isEn ? `${targetTopic.flashcards.length} Flashcards · ${targetTopic.questions.length} Q&A questions · ${(targetTopic.games ?? []).length} Mini Games` : `${targetTopic.flashcards.length} Flashcard · ${targetTopic.questions.length} câu Q&A · ${(targetTopic.games ?? []).length} bộ Mini Game`),
      ];
    }
    return [];
  });
  const pop11ConfirmLabel = $derived(pop11IsFolder ? t("Xóa thư mục") : t("Xóa chủ đề"));

  const gameValidationError = $derived.by(() => {
    const unchanged = initialValues?.entityId && initialValues.templateId === gameType && initialValues.gameInput === gameInput;
    if (gameType === 'G-T04') {
      return unchanged || parseGameCompletionInput(gameInput) ? '' : t(GAME_COMPLETION_INPUT_ERROR);
    }
    if (gameType === 'G-T01' || gameType === 'G-T02') {
      return unchanged || parseGamePairRows(gameInput) ? '' : t(GAME_PAIR_INPUT_ERROR);
    }
    const rows = gameInput
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (rows.length < 2) return t("Cần tối thiểu 2 dòng dữ liệu hợp lệ.");
    if (gameType === 'G-T03') {
      const first = rows[0].split('|').map((s) => s.trim());
      if (first.length < 2 || !first[0] || !first[1]) {
        return t("G-T03 dòng 1 phải có dạng \"Câu hỏi | Đáp án đúng\".");
      }
      const distractors = rows.slice(1).filter((line) => {
        const parts = line.split('|').map((s) => s.trim());
        return parts.length >= 2 && parts[0].length > 0 && parts[1].length > 0;
      });
      if (distractors.length < 1) {
        return t("G-T03 cần thêm ít nhất 1 phương án nhiễu dạng \"Nhãn | Nội dung\".");
      }
    }
    return '';
  });

  const SLIDE_TEMPLATES = $derived([
    { id: 'S-T01', name: t("Tổng quan"), desc: t("Mục tiêu & phạm vi bài học") },
    { id: 'S-T02', name: t("Khái niệm"), desc: t("Định nghĩa, diễn giải & ví dụ") },
    { id: 'S-T03', name: t("Danh sách"), desc: t("Các ý trọng tâm đánh số") },
    { id: 'S-T04', name: t("So sánh"), desc: t("Các cột khái niệm & tiêu chí") },
    { id: 'S-T05', name: t("Quy trình"), desc: t("Trình tự bước có thứ tự") },
    { id: 'S-T06', name: t("Bảng biểu"), desc: t("Dữ liệu bảng & chú thích") },
    { id: 'S-T07', name: t("Ví dụ"), desc: t("Tình huống, áp dụng & kết quả") },
    { id: 'S-T08', name: t("Tổng kết"), desc: t("Ý chính cuối chương") },
  ]);
</script>

{#if spec === 'POP-06' || spec === 'POP-06-folder' || spec === 'POP-06-invalid'}
  <ModalDialog closeDisabled={submitting}
    title={spec === 'POP-06-folder' ? t("Tạo thư mục") : t("Tạo chủ đề")}
    width={480}
    popId="POP-06"
    {inlinePreview}
    onClose={onClose}
  >
    <Input
      label={spec === 'POP-06-folder' ? t("Tên thư mục") : t("Tên chủ đề")}
      required
      bind:value={createName}
      placeholder={spec === 'POP-06-folder' ? t("Ví dụ: Công nghệ") : t("Ví dụ: Kiến trúc hệ thống")}
      error={spec === 'POP-06-invalid' ? t("Tên không được để trống hoặc trùng tên đã tồn tại.") : undefined}
    />
    {#if spec !== 'POP-06-folder'}
      <Textarea label={t("Mô tả (không bắt buộc)")} bind:value={createDesc} placeholder={t("Mô tả ngắn về phạm vi chủ đề…")} rows={3} />
      <Select label={t("Thư mục")} bind:value={folderId} options={folderOpts} />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button
        variant="primary"
        disabled={submitting || spec === 'POP-06-invalid' || createName.trim().length === 0}
        onclick={() => onConfirm?.({ name: createName, description: createDesc, folderId })}
      >
        {t("Tạo")}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-07' || spec === 'POP-07-source'}
  <ContextMenu
    popId="POP-07"
    items={spec === 'POP-07-source'
      ? [
          { id: 'ext', label: t("Mở ngoài ứng dụng"), onSelect: () => onConfirm?.() },
          { id: 're', label: t("Tổng hợp lại"), onSelect: () => onConfirm?.() },
          { id: 'exp', label: t("Xuất bản gốc"), onSelect: () => onConfirm?.() },
          { id: 'det', label: t("Gỡ liên kết nguồn"), destructive: true, separatorBefore: true, onSelect: () => onConfirm?.() },
        ]
      : [
          { id: 'open', label: t("Mở chi tiết"), onSelect: () => onConfirm?.() },
          { id: 'study', label: t("Học tiếp"), onSelect: () => onConfirm?.() },
          { id: 'edit', label: t("Chỉnh sửa thông tin"), separatorBefore: true, onSelect: () => onConfirm?.() },
          { id: 'move', label: t("Di chuyển"), onSelect: () => onConfirm?.() },
          { id: 'dup', label: t("Nhân bản"), onSelect: () => onConfirm?.() },
          { id: 're', label: t("Tổng hợp lại"), onSelect: () => onConfirm?.() },
          { id: 'exp', label: t("Xuất kiến thức"), onSelect: () => onConfirm?.() },
          { id: 'del', label: t("Xóa chủ đề"), destructive: true, separatorBefore: true, onSelect: () => onConfirm?.() },
        ]}
    onClose={onClose}
  />
{:else if spec === 'POP-08' || spec === 'POP-08-folder'}
  <ModalDialog closeDisabled={submitting}
    title={spec === 'POP-08-folder' ? t("Đổi tên thư mục") : t("Sửa thông tin chủ đề")}
    width={480}
    popId="POP-08"
    {inlinePreview}
    onClose={onClose}
  >
    <Input label={t("Tên")} required bind:value={nameInput} />
    {#if spec === 'POP-08'}
      <Textarea label={t("Mô tả")} bind:value={descInput} rows={3} />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button variant="primary" disabled={submitting || !nameInput.trim()} onclick={() => onConfirm?.({ name: nameInput, description: descInput })}>
        {t("Lưu")}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-09'}
  <ModalDialog closeDisabled={submitting} title={t("Di chuyển chủ đề")} width={420} popId="POP-09" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">
      {t("Chọn thư mục đích cho")} <strong>{bulkCount > 1 ? (isEn ? `${bulkCount} selected topics` : `${bulkCount} chủ đề đã chọn`) : (targetTopic?.title ?? t("chủ đề này"))}</strong>.
    </p>
    <Select label={t("Thư mục đích")} bind:value={folderId} options={folderOpts} />
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button variant="primary" disabled={submitting} onclick={() => onConfirm?.({ folderId })}>{t("Di chuyển")}</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-10'}
  <ModalDialog closeDisabled={submitting} title={t("Nhân bản chủ đề")} width={480} popId="POP-10" {inlinePreview} onClose={onClose}>
    <Input label={t("Tên bản sao")} required bind:value={copyTitleInput} />
    <Select label={t("Thư mục")} bind:value={folderId} options={folderOpts} />
    <p class="t-caption">{t("Bản sao giữ nội dung kiến thức và nguồn, không sao chép tiến độ hoặc lịch FSRS.")}</p>
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button variant="primary" disabled={submitting || !copyTitleInput.trim()} onclick={() => onConfirm?.({ name: copyTitleInput, folderId })}>{t("Tạo bản sao")}</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-11' || spec === 'POP-11-folder'}
  <ConfirmDialog busy={submitting}
    title={pop11Title}
    description={pop11Description}
    impactItems={pop11Impacts}
    confirmDisabled={isTauriRuntime() && !inlinePreview && !pop11IsFolder && (deleteImpactLoading || !deleteImpactCounts || deleteImpactError)}
    confirmLabel={pop11ConfirmLabel}
    cancelLabel={t("Hủy")}
    destructive
    width={480}
    popId="POP-11"
    {inlinePreview}
    onCancel={onClose}
    onConfirm={() => onConfirm?.()}
  />
{:else if spec === 'POP-12'}
  {@const targetSource =
    targetTopic?.sources.find((s) => s.id === targetSourceId) ?? targetTopic?.sources[0]}
  <ConfirmDialog busy={submitting}
    title={t("Gỡ liên kết nguồn?")}
    description={isEn
      ? `Detach ${targetSource?.filename ?? 'the source document'} from this topic. The saved source is retained while knowledge or history still references it.`
      : `Gỡ liên kết ${targetSource?.filename ?? 'tài liệu nguồn'} khỏi chủ đề này. Bản lưu nguồn vẫn được giữ nếu còn tham chiếu từ kiến thức hoặc lịch sử.`}
    confirmLabel={t("Gỡ liên kết")}
    cancelLabel={t("Hủy")}
    destructive
    width={420}
    popId="POP-12"
    {inlinePreview}
    onCancel={onClose}
    onConfirm={() => onConfirm?.({ sourceId: targetSource?.id ?? targetSourceId ?? null })}
  />
{:else if spec === 'POP-13'}
  <ModalDialog closeDisabled={submitting} title={t("Đổi template Slide")} width={520} popId="POP-13" {inlinePreview} onClose={onClose}>
    <div class="lp-tpl-grid">
      {#each SLIDE_TEMPLATES as t (t.id)}
        <button
          type="button"
          class="lp-tpl-card"
          class:lp-tpl-card--active={selectedTemplate === t.id}
          title={t.desc}
          onclick={() => (selectedTemplate = t.id)}
        >
          <span class="lp-tpl-head">
            <span class="lp-tpl-name">{t.name}</span>
            <span class="lp-tpl-id">{t.id}</span>
          </span>
          <span class="lp-tpl-line"></span>
          <span class="lp-tpl-line lp-tpl-line--short"></span>
          <span class="lp-tpl-bar"></span>
        </button>
      {/each}
    </div>
    <p class="t-caption t-text-muted">{t("Giữ dữ liệu gốc. Trường không tương thích được giữ để chỉnh lại.")}</p>
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button variant="primary" disabled={submitting} onclick={() => onConfirm?.({ templateId: selectedTemplate })}>{t("Áp dụng")}</Button>
    {/snippet}
  </ModalDialog>
{:else if spec.startsWith('POP-14')}
  <ModalDialog closeDisabled={submitting} title={t("Chỉnh sửa Flashcard")} width={480} popId="POP-14" {inlinePreview} onClose={onClose}>
    <Select
      label={spec === 'POP-14-invalid' ? t("Loại") : t("Loại thẻ")}
      value={fcType}
      onchange={changeFlashcardTemplate}
      options={[
        { value: 'F-T01', label: t("Hỏi đáp (F-T01)") },
        { value: 'F-T02', label: t("Thuật ngữ (F-T02)") },
        { value: 'F-T03', label: t("Điền khuyết (F-T03)") },
      ]}
    />
    <Input
      label={spec === 'POP-14-invalid' ? t("Mặt trước") : fcType === 'F-T02' ? t("Thuật ngữ") : fcType === 'F-T03' ? t("Câu có ô trống") : t("Mặt trước (Câu hỏi)")}
      bind:value={fcFront}
      placeholder={t("Nhập nội dung mặt trước…")}
    />
    {#if fcType === 'F-T03'}
      {#each orderedClozeBlanks as { id, answer } (id)}
        <Textarea
          label={fcBlankIds.length === 1 ? t("Mặt sau (Đáp án)") : (isEn ? `Answer (${id})` : `Đáp án (${id})`)}
          value={answer}
          oninput={(value) => setClozeAnswer(id, value)}
          placeholder={t("Nhập đáp án…")}
          rows={fcBlankIds.length === 1 ? 3 : 2}
        />
      {/each}
      {#if fcClozeError}<p class="lp-err" role="status">{fcClozeError}</p>{/if}
    {:else}
      <Textarea
        label={fcType === 'F-T02' ? t("Định nghĩa") : spec === 'POP-14-invalid' ? t("Mặt sau") : t("Mặt sau (Đáp án)")}
        bind:value={fcBack}
        placeholder={t("Nhập nội dung mặt sau…")}
        error={spec === 'POP-14-invalid' ? t("Cần nhập đáp án hợp lệ.") : undefined}
        rows={spec === 'POP-14-invalid' ? 2 : 3}
      />
    {/if}
    {#if spec !== 'POP-14-invalid'}
      <Textarea
        label={fcType === 'F-T02' ? t("Phân biệt / Giải thích") : t("Giải thích")}
        bind:value={fcExplain}
        placeholder={t("Nhập giải thích (không bắt buộc)…")}
        rows={2}
      />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      {#if spec !== 'POP-14-invalid' && (!isTauriRuntime() || initialValues?.entityId)}
        <Button variant="secondary" disabled={submitting || fcUnresolvedTransfer || !!fcDraftClozeError} onclick={() => submitFlashcard(true)}>{t("Lưu nháp")}</Button>
      {/if}
      <Button variant="primary" disabled={submitting || spec === 'POP-14-invalid' || fcUnresolvedTransfer || !!fcClozeError || !fcFront.trim() || (fcType !== 'F-T03' && !fcBack.trim())} onclick={() => submitFlashcard()}>
        {spec === 'POP-14-invalid' ? t("Lưu") : t("Áp dụng")}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec.startsWith('POP-15')}
  <ModalDialog closeDisabled={submitting} title={t("Chỉnh sửa Q&A")} width={560} popId="POP-15" {inlinePreview} onClose={onClose}>
    <Select
      label={t("Loại câu")}
      bind:value={qaType}
      options={[
        { value: 'Q-T01', label: t("Trắc nghiệm") },
        { value: 'Q-T02', label: t("Đúng / Sai") },
        { value: 'Q-T03', label: t("Tự luận") },
        { value: 'Q-T04', label: t("Điền từ") },
      ]}
    />
    <Input label={t("Câu hỏi")} bind:value={qaQuestion} placeholder={t("Nhập câu hỏi…")} />

    {#if qaType === 'Q-T02'}
      <div class="lp-stack">
        <Radio
          name="qa-tf"
          value="true"
          label={t("Đáp án đúng: Đúng")}
          checked={qaCorrectBoolean}
          onchange={() => (qaCorrectBoolean = true)}
        />
        <Radio
          name="qa-tf"
          value="false"
          label={t("Đáp án đúng: Sai")}
          checked={!qaCorrectBoolean}
          onchange={() => (qaCorrectBoolean = false)}
        />
      </div>
    {:else if qaType === 'Q-T03'}
      <Textarea label={t("Đáp án tham khảo / rubric")} bind:value={qaRefAnswer} placeholder={t("Nhập đáp án tham khảo…")} rows={2} />
      <p class="t-caption t-text-muted">{t("Tự đối chiếu, không chấm bằng AI")}</p>
    {:else if qaType === 'Q-T04'}
      {#if qaBlankIds.length > 1}
        <p class="t-caption t-text-muted">{t("Câu hỏi có")} {qaBlankIds.length} {t("ô trống. Mỗi ô cần một đáp án hợp lệ riêng.")}</p>
        {#each qaBlankIds as _id, index (index)}
          <Input
            label={(isEn ? `Answer for blank ${index + 1}` : `Đáp án ô trống ${index + 1}`)}
            placeholder={t("Nhập đáp án hợp lệ…")}
            value={qaClozeAccepted[index] ?? ''}
            oninput={(value) => {
              const next = qaBlankIds.map((_, i) =>
                i === index ? value : (qaClozeAccepted[i] ?? ''),
              );
              qaClozeAccepted = next;
              qaClozeAnswer = next[0] ?? '';
            }}
          />
        {/each}
      {:else}
        <Input
          label={t("Đáp án hợp lệ")}
          value={qaClozeAnswer}
          oninput={(v) => {
            qaClozeAnswer = v;
            qaClozeAccepted = [v];
          }}
          placeholder={t("Nhập đáp án hợp lệ…")}
        />
        <p class="t-caption t-text-muted">{t("Dùng")} <code>{'{{blank:b1}}'}</code> {t("trong câu hỏi hoặc hệ thống tự thêm ô trống.")}</p>
      {/if}
      {#if qaHasDuplicateBlankIds}
        <p class="lp-err">{t("Mã ô trống")} <code>{'{{blank:...}}'}</code> {t("không được trùng nhau (ví dụ: dùng b1, b2).")}</p>
      {/if}
    {:else if spec === 'POP-15-invalid'}
      <div class="lp-quote">○ A. {qaOptions[0] || t("Thông tin ngữ cảnh")}</div>
    {:else}
      <div class="lp-stack">
        {#each qaOptions as optText, idx (idx)}
          {@const letter = String.fromCharCode(65 + idx)}
          <div class="lp-opt-row">
            <div class="lp-opt-row__input">
              <Input
                label={t(`Phương án ${letter}`)}
                value={optText}
                oninput={(v) => {
                  qaOptions = qaOptions.map((o, i) => (i === idx ? v : o));
                  if (idx === qaCorrectIndex && !v.trim()) qaCorrectIndex = null;
                }}
                placeholder={t(`Nhập phương án ${letter}…`)}
              />
            </div>
            <Radio
              name="qa-correct"
              label={t(`Đúng (${letter})`)}
              checked={qaCorrectIndex === idx}
              disabled={!optText.trim()}
              onchange={() => (qaCorrectIndex = qaOptions[idx]?.trim() ? idx : null)}
            />
            {#if qaOptions.length > 2}
              <Button
                variant="ghost"
                size="sm"
                onclick={() => {
                  qaOptions = qaOptions.filter((_, i) => i !== idx);
                  qaOptionIds = qaOptionIds.filter((_, i) => i !== idx);
                  if (qaCorrectIndex === idx) qaCorrectIndex = null;
                  else if (qaCorrectIndex !== null && idx < qaCorrectIndex) qaCorrectIndex--;
                }}
              >
                {t("Xóa")}
              </Button>
            {/if}
          </div>
        {/each}
        {#if qaOptions.length < 4}
          <div>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => { qaOptions = [...qaOptions, '']; qaOptionIds = [...qaOptionIds, null]; }}
            >
              {t("+ Thêm phương án")}
            </Button>
          </div>
        {/if}
      </div>
    {/if}

    {#if spec !== 'POP-15-invalid'}
      <Textarea label={t("Giải thích")} bind:value={qaExplain} placeholder={t("Nhập giải thích (không bắt buộc)…")} rows={2} />
    {/if}
    {#if spec === 'POP-15-invalid'}
      <p class="lp-err">{t("Cần ít nhất hai phương án và đúng một đáp án chuẩn.")}</p>
    {:else if qaChoiceError}
      <p class="lp-err" role="status">{qaChoiceError}</p>
    {/if}

    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      {#if spec !== 'POP-15-invalid' && (!isTauriRuntime() || initialValues?.entityId)}
        <Button
          variant="secondary"
          disabled={submitting}
          onclick={() =>
            onConfirm?.({
              draft: true,
              templateId: qaType,
              question: qaQuestion,
              explanation: qaExplain,
              correctBoolean: qaCorrectBoolean,
              refAnswer: qaRefAnswer,
              clozeAnswer: qaClozeAnswer,
              clozeAccepted: qaClozeAccepted,
              options: qaOptions,
              optionIds: qaOptionIds,
              correctIndex: qaCorrectIndex,
            })}
        >
          {t("Lưu nháp")}
        </Button>
      {/if}
      <Button variant="primary" disabled={submitting || spec === 'POP-15-invalid' || !qaQuestion.trim() || qaHasDuplicateBlankIds || qaHasEmptyBlankAnswer || qaHasEmptyRefAnswer || !!qaChoiceError} onclick={() => onConfirm?.({ templateId: qaType, question: qaQuestion, explanation: qaExplain, correctBoolean: qaCorrectBoolean, refAnswer: qaRefAnswer, clozeAnswer: qaClozeAnswer, clozeAccepted: qaClozeAccepted, options: qaOptions, optionIds: qaOptionIds, correctIndex: qaCorrectIndex })}>
        {spec === 'POP-15-invalid' ? t("Lưu") : t("Áp dụng")}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec.startsWith('POP-16')}
  <ModalDialog closeDisabled={submitting} title={t("Chỉnh sửa dữ liệu game")} width={560} popId="POP-16" {inlinePreview} onClose={onClose}>
    <Select
      label={t("Loại Mini Game")}
      bind:value={gameType}
      options={[
        { value: 'G-T01', label: t("Ghép cặp (G-T01)") },
        { value: 'G-T02', label: t("Sắp xếp quy trình (G-T02)") },
        { value: 'G-T03', label: t("Tìm đáp án (G-T03)") },
        { value: 'G-T04', label: t("Hoàn thiện kiến thức (G-T04)") },
      ]}
    />
    {#if spec === 'POP-16-invalid'}
      <p class="lp-err">{t("Cần tối thiểu 2 cặp thuật ngữ — định nghĩa phân biệt được để tạo vòng chơi hợp lệ.")}</p>
    {:else}
      <Textarea
        label={gameType === 'G-T02'
          ? t("Các bước theo thứ tự (Tên bước | Nội dung)")
          : gameType === 'G-T03'
            ? t("Câu hỏi & đáp án (Dòng 1: Câu hỏi | Đáp án đúng; dòng sau: Nhãn | Phương án nhiễu)")
            : gameType === 'G-T04'
              ? t("Cặp từ (Câu | Từ cần điền)")
              : t("Danh sách cặp (Thuật ngữ | Định nghĩa)")}
        bind:value={gameInput}
        rows={5}
      />
      <p class="t-caption t-text-muted">
        {#if gameType === 'G-T04'}
          {t("Nhập một dòng, phân tách câu và từ cần điền bằng dấu")} <code>|</code>.
        {:else}
          {t("Mỗi dòng là một cặp, phân tách bằng dấu")} <code>|</code>{t(". Cần tối thiểu 2 dòng.")}
        {/if}
      </p>
      {#if gameValidationError}
        <p class="lp-err" role="status">{gameValidationError}</p>
      {/if}
    {/if}
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button variant="primary" disabled={submitting || spec === 'POP-16-invalid' || !!gameValidationError} onclick={() => onConfirm?.({ templateId: gameType, raw: gameInput })}>
        {t("Lưu")}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-17'}
  <ModalDialog closeDisabled={submitting} title={t("Tham chiếu nguồn")} width={420} popId="POP-17" {inlinePreview} onClose={onClose}>
    {#if sourceOpts.length === 0}
      <p class="lp-desc">{t("Chủ đề này chưa có tài liệu nguồn khả dụng.")}</p>
    {:else}
      <Select label={t("Tài liệu nguồn")} bind:value={sourceRefId} options={sourceOpts} disabled={submitting} />
      {#if selectedSource?.format === 'pdf'}
        <Input label={t("Trang")} bind:value={sourcePage} disabled={submitting} required />
      {:else if selectedSource?.format === 'json'}
        <Input label="JSON Pointer" bind:value={sourcePointer} disabled={submitting}
          hint={t("Để trống để chọn toàn bộ tài liệu JSON.")} />
      {:else if sourceBlocksLoading}
        <p role="status">{t("Đang tải các đoạn nguồn…")}</p>
      {:else if sourceBlocksError || sourceBlocks.length === 0}
        <p role="status">{t("Không có đoạn nguồn khả dụng.")}</p>
      {:else}
        <Select label={t("Đoạn nguồn")} bind:value={sourceBlockId} disabled={submitting}
          options={[{ value: '', label: t("Chọn đoạn nguồn") }, ...sourceBlocks.flatMap(({ locator, preview }) =>
            locator.kind === 'text_block' ? [{ value: locator.block_id, label: `${locator.block_id} · ${preview}` }] : [])]} />
      {/if}
      <Textarea label={t("Đoạn trích (không bắt buộc)")} bind:value={sourceQuote} disabled={submitting} rows={2} />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button
        variant="primary"
        disabled={submitting || !selectedSource || !sourceLocator}
        onclick={() => {
          if (!selectedSource || !sourceLocator) return;
          onConfirm?.({ selection: {
            source_version_id: selectedSource.id, locator: sourceLocator, quote: sourceQuote || null,
          } });
        }}
      >
        {t("Chọn tham chiếu")}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-18'}
  <ModalDialog closeDisabled={submitting} title={t("Tổng hợp lại kiến thức")} width={520} popId="POP-18" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">
      {t("Tạo đề xuất cập nhật cho")} <strong>{targetTopic?.title ?? t("chủ đề này")}</strong> {t("từ tài liệu nguồn hiện có. Nội dung người dùng đã chỉnh sửa và tiến độ học vẫn được bảo vệ.")}
    </p>
    <div class="lp-stack">
      <Checkbox bind:checked={reprocSlides} label={t("Bài học & Slide")} />
      <Checkbox bind:checked={reprocPractice} label="Flashcard, Q&A & Mini Game" />
    </div>
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button
        variant="primary"
        disabled={submitting || (!reprocSlides && !reprocPractice)}
        onclick={() => onConfirm?.({ reprocSlides, reprocPractice, sourceId: targetSourceId ?? null })}
      >
        {t("Bắt đầu")}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-19'}
  <ModalDialog closeDisabled={submitting} title={t("Thay đổi nội dung kiến thức")} width={480} popId="POP-19" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">
      {t("Thay đổi ngữ nghĩa sẽ đánh dấu bài học cần xem lại và tạm khóa các mục ôn liên quan cho đến khi đọc phần cập nhật. Lịch sử cũ được giữ nguyên.")}
    </p>
    <div class="lp-quote">
      {t("Nội dung sẽ được lưu thành phiên bản mới; lịch sử ôn tập cũ vẫn được giữ nguyên.")}
    </div>
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Hủy")}</Button>
      <Button variant="secondary" disabled={submitting} onclick={() => onConfirm?.({ review: true })}>{t("Xem lại")}</Button>
      <Button variant="primary" disabled={submitting} onclick={() => onConfirm?.()}>{t("Lưu áp dụng")}</Button>
    {/snippet}
  </ModalDialog>
{:else}
  <ModalDialog closeDisabled={submitting} title={t("Có thay đổi chưa lưu")} width={420} popId="POP-20" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">{t("Nội dung đang chỉnh sửa chưa được lưu. Lưu nháp để giữ thay đổi hoặc ở lại để tiếp tục.")}</p>
    {#snippet footer()}
      <Button variant="secondary" disabled={submitting} onclick={onClose}>{t("Ở lại")}</Button>
      <Button variant="secondary" disabled={submitting} onclick={() => onConfirm?.({ discard: true })}>{t("Bỏ")}</Button>
      <Button variant="primary" disabled={submitting} onclick={() => onConfirm?.({ saveDraft: true })}>{t("Lưu nháp và thoát")}</Button>
    {/snippet}
  </ModalDialog>
{/if}

<style>
  .lp-desc {
    font-size: var(--text-body);
    color: var(--muted);
    line-height: 1.5;
  }

  .lp-desc strong {
    color: var(--text);
  }

  .lp-stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .lp-opt-row {
    display: flex;
    align-items: flex-end;
    gap: 10px;
  }

  .lp-opt-row__input {
    flex: 1;
    min-width: 0;
  }

  .lp-tpl-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .lp-tpl-card {
    padding: 9px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    display: flex;
    flex-direction: column;
    align-items: stretch;
    text-align: left;
    gap: 5px;
  }

  .lp-tpl-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 4px;
  }

  .lp-tpl-line {
    height: 2px;
    border-radius: 1px;
    background: var(--muted);
    opacity: 0.45;
  }

  .lp-tpl-line--short {
    width: 78%;
  }

  .lp-tpl-bar {
    height: 8px;
    border-radius: 3px;
    background: var(--warm);
    margin-top: 2px;
  }

  .lp-tpl-card--active {
    background: var(--active);
    border-color: var(--accent);
  }

  .lp-tpl-id {
    font-size: var(--text-micro);
    font-weight: 600;
    color: var(--accent);
  }

  .lp-tpl-name {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--text);
  }

  .lp-err {
    font-size: var(--text-caption);
    color: var(--error);
  }

  .lp-quote {
    padding: 12px;
    background: var(--warm);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    font-size: var(--text-body-sm);
    color: var(--text);
  }
</style>
