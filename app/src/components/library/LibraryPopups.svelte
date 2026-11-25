<script lang="ts">
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import ConfirmDialog from '../primitives/ConfirmDialog.svelte';
  import ContextMenu from '../primitives/ContextMenu.svelte';
  import Button from '../primitives/Button.svelte';
  import Input from '../primitives/Input.svelte';
  import Textarea from '../primitives/Textarea.svelte';
  import Select from '../primitives/Select.svelte';
  import Checkbox from '../primitives/Checkbox.svelte';
  import Radio from '../primitives/Radio.svelte';
  import type { FolderItem, TopicItem } from '../../lib/types/domain';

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
    bulkCount?: number;
    inlinePreview?: boolean;
    onConfirm?: (payload?: Record<string, unknown>) => void;
    onClose: () => void;
  }

  let {
    spec,
    folders,
    targetTopic = null,
    targetFolder = null,
    bulkCount = 0,
    inlinePreview = false,
    onConfirm,
    onClose,
  }: Props = $props();

  let createName = $state('');
  let createDesc = $state('');
  let nameInput = $state('AI & Prompt');
  let descInput = $state('Kiến thức nền tảng và kỹ thuật ứng dụng.');
  let copyTitleInput = $state('AI & Prompt (Bản sao)');
  let folderId = $state('folder-unclassified');
  let selectedTemplate = $state('S-T03');
  let fcFront = $state('Prompt là gì?');
  let fcBack = $state('Chỉ dẫn đầu vào giúp định hướng mô hình AI tạo kết quả.');
  let qaQuestion = $state('Context có vai trò gì?');
  let qaExplain = $state('Context cung cấp thông tin nền.');
  let qaTfTrue = $state(false);
  let qaFreeRef = $state('Thông tin nền; yêu cầu; phạm vi.');
  let qaClozeAns = $state('Prompt');
  let gameInput = $state('Prompt | Chỉ dẫn cho AI\nContext | Thông tin ngữ cảnh\nOutput | Kết quả đầu ra');
  let reprocSlides = $state(true);
  let reprocPractice = $state(true);

  $effect(() => {
    if (folders.length > 0 && !folders.some((f) => f.id === folderId)) {
      folderId = folders[0].id;
    }
    if (targetTopic) {
      if (spec === 'POP-08') {
        nameInput = targetTopic.title;
        descInput = targetTopic.description || '';
      } else if (spec === 'POP-10') {
        copyTitleInput = `${targetTopic.title} (Bản sao)`;
        folderId = targetTopic.folderId;
      }
    }
    if (spec === 'POP-08-folder' && targetFolder) {
      nameInput = targetFolder.name;
    }
  });

  const folderOpts = $derived(folders.map((f) => ({ value: f.id, label: f.name })));

  function fcTypeFor(s: LibraryPopupSpec): string {
    if (s === 'POP-14-term') return 'F-T02';
    if (s === 'POP-14-cloze') return 'F-T03';
    return 'F-T01';
  }

  function fcFrontLabelFor(s: LibraryPopupSpec): string {
    if (s === 'POP-14-term') return 'Thuật ngữ';
    if (s === 'POP-14-cloze') return 'Câu có ô trống';
    return 'Mặt trước (Câu hỏi)';
  }

  function fcFrontValueFor(s: LibraryPopupSpec): string {
    if (s === 'POP-14-term') return 'Context';
    if (s === 'POP-14-cloze') return 'Kết quả đầu ra gọi là {{blank:b1}}.';
    return fcFront;
  }

  function qaTypeFor(s: LibraryPopupSpec): string {
    if (s === 'POP-15-tf') return 'Q-T02';
    if (s === 'POP-15-free') return 'Q-T03';
    if (s === 'POP-15-cloze') return 'Q-T04';
    return 'Q-T01';
  }

  function gameTypeFor(s: LibraryPopupSpec): string {
    if (s === 'POP-16-order') return 'G-T02';
    if (s === 'POP-16-find') return 'G-T03';
    if (s === 'POP-16-complete') return 'G-T04';
    return 'G-T01';
  }

  const pop11IsFolder = $derived(spec === 'POP-11-folder');
  const pop11Title = $derived(
    pop11IsFolder ? 'Xóa thư mục?' : bulkCount > 1 ? `Xóa ${bulkCount} chủ đề?` : 'Xóa chủ đề?',
  );
  const pop11Description = $derived.by(() => {
    if (pop11IsFolder) {
      const fName = targetFolder?.name ?? 'Công nghệ';
      const cnt = targetFolder?.topicCount ?? 2;
      return `Thư mục ${fName} sẽ bị xóa. ${cnt} chủ đề bên trong sẽ được chuyển an toàn về Chưa phân loại.`;
    }
    if (bulkCount > 1) {
      return `${bulkCount} chủ đề đã chọn cùng toàn bộ nội dung học và lịch ôn liên quan sẽ bị xóa vĩnh viễn. File gốc ngoài ứng dụng không bị ảnh hưởng.`;
    }
    const tName = targetTopic?.title ?? 'AI & Prompt';
    return `Chủ đề ${tName} cùng toàn bộ nội dung học và lịch ôn liên quan sẽ bị xóa vĩnh viễn. File gốc ngoài ứng dụng không bị ảnh hưởng.`;
  });
  const pop11Impacts = $derived.by(() => {
    if (pop11IsFolder) return [];
    if (targetTopic && bulkCount <= 1) {
      const slideTotal = targetTopic.chapters.reduce(
        (s, c) => s + c.lessons.reduce((ls, l) => ls + l.slideCount, 0),
        0,
      );
      return [
        `${targetTopic.chapters.length} chương · ${targetTopic.validLessons} bài học · ${slideTotal} Slide`,
        `${targetTopic.flashcards.length} Flashcard · ${targetTopic.questions.length} câu Q&A · ${(targetTopic.games ?? []).length} bộ Mini Game`,
      ];
    }
    return ['3 chương · 9 bài học · 15 Slide', '12 Flashcard · 10 câu Q&A · 3 bộ Mini Game'];
  });
  const pop11ConfirmLabel = $derived(pop11IsFolder ? 'Xóa thư mục' : 'Xóa chủ đề');

  const SLIDE_TEMPLATES = [
    { id: 'S-T01', name: 'Tổng quan', desc: 'Mục tiêu & phạm vi bài học' },
    { id: 'S-T02', name: 'Khái niệm', desc: 'Định nghĩa, diễn giải & ví dụ' },
    { id: 'S-T03', name: 'Danh sách', desc: 'Các ý trọng tâm đánh số' },
    { id: 'S-T04', name: 'So sánh', desc: 'Các cột khái niệm & tiêu chí' },
    { id: 'S-T05', name: 'Quy trình', desc: 'Trình tự bước có thứ tự' },
    { id: 'S-T06', name: 'Bảng biểu', desc: 'Dữ liệu bảng & chú thích' },
    { id: 'S-T07', name: 'Ví dụ', desc: 'Tình huống, áp dụng & kết quả' },
    { id: 'S-T08', name: 'Tổng kết', desc: 'Ý chính cuối chương' },
  ];
