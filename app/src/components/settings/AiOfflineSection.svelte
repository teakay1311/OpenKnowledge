<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import Toggle from '../primitives/Toggle.svelte';
  import { formatBytesLabel, type ModelRowSnapshot } from '../../lib/ipc/commands';
  import { formatDomainError } from '../../lib/ipc/client';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import type { ModelDownloadProgress } from '../../lib/stores/ai.svelte';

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
    models?: readonly ModelRowSnapshot[];
    catalogState?: 'loading' | 'error' | 'ready';
    catalogError?: string | null;
    aiEnabled?: boolean;
    activeDownload?: ModelDownloadProgress | null;
    freeDiskLabel?: string;
    onStartDownload?: (modelId: 'qwen3-0.6b' | 'qwen3-1.7b') => void;
    onPauseDownload?: () => void;
    onToggleAi?: (enabled: boolean) => boolean | void | Promise<boolean | void>;
    onSelectModel?: (modelId: 'qwen3-0.6b' | 'qwen3-1.7b') => void;
    onCancelDownload?: (modelId?: 'qwen3-0.6b' | 'qwen3-1.7b', modelName?: string) => void;
    onDisableWhileWorking?: () => void;
    onDeleteModel?: (modelName: string) => void;
    onTestModel?: (modelId: 'qwen3-0.6b' | 'qwen3-1.7b') => void | Promise<void>;
    onOpenModelFolder?: () => void;
    onCopyChecksum?: (modelId?: 'qwen3-0.6b' | 'qwen3-1.7b') => void;
  }

  let {
    scenario = 'default',
    compact = false,
    models = [],
    catalogState,
    catalogError,
    aiEnabled: aiEnabledProp,
    activeDownload = null,
    freeDiskLabel,
    onStartDownload,
    onPauseDownload,
    onToggleAi,
    onSelectModel,
    onCancelDownload,
    onDisableWhileWorking,
    onDeleteModel,
    onTestModel,
    onOpenModelFolder,
    onCopyChecksum,
  }: Props = $props();

  let localScenario = $state<AiPanelScenario>('default');
  let aiEnabled = $state(false);
  let showDetail06 = $state(false);
  let showSources = $state(false);
  let confirmModelId = $state<'qwen3-0.6b' | 'qwen3-1.7b' | null>(null);
  let expandedModelId = $state<string | null>(null);
  let testingModelId = $state<string | null>(null);
  let savingAi = $state(false);

  async function runTestModel(mid: 'qwen3-0.6b' | 'qwen3-1.7b') {
    if (!onTestModel || testingModelId) return;
    testingModelId = mid;
    try {
      await onTestModel(mid);
    } finally {
      testingModelId = null;
    }
  }

  $effect(() => {
    localScenario = scenario;
    aiEnabled =
      aiEnabledProp !== undefined
        ? aiEnabledProp
        : scenario === 'ready' ||
          scenario === 'working' ||
          scenario === 'detail' ||
          scenario === 'both';
    showDetail06 = scenario === 'detail';
  });

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');

  // Stored codes such as COMMIT_FAILED are translated; older free-form text stays as it is.
  function localizedModelError(model: ModelRowSnapshot, fallback: string): string {
    const raw = (model.last_error ?? '').trim();
    if (!raw) return fallback;
    if (!/^[A-Z][A-Z0-9_]*$/.test(raw)) return raw;
    return formatDomainError(
      { code: raw, message_key: raw, retryable: true },
      fallback,
      settingsStore.values['appearance.locale'],
    );
  }

  const catalogUnavailable = $derived(catalogState !== undefined && (catalogState !== 'ready' || models.length === 0));
  const activeModelLabel = $derived.by(() => {
    const selected = models.find((m) => m.is_selected && m.installation_state === 'present');
    if (selected) return selected.name;
    if (catalogUnavailable) return '—';
    if (
      catalogState === undefined && (localScenario === 'ready' ||
      localScenario === 'working' ||
      localScenario === 'detail' ||
      localScenario === 'both' ||
      localScenario === 'installed-off')
    ) {
      return 'Qwen3 0.6B';
    }
    return isEn ? 'No model installed' : 'Chưa có model';
  });

  const downloadPct = $derived(
    activeDownload && activeDownload.expectedBytes > 0
      ? Math.min(100, Math.round((100 * activeDownload.downloadedBytes) / activeDownload.expectedBytes))
      : 48,
  );
  const downloadBytesLabel = $derived(
    activeDownload && activeDownload.expectedBytes > 0
      ? `${formatBytesLabel(activeDownload.downloadedBytes, settingsStore.values['appearance.locale'])} / ${formatBytesLabel(activeDownload.expectedBytes, settingsStore.values['appearance.locale'])}`
      : '0,62 / 1,28 GB',
  );

  const model06Installed = $derived(
    localScenario === 'ready' ||
      localScenario === 'working' ||
      localScenario === 'detail' ||
      localScenario === 'both' ||
      localScenario === 'installed-off',
  );

  function isModelRuntimeBusy(st: string | undefined): boolean {
    return (
      st === 'loading' ||
      st === 'testing' ||
      st === 'running' ||
      st === 'unloading' ||
      st === 'busy' ||
      st === 'working'
    );
  }

  async function handleToggleAi(next: boolean) {
    if (savingAi) return;
    const anyWorking =
      models.some((m) => isModelRuntimeBusy(m.runtime_state)) ||
      localScenario === 'working';
    if (!next && anyWorking) {
      onDisableWhileWorking?.();
      return;
    }
    savingAi = true;
    try {
      if (await onToggleAi?.(next) === false) return;
      aiEnabled = aiEnabledProp ?? next;
      if (models.length === 0 && model06Installed) {
        localScenario = aiEnabled ? 'ready' : 'installed-off';
      }
    } catch {
      // Keep the persisted value; the settings owner reports the save failure.
    } finally {
      savingAi = false;
    }
  }

  function asKnownModelId(id: string): 'qwen3-0.6b' | 'qwen3-1.7b' {
    return id === 'qwen3-1.7b' ? 'qwen3-1.7b' : 'qwen3-0.6b';
  }

  function formatTierLabel(raw: string): string {
    if (!isEn) return raw;
    if (raw.includes('Nhẹ')) return 'Light · Fast response';
    if (raw.includes('Nâng cao')) return 'Advanced · Deeper synthesis';
    return raw;
  }
