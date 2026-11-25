<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import Toggle from '../primitives/Toggle.svelte';

  export type AiPanelScenario =
    | 'default'
    | 'confirm'
    | 'download'
    | 'paused'
    | 'verify'
    | 'ready'
    | 'working'
    | 'detail'
    | 'both'
    | 'installed-off'
    | 'error'
    | 'incompatible';

  interface Props {
    scenario?: AiPanelScenario;
    compact?: boolean;
    onCancelDownload?: () => void;
    onDisableWhileWorking?: () => void;
    onDeleteModel?: (modelName: string) => void;
    onOpenModelFolder?: () => void;
    onCopyChecksum?: () => void;
  }

  let {
    scenario = 'default',
    compact = false,
    onCancelDownload,
    onDisableWhileWorking,
    onDeleteModel,
    onOpenModelFolder,
    onCopyChecksum,
  }: Props = $props();

  let localScenario = $state<AiPanelScenario>('default');
  let aiEnabled = $state(false);
  let showDetail06 = $state(false);
  let showSources = $state(false);

  $effect(() => {
    localScenario = scenario;
    aiEnabled =
      scenario === 'ready' ||
      scenario === 'working' ||
      scenario === 'detail' ||
      scenario === 'both';
    showDetail06 = scenario === 'detail';
  });

  const activeModelLabel = $derived.by(() => {
    if (
      localScenario === 'ready' ||
      localScenario === 'working' ||
      localScenario === 'detail' ||
      localScenario === 'both' ||
      localScenario === 'installed-off'
    ) {
      return 'Qwen3 0.6B';
    }
    return 'Chưa có model';
  });

  const model06Installed = $derived(
    localScenario === 'ready' ||
      localScenario === 'working' ||
      localScenario === 'detail' ||
      localScenario === 'both' ||
      localScenario === 'installed-off',
  );

  function handleToggleAi(next: boolean) {
    if (!next && localScenario === 'working') {
      onDisableWhileWorking?.();
      return;
    }
    aiEnabled = next;
    if (model06Installed) {
      localScenario = next ? 'ready' : 'installed-off';
    }
  }
</script>

