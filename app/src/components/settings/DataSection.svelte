<script lang="ts">
  import { settingsStore, type BackupFrequency } from '../../lib/stores/settings.svelte';
  import { formatBytesLabel, type StorageSnapshot } from '../../lib/ipc/commands';
  import AccordionSection from '../primitives/AccordionSection.svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import Select from '../primitives/Select.svelte';
  import Toggle from '../primitives/Toggle.svelte';

  interface Props {
    compact?: boolean;
    busy?: boolean;
    storage?: StorageSnapshot | null;
    storageState?: 'loading' | 'error' | 'ready';
    storageError?: string | null;
    initialStorageExpanded?: boolean;
    initialAutoBackupExpanded?: boolean;
    onOpenFinder?: () => void;
    onCleanCache?: () => void;
    onBackupNow?: () => void;
    onRestoreFile?: () => void;
    onPickBackupFolder?: () => void;
    onResetSettings?: () => void;
    onDeleteAllData?: () => void;
    onSettingsChanged?: () => void;
  }

  let {
    compact = false,
    busy = false,
    storage = null,
    storageState,
    storageError,
    initialStorageExpanded = false,
    initialAutoBackupExpanded = false,
    onOpenFinder,
    onCleanCache,
    onBackupNow,
    onRestoreFile,
    onPickBackupFolder,
    onResetSettings,
    onDeleteAllData,
    onSettingsChanged,
  }: Props = $props();

  let storageExpanded = $state(false);
  let autoBackupExpanded = $state(false);
  let cacheMb = $state(32);

  $effect(() => {
    storageExpanded = initialStorageExpanded;
    autoBackupExpanded = initialAutoBackupExpanded;
  });

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
  const storageUnavailable = $derived(storageState !== undefined && (storageState !== 'ready' || !storage));
  const totalLabel = $derived(storage ? formatBytesLabel(storage.total_bytes, settingsStore.values['appearance.locale']) : '1,74 GB');
  const sourcesLabel = $derived(storage ? formatBytesLabel(storage.sources_bytes, settingsStore.values['appearance.locale']) : '1.024 MB');
  const modelsLabel = $derived(storage ? formatBytesLabel(storage.models_bytes, settingsStore.values['appearance.locale']) : '484 MB');
  const dbLabel = $derived(storage ? formatBytesLabel(storage.database_bytes, settingsStore.values['appearance.locale']) : '200 MB');
  const cacheAndTempBytes = $derived(
    storage ? storage.cache_bytes + (storage.temp_downloads_bytes ?? 0) : 0,
  );
  const safetyBackupsBytes = $derived(storage ? (storage.safety_backups_bytes ?? 0) : 0);
  const cacheLabel = $derived(storage ? formatBytesLabel(cacheAndTempBytes, settingsStore.values['appearance.locale']) : `${cacheMb} MB`);
  const clearableCacheLabel = $derived(storage ? formatBytesLabel(storage.cache_bytes, settingsStore.values['appearance.locale']) : `${cacheMb} MB`);
  const safetyLabel = $derived(formatBytesLabel(safetyBackupsBytes, settingsStore.values['appearance.locale']));
  const cacheEmpty = $derived(storage ? storage.cache_bytes === 0 : cacheMb === 0);

  const segPercents = $derived.by(() => {
    if (!storage) {
      return { sources: 58.8, models: 27.8, db: 11.5, cache: 1.9 };
    }
    const cacheTotal = storage.cache_bytes + (storage.temp_downloads_bytes ?? 0);
    const dbAndSafety = storage.database_bytes + (storage.safety_backups_bytes ?? 0);
    const denom = Math.max(1, storage.sources_bytes + storage.models_bytes + dbAndSafety + cacheTotal);
    return {
      sources: Math.round((storage.sources_bytes / denom) * 1000) / 10,
      models: Math.round((storage.models_bytes / denom) * 1000) / 10,
      db: Math.round((dbAndSafety / denom) * 1000) / 10,
      cache: Math.round((cacheTotal / denom) * 1000) / 10,
    };
  });

  function cleanCache() {
    cacheMb = 0;
    onCleanCache?.();
  }
</script>