</script>

{#if spec === 'POP-06' || spec === 'POP-06-folder' || spec === 'POP-06-invalid'}
  <ModalDialog
    title={spec === 'POP-06-folder' ? 'Tạo thư mục' : 'Tạo chủ đề'}
    width={480}
    popId="POP-06"
    {inlinePreview}
    onClose={onClose}
  >
    <Input
      label={spec === 'POP-06-folder' ? 'Tên thư mục' : 'Tên chủ đề'}
      required
      bind:value={createName}
      placeholder={spec === 'POP-06-folder' ? 'Ví dụ: Công nghệ' : 'Ví dụ: Kiến trúc hệ thống'}
      error={spec === 'POP-06-invalid' ? 'Tên không được để trống hoặc trùng tên đã tồn tại.' : undefined}
    />
    {#if spec !== 'POP-06-folder'}
      <Textarea label="Mô tả (không bắt buộc)" bind:value={createDesc} placeholder="Mô tả ngắn về phạm vi chủ đề…" rows={3} />
      <Select label="Thư mục" bind:value={folderId} options={folderOpts} />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button
        variant="primary"
        disabled={spec === 'POP-06-invalid'}
        onclick={() => onConfirm?.({ name: createName, description: createDesc, folderId })}
      >
        Tạo
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-07' || spec === 'POP-07-source'}
  <ContextMenu
    popId="POP-07"
    items={spec === 'POP-07-source'
      ? [
          { id: 'ext', label: 'Mở ngoài ứng dụng', onSelect: () => onConfirm?.() },
          { id: 're', label: 'Tổng hợp lại', onSelect: () => onConfirm?.() },
          { id: 'exp', label: 'Xuất bản gốc', onSelect: () => onConfirm?.() },
          { id: 'det', label: 'Gỡ liên kết nguồn', destructive: true, separatorBefore: true, onSelect: () => onConfirm?.() },
        ]
      : [
          { id: 'open', label: 'Mở chi tiết', onSelect: () => onConfirm?.() },
          { id: 'study', label: 'Học tiếp', onSelect: () => onConfirm?.() },
          { id: 'edit', label: 'Chỉnh sửa thông tin', separatorBefore: true, onSelect: () => onConfirm?.() },
          { id: 'move', label: 'Di chuyển', onSelect: () => onConfirm?.() },
          { id: 'dup', label: 'Nhân bản', onSelect: () => onConfirm?.() },
          { id: 're', label: 'Tổng hợp lại', onSelect: () => onConfirm?.() },
          { id: 'exp', label: 'Xuất kiến thức', onSelect: () => onConfirm?.() },
          { id: 'del', label: 'Xóa chủ đề', destructive: true, separatorBefore: true, onSelect: () => onConfirm?.() },
        ]}
    onClose={onClose}
  />
{:else if spec === 'POP-08' || spec === 'POP-08-folder'}
  <ModalDialog
    title={spec === 'POP-08-folder' ? 'Đổi tên thư mục' : 'Sửa thông tin chủ đề'}
    width={480}
    popId="POP-08"
    {inlinePreview}
    onClose={onClose}
  >
    <Input label="Tên" required bind:value={nameInput} />
    {#if spec === 'POP-08'}
      <Textarea label="Mô tả" bind:value={descInput} rows={3} />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" onclick={() => onConfirm?.({ name: nameInput, description: descInput })}>
        Lưu
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-09'}
  <ModalDialog title="Di chuyển chủ đề" width={420} popId="POP-09" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">
      Chọn thư mục đích cho <strong>{bulkCount > 1 ? `${bulkCount} chủ đề đã chọn` : (targetTopic?.title ?? 'AI & Prompt')}</strong>.
    </p>
    <Select label="Thư mục đích" bind:value={folderId} options={folderOpts} />
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" onclick={() => onConfirm?.({ folderId })}>Di chuyển</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-10'}
  <ModalDialog title="Nhân bản chủ đề" width={480} popId="POP-10" {inlinePreview} onClose={onClose}>
    <Input label="Tên bản sao" required bind:value={copyTitleInput} />
    <Select label="Thư mục" bind:value={folderId} options={folderOpts} />
    <p class="t-caption">Bản sao giữ nội dung kiến thức và nguồn, không sao chép tiến độ hoặc lịch FSRS.</p>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" onclick={() => onConfirm?.({ name: copyTitleInput, folderId })}>Tạo bản sao</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-11' || spec === 'POP-11-folder'}
  <ConfirmDialog
    title={pop11Title}
    description={pop11Description}
    impactItems={pop11Impacts}
    confirmLabel={pop11ConfirmLabel}
    destructive
    width={480}
    popId="POP-11"
    {inlinePreview}
    onCancel={onClose}
    onConfirm={() => onConfirm?.()}
  />
{:else if spec === 'POP-12'}
  <ConfirmDialog
    title="Gỡ liên kết nguồn?"
    description="Gỡ liên kết {targetTopic?.sources[0]?.filename ?? 'Prompt.pdf'} khỏi chủ đề này. Bản lưu nguồn vẫn được giữ nếu còn tham chiếu từ kiến thức hoặc lịch sử."
    confirmLabel="Gỡ liên kết"
    destructive
    width={420}
    popId="POP-12"
    {inlinePreview}
    onCancel={onClose}
    onConfirm={() => onConfirm?.()}
  />
{:else if spec === 'POP-13'}
  <ModalDialog title="Đổi template Slide" width={520} popId="POP-13" {inlinePreview} onClose={onClose}>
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
    <p class="t-caption t-text-muted">Giữ dữ liệu gốc. Trường không tương thích được giữ để chỉnh lại.</p>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" onclick={() => onConfirm?.({ templateId: selectedTemplate })}>Áp dụng</Button>
    {/snippet}
  </ModalDialog>
{:else if spec.startsWith('POP-14')}
  <ModalDialog title="Chỉnh sửa Flashcard" width={480} popId="POP-14" {inlinePreview} onClose={onClose}>
    <Select
      label={spec === 'POP-14-invalid' ? 'Loại' : 'Loại thẻ'}
      value={fcTypeFor(spec)}
      options={[
        { value: 'F-T01', label: 'Hỏi đáp (F-T01)' },
        { value: 'F-T02', label: 'Thuật ngữ (F-T02)' },
        { value: 'F-T03', label: 'Điền khuyết (F-T03)' },
      ]}
    />
    <Input
      label={spec === 'POP-14-invalid' ? 'Mặt trước' : fcFrontLabelFor(spec)}
      value={fcFrontValueFor(spec)}
    />
    <Textarea
      label={spec === 'POP-14-term' ? 'Định nghĩa' : spec === 'POP-14-invalid' ? 'Mặt sau' : 'Mặt sau (Đáp án)'}
      value={spec === 'POP-14-invalid' ? '' : fcBack}
      error={spec === 'POP-14-invalid' ? 'Cần nhập đáp án hợp lệ.' : undefined}
      rows={spec === 'POP-14-invalid' ? 2 : 3}
    />
    {#if spec !== 'POP-14-invalid'}
      <Input label="Nguồn tham chiếu" value="Prompt.pdf · Trang 7" />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      {#if spec !== 'POP-14-invalid'}
        <Button variant="secondary" onclick={() => onConfirm?.({ draft: true })}>Lưu nháp</Button>
      {/if}
      <Button variant="primary" disabled={spec === 'POP-14-invalid'} onclick={() => onConfirm?.({ templateId: fcTypeFor(spec), front: fcFront, back: fcBack })}>
        {spec === 'POP-14-invalid' ? 'Lưu' : 'Áp dụng'}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec.startsWith('POP-15')}
  <ModalDialog title="Chỉnh sửa Q&A" width={560} popId="POP-15" {inlinePreview} onClose={onClose}>
    {#if spec === 'POP-15-invalid'}
      <Select
        label="Loại"
        value="Q-T01"
        options={[
          { value: 'Q-T01', label: 'Trắc nghiệm' },
          { value: 'Q-T02', label: 'Đúng / Sai' },
          { value: 'Q-T03', label: 'Tự luận' },
          { value: 'Q-T04', label: 'Điền từ' },
        ]}
      />
      <Input label="Câu hỏi" value="Context là gì?" />
      <div class="lp-opts">
        <div class="lp-opt-row">○ A. Thông tin ngữ cảnh</div>
        <p class="lp-err">Cần ít nhất hai phương án và đúng một đáp án chuẩn.</p>
      </div>
    {:else if spec === 'POP-15-free'}
      <Select label="Chương / bài" value="ch1-l2" options={[{ value: 'ch1-l2', label: 'Chương 1 · Bài 2' }]} />
      <Select
        label="Loại câu"
        value="Q-T03"
        options={[
          { value: 'Q-T01', label: 'Trắc nghiệm' },
          { value: 'Q-T02', label: 'Đúng / Sai' },
          { value: 'Q-T03', label: 'Tự luận' },
          { value: 'Q-T04', label: 'Điền từ' },
        ]}
      />
      <Textarea label="Câu hỏi" value="Giải thích vai trò của Context." rows={2} />
      <Textarea label="Đáp án tham khảo / rubric" value="Thông tin nền; yêu cầu; phạm vi." rows={2} />
      <Input label="Nguồn" value="Prompt.pdf · Trang 7" />
      <p class="t-caption t-text-muted">Tự đối chiếu, không chấm bằng AI</p>
    {:else if spec === 'POP-15-cloze'}
      <Select label="Chương / bài" value="ch1-l1" options={[{ value: 'ch1-l1', label: 'Chương 1 · Bài 1' }]} />
      <Select
        label="Loại câu"
        value="Q-T04"
        options={[
          { value: 'Q-T01', label: 'Trắc nghiệm' },
          { value: 'Q-T02', label: 'Đúng / Sai' },
          { value: 'Q-T03', label: 'Tự luận' },
          { value: 'Q-T04', label: 'Điền từ' },
        ]}
      />
      <Textarea label="Câu hỏi" value="____ là chỉ dẫn cung cấp cho AI." rows={2} />
      <Input label="Đáp án hợp lệ" value="Prompt" />
      <Input label="Nguồn" value="Prompt.pdf · Trang 3" />
    {:else}
      <Select label="Chương / bài" value="ch1-l2" options={[{ value: 'ch1-l2', label: 'Chương 1 · Bài 2' }]} />
      <Select
        label="Loại câu"
        value={qaTypeFor(spec)}
        options={[
          { value: 'Q-T01', label: 'Trắc nghiệm' },
          { value: 'Q-T02', label: 'Đúng / Sai' },
          { value: 'Q-T03', label: 'Tự luận' },
          { value: 'Q-T04', label: 'Điền từ' },
        ]}
      />
      <Input label="Câu hỏi" bind:value={qaQuestion} />

      {#if spec === 'POP-15-tf'}
        <div class="lp-stack">
          <Radio name="qa-tf" label="Đáp án đúng: Đúng" checked={false} />
          <Radio name="qa-tf" label="Đáp án đúng: Sai" checked={true} />
        </div>
      {:else}
        <div class="lp-opts">
          <div class="lp-opt-row">○ A. Lưu dữ liệu</div>
          <div class="lp-opt-row lp-opt-row--active">● B. Cung cấp ngữ cảnh</div>
        </div>
      {/if}

      <Textarea label="Giải thích" bind:value={qaExplain} rows={2} />
      <Input label="Nguồn" value="Prompt.pdf · Trang 7" />
    {/if}

    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      {#if spec !== 'POP-15-invalid'}
        <Button variant="secondary" onclick={() => onConfirm?.({ draft: true })}>Lưu nháp</Button>
      {/if}
      <Button variant="primary" disabled={spec === 'POP-15-invalid'} onclick={() => onConfirm?.({ templateId: qaTypeFor(spec), question: qaQuestion, explanation: qaExplain, correctBoolean: qaTfTrue, refAnswer: qaFreeRef, clozeAnswer: qaClozeAns })}>
        {spec === 'POP-15-invalid' ? 'Lưu' : 'Áp dụng'}
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec.startsWith('POP-16')}
  <ModalDialog title="Chỉnh sửa dữ liệu game" width={560} popId="POP-16" {inlinePreview} onClose={onClose}>
    <Select
      label="Loại Mini Game"
      value={gameTypeFor(spec)}
      options={[
        { value: 'G-T01', label: 'Ghép cặp (G-T01)' },
        { value: 'G-T02', label: 'Sắp xếp quy trình (G-T02)' },
        { value: 'G-T03', label: 'Tìm đáp án (G-T03)' },
        { value: 'G-T04', label: 'Hoàn thiện kiến thức (G-T04)' },
      ]}
    />
    {#if spec === 'POP-16-invalid'}
      <p class="lp-err">Cần tối thiểu 2 cặp thuật ngữ — định nghĩa phân biệt được để tạo vòng chơi hợp lệ.</p>
    {:else if spec === 'POP-16-order'}
      <Textarea label="Các bước theo thứ tự nguồn" value="1. Xác định mục tiêu\n2. Bổ sung ngữ cảnh\n3. Kiểm tra kết quả" rows={4} />
    {:else if spec === 'POP-16-find'}
      <Input label="Câu hỏi liên kết Q-T01" value="Thành phần nào cung cấp ngữ cảnh cho AI?" />
      <Input label="Đáp án đúng" value="Context" />
    {:else if spec === 'POP-16-complete'}
      <Input label="Câu hoàn thiện" value={'Kết quả đầu ra được gọi là {{blank:gb1}}.'} />
      <Input label="Nhóm từ lựa chọn" value="Prompt, Context, Output" />
    {:else}
      <Textarea label="Danh sách cặp (Thuật ngữ | Định nghĩa)" bind:value={gameInput} rows={4} />
    {/if}
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" disabled={spec === 'POP-16-invalid'} onclick={() => onConfirm?.({ templateId: gameTypeFor(spec), raw: gameInput })}>
        Lưu
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-17'}
  <ModalDialog title="Tham chiếu nguồn" width={420} popId="POP-17" {inlinePreview} onClose={onClose}>
    <Select label="Tài liệu nguồn" value="src-1" options={[{ value: 'src-1', label: 'Prompt.pdf (24 trang)' }, { value: 'src-2', label: 'Notes.md' }]} />
    <Input label="Trang / vị trí" value="Trang 7" />
    <div class="lp-quote">
      “Context provides background information to help the model understand the request.”
    </div>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Đóng</Button>
      <Button variant="primary" onclick={() => onConfirm?.()}>Chọn tham chiếu</Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-18'}
  <ModalDialog title="Tổng hợp lại kiến thức" width={520} popId="POP-18" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">
      Tạo đề xuất cập nhật cho <strong>{targetTopic?.title ?? 'AI & Prompt'}</strong> từ tài liệu nguồn hiện có. Nội dung người dùng đã chỉnh sửa và tiến độ học vẫn được bảo vệ.
    </p>
    <div class="lp-stack">
      <Checkbox bind:checked={reprocSlides} label="Bài học & Slide" />
      <Checkbox bind:checked={reprocPractice} label="Flashcard, Q&A & Mini Game" />
    </div>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="primary" disabled={!reprocSlides && !reprocPractice} onclick={() => onConfirm?.()}>
        Bắt đầu
      </Button>
    {/snippet}
  </ModalDialog>
{:else if spec === 'POP-19'}
  <ModalDialog title="Thay đổi nội dung kiến thức" width={480} popId="POP-19" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">
      Thay đổi ngữ nghĩa sẽ đánh dấu 1 bài cần học lại và tạm khóa 2 mục ôn liên quan cho đến khi đọc phần cập nhật. Lịch sử cũ được giữ nguyên.
    </p>
    <div class="lp-quote">
      Ảnh hưởng: Chương 1 · Bài 2 · 2 Flashcard · 1 câu Q&A
    </div>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Hủy</Button>
      <Button variant="secondary" onclick={() => onConfirm?.({ review: true })}>Xem lại</Button>
      <Button variant="primary" onclick={() => onConfirm?.()}>Lưu áp dụng</Button>
    {/snippet}
  </ModalDialog>
{:else}
  <ModalDialog title="Có thay đổi chưa lưu" width={420} popId="POP-20" {inlinePreview} onClose={onClose}>
    <p class="lp-desc">Nội dung đang chỉnh sửa chưa được lưu. Lưu nháp để giữ thay đổi hoặc ở lại để tiếp tục.</p>
    {#snippet footer()}
      <Button variant="secondary" onclick={onClose}>Ở lại</Button>
      <Button variant="secondary" onclick={() => onConfirm?.({ discard: true })}>Bỏ</Button>
      <Button variant="primary" onclick={() => onConfirm?.({ saveDraft: true })}>Lưu nháp và thoát</Button>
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

  .lp-opts {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .lp-opt-row {
    padding: 8px 12px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    font-size: var(--text-body-sm);
  }

  .lp-opt-row--active {
    background: var(--active);
    border-color: var(--accent);
    font-weight: 600;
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