<div class="ai-sec" class:ai-sec--compact={compact} data-testid="settings-ai">
  <header class="ai-head">
    <h1 class="k-page-title">AI Offline</h1>
    <p class="k-body-sm k-text-muted">Phân tích tài liệu ngay trên máy Mac.</p>
  </header>

  <section class="ai-group">
    <h2 class="ai-group__title">Sử dụng AI</h2>
    <div class="k-card ai-card">
      <div class="ai-row">
        <span>Tự động phân tích bằng AI</span>
        <Toggle
          ariaLabel="Tự động phân tích bằng AI"
          checked={aiEnabled}
          onchange={handleToggleAi}
        />
      </div>
      <div class="ai-row ai-row--bordered">
        <span>Model đang sử dụng</span>
        <span class="k-body-sm k-text-secondary">{activeModelLabel}</span>
      </div>
    </div>
  </section>

  <section class="ai-group">
    <h2 class="ai-group__title">Quản lý model</h2>
    <div class="k-card ai-card">
      <!-- Model 1: Qwen3 0.6B -->
      <div class="model-block">
        <div class="model-row">
          <div class="model-info">
            <div class="model-name">Qwen3 0.6B</div>
            <div class="k-caption k-text-muted">484 MB · Nhẹ · Q4_K_M</div>
          </div>

          <div class="model-actions">
            {#if localScenario === 'ready' || localScenario === 'detail' || localScenario === 'both'}
              <Button variant="ghost" size="sm" onclick={() => { showDetail06 = !showDetail06; }}>
                Đang chọn ⋯
              </Button>
            {:else if localScenario === 'working'}
              <Button variant="ghost" size="sm" onclick={() => { showDetail06 = !showDetail06; }}>
                Đang chạy ⋯
              </Button>
            {:else if localScenario === 'installed-off'}
              <Button variant="ghost" size="sm" onclick={() => { showDetail06 = !showDetail06; }}>
                Đã chọn · AI tắt ⋯
              </Button>
            {:else}
              <Button variant="secondary" size="sm" onclick={() => { localScenario = 'ready'; aiEnabled = true; }}>
                Tải xuống
              </Button>
            {/if}
          </div>
        </div>

        {#if showDetail06}
          <div class="model-expand" data-testid="model-detail-panel">
            <div class="model-expand__title">Thông tin chi tiết</div>
            <div class="model-kv"><span>Định dạng</span><span>GGUF · Q4_K_M</span></div>
            <div class="model-kv"><span>Nhà chuyển đổi</span><span>Bartowski</span></div>
            <div class="model-kv"><span>Runtime</span><span>llama.cpp</span></div>
            <div class="model-kv">
              <span>Revision và checksum</span>
              <Button variant="ghost" size="sm" onclick={onCopyChecksum}>Sao chép ›</Button>
            </div>
            <div class="model-expand__foot">
              <Button variant="ghost" size="sm" onclick={() => onDeleteModel?.('Qwen3 0.6B')}>
                Xóa model
              </Button>
            </div>
          </div>
        {/if}
      </div>

      <!-- Model 2: Qwen3 1.7B -->
      <div class="model-block model-block--bordered">
        <div class="model-row">
          <div class="model-info">
            <div class="model-name">Qwen3 1.7B</div>
            <div class="k-caption k-text-muted">1,28 GB · Phân tích nâng cao · Q4_K_M</div>
          </div>

          <div class="model-actions">
            {#if localScenario === 'confirm'}
              <Button variant="ghost" size="sm" onclick={() => { localScenario = 'default'; }}>Hủy</Button>
            {:else if localScenario === 'download'}
              <span class="k-body-sm k-tabular ai-pct">48%</span>
            {:else if localScenario === 'paused'}
              <Button variant="secondary" size="sm" onclick={() => { localScenario = 'download'; }}>Tiếp tục</Button>
            {:else if localScenario === 'verify'}
              <span class="k-caption k-text-muted">Đang kiểm tra</span>
            {:else if localScenario === 'error'}
              <Button variant="secondary" size="sm" onclick={() => { localScenario = 'download'; }}>Thử lại</Button>
            {:else if localScenario === 'incompatible'}
              <span class="ai-incompat-tag">Không tương thích ⋯</span>
            {:else if localScenario === 'both'}
              <Button variant="secondary" size="sm" onclick={() => { localScenario = 'ready'; }}>Sử dụng</Button>
            {:else}
              <Button variant="secondary" size="sm" onclick={() => { localScenario = 'confirm'; }}>
                Tải xuống
              </Button>
            {/if}
          </div>
        </div>

        {#if localScenario === 'confirm'}
          <!-- POP-34 inline confirm inside model row (§A.3) -->
          <div class="model-expand" data-testid="inline-pop-34">
            <div class="k-caption k-text-secondary">Nguồn: Hugging Face · 1,28 GB</div>
            <div class="k-caption k-text-muted">Dung lượng trống: 18 GB (mẫu)</div>
            <div class="k-caption k-text-muted">Cần Internet để tải. Sau khi cài đặt, model hoạt động offline.</div>
            <div class="model-expand__foot">
              <Button variant="ghost" size="sm" onclick={() => { localScenario = 'default'; }}>Hủy</Button>
              <Button variant="primary" size="sm" onclick={() => { localScenario = 'download'; }}>Bắt đầu tải</Button>
            </div>
          </div>
        {:else if localScenario === 'download'}
          <div class="model-expand">
            <ProgressBar value={48} ariaLabel="Tiến độ tải Qwen3 1.7B" />
            <div class="model-subrow">
              <span class="k-caption k-text-muted k-tabular">Đang tải · 0,62 / 1,28 GB</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={onCancelDownload}>Hủy tải</Button>
                <Button variant="secondary" size="sm" onclick={() => { localScenario = 'paused'; }}>Tạm dừng</Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'paused'}
          <div class="model-expand">
            <ProgressBar value={48} ariaLabel="Tiến độ tải tạm dừng" />
            <div class="model-subrow">
              <span class="k-caption k-text-muted">Tạm dừng · giữ phần đã tải</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={onCancelDownload}>Hủy tải</Button>
                <Button variant="secondary" size="sm" onclick={() => { localScenario = 'download'; }}>Tiếp tục</Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'verify'}
          <div class="model-expand">
            <ProgressBar value={null} ariaLabel="Đang xác minh model" />
            <div class="model-subrow">
              <span class="k-caption k-text-muted">Đang xác minh SHA-256 và định dạng</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={onCancelDownload}>Hủy tải</Button>
                <Button variant="secondary" size="sm" disabled>Đang kiểm tra</Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'error'}
          <div class="model-expand">
            <div class="model-subrow">
              <span class="k-caption ai-err-text">Mất kết nối · giữ phần đã tải</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={onCancelDownload}>Hủy tải</Button>
                <Button variant="secondary" size="sm" onclick={() => { localScenario = 'download'; }}>Thử lại</Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'incompatible'}
          <div class="model-expand">
            <p class="k-caption ai-warn-text model-note">
              Không thể nạp model trên thiết bị này. Xem nguyên nhân hoặc xóa file.
            </p>
          </div>
        {/if}
      </div>
    </div>
  </section>

  <section class="ai-foot-links">
    <div class="k-card ai-card">
      <button type="button" class="ai-link-row" onclick={() => { showSources = !showSources; }}>
        <span>Nguồn tải và giấy phép</span>
        <Icon name={showSources ? 'chevron-down' : 'chevron-right'} size={16} />
      </button>
      {#if showSources}
        <div class="ai-sources-detail k-caption k-text-muted">
          Model GGUF (Apache 2.0) tải từ Hugging Face (Bartowski). Runtime llama.cpp cục bộ.
        </div>
      {/if}
      <button type="button" class="ai-link-row ai-row--bordered" onclick={onOpenModelFolder}>
        <span>Mở thư mục model</span>
        <Icon name="external-link" size={14} />
      </button>
    </div>
    <p class="k-caption k-text-muted ai-privacy">Tài liệu được xử lý cục bộ.</p>
  </section>
</div>

<style>
  .ai-sec {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .ai-head h1 {
    margin: 0 0 4px;
  }

  .ai-head p {
    margin: 0;
  }

  .ai-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ai-group__title {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .ai-card {
    padding: 0;
    overflow: hidden;
  }

  .ai-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 13px 16px;
    font-size: var(--font-body);
  }

  .ai-row--bordered {
    border-top: 1px solid var(--border);
  }

  .model-block {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .model-block--bordered {
    border-top: 1px solid var(--border);
  }

  .model-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .model-name {
    font-size: var(--font-body);
    font-weight: 600;
    color: var(--text-primary);
  }

  .model-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .ai-pct {
    font-weight: 600;
    color: var(--accent);
  }

  .ai-incompat-tag {
    font-size: 12px;
    font-weight: 500;
    color: var(--warning);
  }

  .model-expand {
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .model-expand__title {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .model-kv {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
    color: var(--text-secondary);
  }

  .model-expand__foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 4px;
  }

  .model-subrow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .model-subactions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .ai-err-text {
    color: var(--error);
  }

  .ai-warn-text {
    color: var(--warning);
  }

  .model-note {
    margin: 0;
  }

  .ai-foot-links {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ai-link-row {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--font-body);
    text-align: left;
    cursor: pointer;
  }

  .ai-link-row:hover {
    background: var(--surface-hover);
  }

  .ai-sources-detail {
    padding: 0 16px 12px;
  }

  .ai-privacy {
    margin: 0;
  }
</style>