<div class="data-sec" class:data-sec--compact={compact} data-testid="settings-data">
  <header class="data-head">
    <h1 class="t-page-title">{settingsStore.values['appearance.locale'] === 'en' ? 'Data' : 'Dữ liệu'}</h1>
    <p class="t-body-sm t-text-muted">
      {settingsStore.values['appearance.locale'] === 'en'
        ? 'Manage and protect your personal knowledge.'
        : 'Quản lý và bảo vệ kiến thức cá nhân.'}
    </p>
  </header>

  <section class="data-group">
    <h2 class="data-group__title">{isEn ? 'Storage' : 'Lưu trữ'}</h2>
    <div class="k-card data-card">
      {#if storageUnavailable}
        <p class="t-body-sm t-text-muted data-row" role="status">
          {storageState === 'loading'
            ? (isEn ? 'Loading storage…' : 'Đang tải dung lượng…')
            : storageError || (isEn ? 'Unable to load storage.' : 'Không thể tải dung lượng.')}
        </p>
      {:else}
      <div class="storage-summary">
        <button
          type="button"
          class="storage-head"
          aria-expanded={storageExpanded}
          onclick={() => { storageExpanded = !storageExpanded; }}
        >
          <span>{isEn ? 'Used space' : 'Dung lượng đã sử dụng'}</span>
          <span class="storage-total t-tabular">
            {totalLabel}
            <Icon name={storageExpanded ? 'chevron-down' : 'chevron-right'} size={16} />
          </span>
        </button>

        <div class="storage-bar" role="img" aria-label={isEn ? `Storage breakdown: Sources ${sourcesLabel}, Models ${modelsLabel}, Knowledge ${dbLabel}, Cache ${cacheLabel}` : `Biểu đồ dung lượng: Nguồn ${sourcesLabel}, Model ${modelsLabel}, Kiến thức ${dbLabel}, Bộ nhớ đệm ${cacheLabel}`}>
          <span class="storage-seg storage-seg--sources" style:width={`${segPercents.sources}%`}></span>
          <span class="storage-seg storage-seg--models" style:width={`${segPercents.models}%`}></span>
          <span class="storage-seg storage-seg--db" style:width={`${segPercents.db}%`}></span>
          <span class="storage-seg storage-seg--cache" style:width={`${segPercents.cache}%`}></span>
        </div>

        {#if storageExpanded}
          <div class="storage-detail" data-testid="storage-breakdown">
            <div class="t-caption t-text-muted storage-detail__label">{isEn ? 'Breakdown' : 'Chi tiết'}</div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--sources"></i> {isEn ? 'Source files' : 'Tài liệu nguồn'}</span>
              <span class="t-tabular">{sourcesLabel}</span>
            </div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--models"></i> {isEn ? 'AI models' : 'Model AI'}</span>
              <span class="t-tabular">{modelsLabel}</span>
            </div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--db"></i> {isEn ? 'Knowledge & progress' : 'Kiến thức và tiến độ'}</span>
              <span class="t-tabular">{dbLabel}</span>
            </div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--cache"></i> {isEn ? 'Cache & temp downloads' : 'Bộ nhớ đệm & tải tạm'}</span>
              <span class="t-tabular">{cacheLabel}</span>
            </div>
            {#if storage && safetyBackupsBytes > 0}
              <div class="storage-kv">
                <span class="storage-dot-row"><i class="dot dot--db"></i> {isEn ? 'Safety backups' : 'Bản sao lưu an toàn'}</span>
                <span class="t-tabular">{safetyLabel}</span>
              </div>
            {/if}
          </div>
        {/if}
      </div>

      {/if}
      <div class="data-row data-row--bordered">
        <span>{isEn ? 'Data folder' : 'Thư mục dữ liệu'}</span>
        <Button variant="secondary" size="sm" onclick={onOpenFinder}>{isEn ? 'Open Finder' : 'Mở Finder'}</Button>
      </div>

      <div class="data-row data-row--bordered">
        <span>{isEn ? 'Cache' : 'Bộ nhớ đệm'}{storageUnavailable ? '' : ` · ${clearableCacheLabel}`}</span>
        <Button variant="secondary" size="sm" disabled={busy || cacheEmpty || storageUnavailable} onclick={cleanCache}>
          {isEn ? 'Clean up' : 'Dọn dẹp'}
        </Button>
      </div>
    </div>
  </section>

  <section class="data-group">
    <h2 class="data-group__title">{isEn ? 'Backup & restore' : 'Sao lưu và khôi phục'}</h2>
    <div class="k-card data-card">
      <div class="data-row">
        <span>{isEn ? 'Back up data' : 'Sao lưu dữ liệu'}</span>
        <Button variant="secondary" size="sm" disabled={busy} onclick={onBackupNow}>{isEn ? 'Back up now' : 'Sao lưu ngay'}</Button>
      </div>

      <div class="data-row data-row--bordered">
        <span>{isEn ? 'Restore data' : 'Khôi phục dữ liệu'}</span>
        <Button variant="secondary" size="sm" disabled={busy} onclick={onRestoreFile}>{isEn ? 'Choose file' : 'Chọn file'}</Button>
      </div>

      <div class="data-row--bordered">
        <AccordionSection
          title={isEn ? 'Automatic backup' : 'Sao lưu tự động'}
          summary={settingsStore.values['backup.enabled'] ? (isEn ? 'On' : 'Bật') : (isEn ? 'Off' : 'Tắt')}
          expanded={autoBackupExpanded}
          ontoggle={() => { autoBackupExpanded = !autoBackupExpanded; }}
        >
          <div class="backup-acc">
            <div class="data-row data-row--compact">
              <span>{isEn ? 'Schedule' : 'Tùy chọn định kỳ'}</span>
              <Toggle
                ariaLabel={isEn ? 'Enable automatic backup' : 'Bật sao lưu tự động'}
                checked={settingsStore.values['backup.enabled']}
                onchange={(v) => {
                  settingsStore.update('backup.enabled', v);
                  onSettingsChanged?.();
                }}
              />
            </div>
            <div class="data-row data-row--compact">
              <span>{isEn ? 'Frequency' : 'Tần suất'}</span>
              <div class="data-select-sm">
                <Select
                  ariaLabel={isEn ? 'Backup frequency' : 'Tần suất sao lưu'}
                  value={settingsStore.values['backup.frequency']}
                  options={[
                    { value: 'daily', label: isEn ? 'Daily' : 'Hằng ngày' },
                    { value: 'weekly', label: isEn ? 'Weekly' : 'Hằng tuần' },
                  ]}
                  onchange={(v) => {
                    settingsStore.update('backup.frequency', v as BackupFrequency);
                    onSettingsChanged?.();
                  }}
                />
              </div>
            </div>
            <div class="data-row data-row--compact">
              <div class="data-row__stack">
                <span>{isEn ? 'Save location' : 'Vị trí lưu'}</span>
                <span class="t-caption t-text-muted data-folder-path" title={settingsStore.values['backup.folder'] ?? ''}>
                  {settingsStore.values['backup.folder'] ?? (isEn ? 'No folder selected' : 'Chưa chọn thư mục')}
                </span>
              </div>
              <Button variant="secondary" size="sm" onclick={onPickBackupFolder}>{isEn ? 'Choose folder' : 'Chọn thư mục'}</Button>
            </div>
            <div class="data-row data-row--compact">
              <span>{isEn ? 'Copies to keep' : 'Số bản giữ lại'}</span>
              <div class="data-select-sm">
                <Select
                  ariaLabel={isEn ? 'Copies to keep' : 'Số bản giữ lại'}
                  value={String(settingsStore.values['backup.retention'])}
                  options={[
                    { value: '3', label: isEn ? '3 copies' : '3 bản' },
                    { value: '5', label: isEn ? '5 copies' : '5 bản' },
                    { value: '10', label: isEn ? '10 copies' : '10 bản' },
                  ]}
                  onchange={(v) => {
                    settingsStore.update('backup.retention', Number(v) as 3 | 5 | 10);
                    onSettingsChanged?.();
                  }}
                />
              </div>
            </div>
          </div>
        </AccordionSection>
      </div>
    </div>
  </section>

  <section class="data-group">
    <h2 class="data-group__title">{isEn ? 'Application management' : 'Quản lý ứng dụng'}</h2>
    <div class="k-card data-card">
      <button type="button" class="data-nav-row" disabled={busy} onclick={onResetSettings}>
        <span>{isEn ? 'Reset settings' : 'Đặt lại cài đặt'}</span>
        <Icon name="chevron-right" size={16} />
      </button>
      <button type="button" class="data-nav-row data-nav-row--danger data-row--bordered" disabled={busy} onclick={onDeleteAllData}>
        <span>{isEn ? 'Delete all knowledge' : 'Xóa toàn bộ kiến thức'}</span>
        <Icon name="chevron-right" size={16} />
      </button>
    </div>
  </section>
</div>

<style>
  .data-sec {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .data-head h1 {
    margin: 0 0 4px;
  }

  .data-head p {
    margin: 0;
  }

  .data-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .data-group__title {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }

  .data-card {
    padding: 0;
    overflow: hidden;
  }

  .data-card :global(.k-accordion) {
    border: none;
    border-radius: 0;
  }

  .storage-summary {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .storage-head {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border: none;
    background: transparent;
    padding: 0;
    font-size: var(--text-body);
    color: var(--text);
    cursor: pointer;
  }

  .storage-total {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--muted);
    font-weight: 500;
  }

  .storage-bar {
    height: 8px;
    width: 100%;
    border-radius: var(--radius-pill);
    overflow: hidden;
    display: flex;
    background: var(--track);
  }

  .storage-seg {
    height: 100%;
    display: block;
  }

  .storage-seg--sources {
    background: var(--accent);
  }

  .storage-seg--models {
    background: var(--storage-model);
  }

  .storage-seg--db {
    background: var(--storage-db);
  }

  .storage-seg--cache {
    background: var(--track);
  }

  .storage-detail {
    padding-top: 8px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .storage-detail__label {
    font-weight: 600;
  }

  .storage-kv {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
    color: var(--muted);
  }

  .storage-dot-row {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    display: inline-block;
  }

  .dot--sources { background: var(--accent); }
  .dot--models { background: var(--storage-model); }
  .dot--db { background: var(--storage-db); }
  .dot--cache { background: var(--track); border: 1px solid var(--border); }

  .data-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 13px 16px;
    font-size: var(--text-body);
  }

  .data-row--compact {
    padding: 8px 0;
  }

  .data-row--bordered {
    border-top: 1px solid var(--border);
  }

  .data-row__stack {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .data-folder-path {
    max-width: 340px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .backup-acc {
    padding: 0 16px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .data-select-sm {
    width: 140px;
  }

  .data-nav-row {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 13px 16px;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: var(--text-body);
    text-align: left;
    cursor: pointer;
  }

  .data-nav-row:hover {
    background: var(--hover);
  }

  .data-nav-row--danger {
    color: var(--error);
    font-weight: 500;
  }
</style>