</script>

<div class="ai-sec" class:ai-sec--compact={compact} data-testid="settings-ai">
  <header class="ai-head">
    <h1 class="t-page-title">{isEn ? 'Offline AI' : 'AI Offline'}</h1>
    <p class="t-body-sm t-text-muted">{isEn ? 'Analyze documents locally on your Mac.' : 'Phân tích tài liệu ngay trên máy Mac.'}</p>
  </header>

  <section class="ai-group">
    <h2 class="ai-group__title">{isEn ? 'AI usage' : 'Sử dụng AI'}</h2>
    <div class="k-card ai-card">
      <div class="ai-row">
        <span>{isEn ? 'Auto-analyze with AI' : 'Tự động phân tích bằng AI'}</span>
        <Toggle
          ariaLabel={isEn ? 'Auto-analyze with AI' : 'Tự động phân tích bằng AI'}
          checked={aiEnabled}
          disabled={savingAi}
          onchange={handleToggleAi}
        />
      </div>
      <div class="ai-row ai-row--bordered">
        <span>{isEn ? 'Active model' : 'Model đang sử dụng'}</span>
        <span class="t-body-sm t-text-muted">{activeModelLabel}</span>
      </div>
    </div>
  </section>

  <section class="ai-group">
    <h2 class="ai-group__title">{isEn ? 'Model management' : 'Quản lý model'}</h2>
    <div class="k-card ai-card">
      {#if catalogUnavailable}
        <p class="model-block t-body-sm t-text-muted" role="status">
          {catalogState === 'loading' ? (isEn ? 'Loading models…' : 'Đang tải danh mục model…')
            : catalogState === 'error' ? catalogError || (isEn ? 'Unable to load models.' : 'Không thể tải danh mục model.')
            : (isEn ? 'No models available.' : 'Không có model khả dụng.')}
        </p>
      {:else if models.length > 0}
        {#each models as m, idx (m.id)}
          {@const mid = asKnownModelId(m.id)}
          {@const isActiveDl = activeDownload?.modelId === m.id}
          {@const transferState = isActiveDl ? activeDownload?.phase : m.transfer_state}
          {@const isDownloading = transferState === 'downloading'}
          {@const isVerifying = transferState === 'verifying' || transferState === 'installing'}
          {@const isPaused = transferState === 'paused'}
          {@const isIncompatible = m.compatibility_state === 'incompatible'}
          {@const isError = !isIncompatible && (m.transfer_state === 'network_error' || m.transfer_state === 'failed')}
          {@const isInstalled = m.installation_state === 'present'}
          {@const isWorking = isModelRuntimeBusy(m.runtime_state)}
          {@const isConfirming = confirmModelId === mid}
          {@const isExpanded = expandedModelId === m.id}
          {@const mPct =
            isActiveDl && activeDownload && activeDownload.expectedBytes > 0
              ? Math.min(100, Math.round((100 * activeDownload.downloadedBytes) / activeDownload.expectedBytes))
              : m.expected_bytes > 0
                ? Math.min(100, Math.round((100 * m.durable_bytes) / m.expected_bytes))
                : 0}
          {@const mBytes =
            isActiveDl && activeDownload && activeDownload.expectedBytes > 0
              ? `${formatBytesLabel(activeDownload.downloadedBytes, settingsStore.values['appearance.locale'])} / ${formatBytesLabel(activeDownload.expectedBytes, settingsStore.values['appearance.locale'])}`
              : `${formatBytesLabel(m.durable_bytes, settingsStore.values['appearance.locale'])} / ${formatBytesLabel(m.expected_bytes, settingsStore.values['appearance.locale'])}`}
          <div class="model-block" class:model-block--bordered={idx > 0}>
            <div class="model-row">
              <div class="model-info">
                <div class="model-name">{m.name}</div>
                <div class="t-caption t-text-muted">{m.size_label} · {formatTierLabel(m.tier_label)} · {m.quantization}</div>
              </div>

              <div class="model-actions">
                {#if isConfirming}
                  <Button variant="ghost" size="sm" onclick={() => { confirmModelId = null; }}>{isEn ? 'Cancel' : 'Hủy'}</Button>
                {:else if isDownloading}
                  <span class="t-body-sm t-tabular ai-pct">{mPct}%</span>
                {:else if isVerifying}
                  <span class="t-caption t-text-muted">{isEn ? 'Verifying' : 'Đang kiểm tra'}</span>
                {:else if isPaused}
                  <span class="t-body-sm t-tabular ai-pct">{mPct}%</span>
                {:else if isError}
                  <Button variant="secondary" size="sm" onclick={() => onStartDownload?.(mid)}>{isEn ? 'Retry' : 'Thử lại'}</Button>
                {:else if isIncompatible}
                  <span class="ai-incompat-tag">{isEn ? 'Incompatible ⋯' : 'Không tương thích ⋯'}</span>
                {:else if isInstalled && m.is_selected}
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => { expandedModelId = isExpanded ? null : m.id; }}
                  >
                    {isWorking ? (isEn ? 'Running ⋯' : 'Đang chạy ⋯') : aiEnabled ? (isEn ? 'Selected ⋯' : 'Đang chọn ⋯') : (isEn ? 'Selected · AI off ⋯' : 'Đã chọn · AI tắt ⋯')}
                  </Button>
                {:else if isInstalled}
                  <Button variant="secondary" size="sm" onclick={() => onSelectModel?.(mid)}>{isEn ? 'Use' : 'Sử dụng'}</Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => { expandedModelId = isExpanded ? null : m.id; }}
                  >
                    ⋯
                  </Button>
                {:else}
                  <Button variant="secondary" size="sm" onclick={() => { confirmModelId = mid; }}>
                    {isEn ? 'Download' : 'Tải xuống'}
                  </Button>
                {/if}
              </div>
            </div>

            {#if isConfirming}
              <div class="model-expand" data-testid="inline-pop-34">
                <div class="t-caption t-text-muted">{isEn ? 'Source' : 'Nguồn'}: Hugging Face · {m.size_label}</div>
                <div class="t-caption t-text-muted">{isEn ? 'Free disk space' : 'Dung lượng trống'}: {freeDiskLabel ?? (isEn ? 'Checking' : 'Đang kiểm tra')}</div>
                <div class="t-caption t-text-muted">{isEn ? 'Internet is required to download. Once installed, the model runs offline.' : 'Cần Internet để tải. Sau khi cài đặt, model hoạt động offline.'}</div>
                <div class="model-expand__foot">
                  <Button variant="ghost" size="sm" onclick={() => { confirmModelId = null; }}>{isEn ? 'Cancel' : 'Hủy'}</Button>
                  <Button
                    variant="primary"
                    size="sm"
                    onclick={() => {
                      confirmModelId = null;
                      onStartDownload?.(mid);
                    }}
                  >
                    {isEn ? 'Start download' : 'Bắt đầu tải'}
                  </Button>
                </div>
              </div>
            {:else if isDownloading}
              <div class="model-expand">
                <ProgressBar value={mPct} ariaLabel={isEn ? `Downloading ${m.name}` : `Tiến độ tải ${m.name}`} />
                <div class="model-subrow">
                  <span class="t-caption t-text-muted t-tabular">{isEn ? 'Downloading' : 'Đang tải'} · {mBytes}</span>
                  <div class="model-subactions">
                    <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.(mid, m.name)}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                    <Button variant="secondary" size="sm" onclick={onPauseDownload}>{isEn ? 'Pause' : 'Tạm dừng'}</Button>
                  </div>
                </div>
              </div>
            {:else if isVerifying}
              <div class="model-expand">
                <ProgressBar value={null} ariaLabel={isEn ? `Verifying ${m.name}` : `Đang xác minh ${m.name}`} />
                <div class="model-subrow">
                  <span class="t-caption t-text-muted">{isEn ? 'Verifying SHA-256 and format' : 'Đang xác minh SHA-256 và định dạng'}</span>
                  <div class="model-subactions">
                    <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.(mid, m.name)}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                    <Button variant="secondary" size="sm" disabled>{isEn ? 'Verifying' : 'Đang kiểm tra'}</Button>
                  </div>
                </div>
              </div>
            {:else if isPaused}
              <div class="model-expand">
                <ProgressBar value={mPct} ariaLabel={isEn ? `Paused download for ${m.name}` : `Tiến độ tải tạm dừng ${m.name}`} />
                <div class="model-subrow">
                  <span class="t-caption t-text-muted">{isEn ? `Paused · partial kept (${mBytes})` : `Tạm dừng · giữ phần đã tải (${mBytes})`}</span>
                  <div class="model-subactions">
                    <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.(mid, m.name)}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                    <Button variant="secondary" size="sm" onclick={() => onStartDownload?.(mid)}>{isEn ? 'Resume' : 'Tiếp tục'}</Button>
                  </div>
                </div>
              </div>
            {:else if isError}
              <div class="model-expand">
                <div class="model-subrow">
                  <span class="t-caption ai-err-text">{localizedModelError(m, isEn ? 'Connection lost · partial kept' : 'Mất kết nối · giữ phần đã tải')}</span>
                  <div class="model-subactions">
                    <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.(mid, m.name)}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                    <Button variant="secondary" size="sm" onclick={() => onStartDownload?.(mid)}>{isEn ? 'Retry' : 'Thử lại'}</Button>
                  </div>
                </div>
              </div>
            {:else if isIncompatible}
              <div class="model-expand">
                <p class="t-caption ai-warn-text model-note">
                  {localizedModelError(m, isEn ? 'Unable to load this model on your device. Check details or delete the file.' : 'Không thể nạp model trên thiết bị này. Xem nguyên nhân hoặc xóa file.')}
                </p>
                <div class="model-expand__foot">
                  <Button variant="ghost" size="sm" onclick={() => onDeleteModel?.(m.name)}>{isEn ? 'Delete model' : 'Xóa model'}</Button>
                </div>
              </div>
            {:else if isExpanded && isInstalled}
              <div class="model-expand" data-testid="model-detail-panel">
                <div class="model-expand__title">{isEn ? 'Details' : 'Thông tin chi tiết'}</div>
                <div class="model-kv"><span>{isEn ? 'Format' : 'Định dạng'}</span><span>GGUF · {m.quantization}</span></div>
                <div class="model-kv"><span>{isEn ? 'Repository' : 'Kho lưu trữ'}</span><span>{m.repo}</span></div>
                <div class="model-kv"><span>Runtime</span><span>llama.cpp</span></div>
                <div class="model-kv">
                  <span>{isEn ? 'Revision & checksum' : 'Revision và checksum'}</span>
                  <Button variant="ghost" size="sm" onclick={() => onCopyChecksum?.(mid)}>{isEn ? 'Copy ›' : 'Sao chép ›'}</Button>
                </div>
                <div class="model-expand__foot">
                  {#if onTestModel}
                    <Button variant="secondary" size="sm" actionId="AI-11" disabled={testingModelId !== null} onclick={() => void runTestModel(mid)}>
                      {testingModelId === mid ? (isEn ? 'Testing…' : 'Đang kiểm tra…') : (isEn ? 'Test model' : 'Kiểm tra model')}
                    </Button>
                  {/if}
                  <Button variant="ghost" size="sm" onclick={() => onDeleteModel?.(m.name)}>
                    {isEn ? 'Delete model' : 'Xóa model'}
                  </Button>
                </div>
              </div>
            {/if}
          </div>
        {/each}
      {:else}
      <!-- Model 1: Qwen3 0.6B (Harness preview fallback) -->
      <div class="model-block">
        <div class="model-row">
          <div class="model-info">
            <div class="model-name">Qwen3 0.6B</div>
            <div class="t-caption t-text-muted">{isEn ? '484 MB · Light · Q4_K_M' : '484 MB · Nhẹ · Q4_K_M'}</div>
          </div>

          <div class="model-actions">
            {#if localScenario === 'ready' || localScenario === 'detail' || localScenario === 'both'}
              <Button variant="ghost" size="sm" onclick={() => { showDetail06 = !showDetail06; }}>
                {isEn ? 'Selected ⋯' : 'Đang chọn ⋯'}
              </Button>
            {:else if localScenario === 'working'}
              <Button variant="ghost" size="sm" onclick={() => { showDetail06 = !showDetail06; }}>
                {isEn ? 'Running ⋯' : 'Đang chạy ⋯'}
              </Button>
            {:else if localScenario === 'installed-off'}
              <Button variant="ghost" size="sm" onclick={() => { showDetail06 = !showDetail06; }}>
                {isEn ? 'Selected · AI off ⋯' : 'Đã chọn · AI tắt ⋯'}
              </Button>
            {:else}
              <Button
                variant="secondary"
                size="sm"
                onclick={() => {
                  if (onStartDownload) {
                    onStartDownload('qwen3-0.6b');
                  } else {
                    localScenario = 'ready';
                    aiEnabled = true;
                  }
                }}
              >
                {isEn ? 'Download' : 'Tải xuống'}
              </Button>
            {/if}
          </div>
        </div>

        {#if showDetail06}
          <div class="model-expand" data-testid="model-detail-panel">
            <div class="model-expand__title">{isEn ? 'Details' : 'Thông tin chi tiết'}</div>
            <div class="model-kv"><span>{isEn ? 'Format' : 'Định dạng'}</span><span>GGUF · Q4_K_M</span></div>
            <div class="model-kv"><span>{isEn ? 'Converter' : 'Nhà chuyển đổi'}</span><span>Bartowski</span></div>
            <div class="model-kv"><span>Runtime</span><span>llama.cpp</span></div>
            <div class="model-kv">
              <span>{isEn ? 'Revision & checksum' : 'Revision và checksum'}</span>
              <Button variant="ghost" size="sm" onclick={() => onCopyChecksum?.('qwen3-0.6b')}>{isEn ? 'Copy ›' : 'Sao chép ›'}</Button>
            </div>
            <div class="model-expand__foot">
              {#if onTestModel}
                <Button variant="secondary" size="sm" actionId="AI-11" onclick={() => onTestModel('qwen3-0.6b')}>
                  {isEn ? 'Test model' : 'Kiểm tra model'}
                </Button>
              {/if}
              <Button variant="ghost" size="sm" onclick={() => onDeleteModel?.('Qwen3 0.6B')}>
                {isEn ? 'Delete model' : 'Xóa model'}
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
            <div class="t-caption t-text-muted">{isEn ? '1.28 GB · Advanced analysis · Q4_K_M' : '1,28 GB · Phân tích nâng cao · Q4_K_M'}</div>
          </div>

          <div class="model-actions">
            {#if localScenario === 'confirm'}
              <Button variant="ghost" size="sm" onclick={() => { localScenario = 'default'; }}>{isEn ? 'Cancel' : 'Hủy'}</Button>
            {:else if localScenario === 'download'}
              <span class="t-body-sm t-tabular ai-pct">{downloadPct}%</span>
            {:else if localScenario === 'paused'}
              <span class="t-body-sm t-tabular ai-pct">48%</span>
            {:else if localScenario === 'verify'}
              <span class="t-caption t-text-muted">{isEn ? 'Verifying' : 'Đang kiểm tra'}</span>
            {:else if localScenario === 'error'}
              <Button variant="secondary" size="sm" onclick={() => { localScenario = 'download'; }}>{isEn ? 'Retry' : 'Thử lại'}</Button>
            {:else if localScenario === 'incompatible'}
              <span class="ai-incompat-tag">{isEn ? 'Incompatible ⋯' : 'Không tương thích ⋯'}</span>
            {:else if localScenario === 'both'}
              <Button
                variant="secondary"
                size="sm"
                onclick={() => {
                  onSelectModel?.('qwen3-1.7b');
                  localScenario = 'ready';
                }}
              >
                {isEn ? 'Use' : 'Sử dụng'}
              </Button>
            {:else}
              <Button variant="secondary" size="sm" onclick={() => { localScenario = 'confirm'; }}>
                {isEn ? 'Download' : 'Tải xuống'}
              </Button>
            {/if}
          </div>
        </div>

        {#if localScenario === 'confirm'}
          <!-- POP-34 inline confirm inside model row (§A.3) -->
          <div class="model-expand" data-testid="inline-pop-34">
            <div class="t-caption t-text-muted">{isEn ? 'Source: Hugging Face · 1.28 GB' : 'Nguồn: Hugging Face · 1,28 GB'}</div>
            <div class="t-caption t-text-muted">{isEn ? 'Free disk space' : 'Dung lượng trống'}: {freeDiskLabel ?? (isEn ? '18 GB (sample)' : '18 GB (mẫu)')}</div>
            <div class="t-caption t-text-muted">{isEn ? 'Internet is required to download. Once installed, the model works offline.' : 'Cần Internet để tải. Sau khi cài đặt, model hoạt động offline.'}</div>
            <div class="model-expand__foot">
              <Button variant="ghost" size="sm" onclick={() => { localScenario = 'default'; }}>{isEn ? 'Cancel' : 'Hủy'}</Button>
              <Button
                variant="primary"
                size="sm"
                onclick={() => {
                  localScenario = 'download';
                  onStartDownload?.('qwen3-1.7b');
                }}
              >
                {isEn ? 'Start download' : 'Bắt đầu tải'}
              </Button>
            </div>
          </div>
        {:else if localScenario === 'download'}
          <div class="model-expand">
            <ProgressBar value={downloadPct} ariaLabel={isEn ? `Downloading ${activeDownload?.modelId ?? 'Qwen3 1.7B'}` : `Tiến độ tải ${activeDownload?.modelId ?? 'Qwen3 1.7B'}`} />
            <div class="model-subrow">
              <span class="t-caption t-text-muted t-tabular">{isEn ? 'Downloading' : 'Đang tải'} · {downloadBytesLabel}</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.('qwen3-1.7b', 'Qwen3 1.7B')}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => {
                    localScenario = 'paused';
                    onPauseDownload?.();
                  }}
                >
                  {isEn ? 'Pause' : 'Tạm dừng'}
                </Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'paused'}
          <div class="model-expand">
            <ProgressBar value={48} ariaLabel={isEn ? 'Paused download progress' : 'Tiến độ tải tạm dừng'} />
            <div class="model-subrow">
              <span class="t-caption t-text-muted">{isEn ? 'Paused · partial kept' : 'Tạm dừng · giữ phần đã tải'}</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.('qwen3-1.7b', 'Qwen3 1.7B')}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                <Button variant="secondary" size="sm" onclick={() => { localScenario = 'download'; }}>{isEn ? 'Resume' : 'Tiếp tục'}</Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'verify'}
          <div class="model-expand">
            <ProgressBar value={null} ariaLabel={isEn ? 'Verifying model' : 'Đang xác minh model'} />
            <div class="model-subrow">
              <span class="t-caption t-text-muted">{isEn ? 'Verifying SHA-256 and format' : 'Đang xác minh SHA-256 và định dạng'}</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.('qwen3-1.7b', 'Qwen3 1.7B')}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                <Button variant="secondary" size="sm" disabled>{isEn ? 'Verifying' : 'Đang kiểm tra'}</Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'error'}
          <div class="model-expand">
            <div class="model-subrow">
              <span class="t-caption ai-err-text">{isEn ? 'Connection lost · partial kept' : 'Mất kết nối · giữ phần đã tải'}</span>
              <div class="model-subactions">
                <Button variant="ghost" size="sm" onclick={() => onCancelDownload?.('qwen3-1.7b', 'Qwen3 1.7B')}>{isEn ? 'Cancel download' : 'Hủy tải'}</Button>
                <Button variant="secondary" size="sm" onclick={() => { localScenario = 'download'; }}>{isEn ? 'Retry' : 'Thử lại'}</Button>
              </div>
            </div>
          </div>
        {:else if localScenario === 'incompatible'}
          <div class="model-expand">
            <p class="t-caption ai-warn-text model-note">
              {isEn ? 'Unable to load this model on your device. Check details or delete the file.' : 'Không thể nạp model trên thiết bị này. Xem nguyên nhân hoặc xóa file.'}
            </p>
          </div>
        {/if}
      </div>
      {/if}
    </div>
  </section>

  <section class="ai-foot-links">
    <div class="k-card ai-card">
      <button type="button" class="ai-link-row" onclick={() => { showSources = !showSources; }}>
        <span>{isEn ? 'Download sources & licenses' : 'Nguồn tải và giấy phép'}</span>
        <Icon name={showSources ? 'chevron-down' : 'chevron-right'} size={16} />
      </button>
      {#if showSources}
        <div class="ai-sources-detail t-caption t-text-muted">
          {isEn ? 'GGUF models (Apache 2.0) from Hugging Face (Bartowski). Local llama.cpp runtime.' : 'Model GGUF (Apache 2.0) tải từ Hugging Face (Bartowski). Runtime llama.cpp cục bộ.'}
        </div>
      {/if}
      <button type="button" class="ai-link-row ai-row--bordered" onclick={onOpenModelFolder}>
        <span>{isEn ? 'Open model folder' : 'Mở thư mục model'}</span>
        <Icon name="external-link" size={14} />
      </button>
    </div>
    <p class="t-caption t-text-muted ai-privacy">{isEn ? 'Documents are processed locally.' : 'Tài liệu được xử lý cục bộ.'}</p>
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
    color: var(--muted);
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
    font-size: var(--text-body);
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
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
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
    background: var(--hover);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .model-expand__title {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  .model-kv {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
    color: var(--muted);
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
    color: var(--text);
    font-size: var(--text-body);
    text-align: left;
    cursor: pointer;
  }

  .ai-link-row:hover {
    background: var(--hover);
  }

  .ai-sources-detail {
    padding: 0 16px 12px;
  }

  .ai-privacy {
    margin: 0;
  }
</style>
