<script lang="ts">
  import { settingsStore, type BackupFrequency } from '../../lib/stores/settings.svelte';
  import AccordionSection from '../primitives/AccordionSection.svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import Select from '../primitives/Select.svelte';
  import Toggle from '../primitives/Toggle.svelte';

  interface Props {
    compact?: boolean;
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

  function cleanCache() {
    cacheMb = 0;
    onCleanCache?.();
  }
</script>

<div class="data-sec" class:data-sec--compact={compact} data-testid="settings-data">
  <header class="data-head">
    <h1 class="k-page-title">Dữ liệu</h1>
    <p class="k-body-sm k-text-muted">Quản lý và bảo vệ kiến thức cá nhân.</p>
  </header>

  <section class="data-group">
    <h2 class="data-group__title">Lưu trữ</h2>
    <div class="k-card data-card">
      <div class="storage-summary">
        <button
          type="button"
          class="storage-head"
          aria-expanded={storageExpanded}
          onclick={() => { storageExpanded = !storageExpanded; }}
        >
          <span>Dung lượng đã sử dụng</span>
          <span class="storage-total k-tabular">
            1,74 GB
            <Icon name={storageExpanded ? 'chevron-down' : 'chevron-right'} size={16} />
          </span>
        </button>

        <div class="storage-bar" role="img" aria-label="Biểu đồ dung lượng: Nguồn 1024 MB, Model 484 MB, Kiến thức 200 MB, Bộ nhớ đệm 32 MB">
          <span class="storage-seg storage-seg--sources" style:width="58.8%"></span>
          <span class="storage-seg storage-seg--models" style:width="27.8%"></span>
          <span class="storage-seg storage-seg--db" style:width="11.5%"></span>
          <span class="storage-seg storage-seg--cache" style:width="1.9%"></span>
        </div>

        {#if storageExpanded}
          <div class="storage-detail" data-testid="storage-breakdown">
            <div class="k-caption k-text-muted storage-detail__label">Chi tiết</div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--sources"></i> Tài liệu nguồn</span>
              <span class="k-tabular">1.024 MB</span>
            </div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--models"></i> Model AI</span>
              <span class="k-tabular">484 MB</span>
            </div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--db"></i> Kiến thức và tiến độ</span>
              <span class="k-tabular">200 MB</span>
            </div>
            <div class="storage-kv">
              <span class="storage-dot-row"><i class="dot dot--cache"></i> Bộ nhớ đệm</span>
              <span class="k-tabular">{cacheMb} MB</span>
            </div>
          </div>
        {/if}
      </div>

      <div class="data-row data-row--bordered">
        <span>Thư mục dữ liệu</span>
        <Button variant="secondary" size="sm" onclick={onOpenFinder}>Mở Finder</Button>
      </div>

      <div class="data-row data-row--bordered">
        <span>Bộ nhớ đệm · {cacheMb} MB</span>
        <Button variant="secondary" size="sm" disabled={cacheMb === 0} onclick={cleanCache}>
          Dọn dẹp
        </Button>
      </div>
    </div>
  </section>

  <section class="data-group">
    <h2 class="data-group__title">Sao lưu và khôi phục</h2>
    <div class="k-card data-card">
      <div class="data-row">
        <span>Sao lưu dữ liệu</span>
        <Button variant="secondary" size="sm" onclick={onBackupNow}>Sao lưu ngay</Button>
      </div>

      <div class="data-row data-row--bordered">
        <span>Khôi phục dữ liệu</span>
        <Button variant="secondary" size="sm" onclick={onRestoreFile}>Chọn file</Button>
      </div>

      <div class="data-row--bordered">
        <AccordionSection
          title="Sao lưu tự động"
          summary={settingsStore.values['backup.enabled'] || autoBackupExpanded ? 'Bật' : 'Tắt'}
          expanded={autoBackupExpanded}
          ontoggle={() => { autoBackupExpanded = !autoBackupExpanded; }}
        >
          <div class="backup-acc">
            <div class="data-row data-row--compact">
              <span>Tùy chọn định kỳ</span>
              <Toggle
                ariaLabel="Bật sao lưu tự động"
                checked={settingsStore.values['backup.enabled']}
                onchange={(v) => {
                  settingsStore.update('backup.enabled', v);
                  onSettingsChanged?.();
                }}
              />
            </div>
            <div class="data-row data-row--compact">
              <span>Tần suất</span>
              <div class="data-select-sm">
                <Select
                  ariaLabel="Tần suất sao lưu"
                  value={settingsStore.values['backup.frequency']}
                  options={[
                    { value: 'daily', label: 'Hằng ngày' },
                    { value: 'weekly', label: 'Hằng tuần' },
                  ]}
                  onchange={(v) => {
                    settingsStore.update('backup.frequency', v as BackupFrequency);
                    onSettingsChanged?.();
                  }}
                />
              </div>
            </div>
            <div class="data-row data-row--compact">
              <span>Vị trí lưu</span>
              <Button variant="secondary" size="sm" onclick={onPickBackupFolder}>Chọn thư mục</Button>
            </div>
            <div class="data-row data-row--compact">
              <span>Số bản giữ lại</span>
              <div class="data-select-sm">
                <Select
                  ariaLabel="Số bản giữ lại"
                  value={String(settingsStore.values['backup.retention'])}
                  options={[
                    { value: '3', label: '3 bản' },
                    { value: '5', label: '5 bản' },
                    { value: '10', label: '10 bản' },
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
    <h2 class="data-group__title">Quản lý ứng dụng</h2>
    <div class="k-card data-card">
      <button type="button" class="data-nav-row" onclick={onResetSettings}>
        <span>Đặt lại cài đặt</span>
        <Icon name="chevron-right" size={16} />
      </button>
      <button type="button" class="data-nav-row data-nav-row--danger data-row--bordered" onclick={onDeleteAllData}>
        <span>Xóa toàn bộ kiến thức</span>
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
    color: var(--text-muted);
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
    font-size: var(--font-body);
    color: var(--text-primary);
    cursor: pointer;
  }

  .storage-total {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-secondary);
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
    color: var(--text-secondary);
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
    font-size: var(--font-body);
  }

  .data-row--compact {
    padding: 8px 0;
  }

  .data-row--bordered {
    border-top: 1px solid var(--border);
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
    color: var(--text-primary);
    font-size: var(--font-body);
    text-align: left;
    cursor: pointer;
  }

  .data-nav-row:hover {
    background: var(--surface-hover);
  }

  .data-nav-row--danger {
    color: var(--error);
    font-weight: 500;
  }
</style>
