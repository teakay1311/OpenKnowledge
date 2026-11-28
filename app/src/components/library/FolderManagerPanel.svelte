<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import SidePanel from '../primitives/SidePanel.svelte';
  import Button from '../primitives/Button.svelte';
  import IconButton from '../primitives/IconButton.svelte';
  import Icon from '../primitives/Icon.svelte';
  import type { FolderItem } from '../../lib/types/domain';

  interface Props {
    folders: readonly FolderItem[];
    onAddFolder: () => void;
    onRenameFolder: (folder: FolderItem) => void;
    onDeleteFolder: (folder: FolderItem) => void;
    onClose: () => void;
  }

  let { folders, onAddFolder, onRenameFolder, onDeleteFolder, onClose }: Props = $props();
</script>

<SidePanel title={t("Quản lý thư mục")} width={360} uiId="UI-007" {onClose}>
  <div class="fm-list">
    {#each folders as folder (folder.id)}
      <div class="fm-row">
        <Icon name="folder" size={16} />
        <div class="fm-row__info">
          <span class="fm-row__name">{folder.name}</span>
          <span class="t-caption">{folder.topicCount} {t("chủ đề")}</span>
        </div>
        {#if !folder.isSystem}
          <div class="fm-row__actions">
            <IconButton
              icon="pencil"
              size={16}
              ariaLabel="{t("Đổi tên")} {folder.name}"
              actionId="UI-007.rename-folder"
              entityId={folder.id}
              onclick={() => onRenameFolder(folder)}
            />
            <IconButton
              icon="trash"
              size={16}
              ariaLabel="{t("Xóa")} {folder.name}"
              actionId="UI-007.delete-folder"
              entityId={folder.id}
              onclick={() => onDeleteFolder(folder)}
            />
          </div>
        {:else}
          <span class="t-caption">{t("Mặc định")}</span>
        {/if}
      </div>
    {/each}
  </div>

  {#snippet footer()}
    <Button variant="secondary" actionId="UI-007.add-folder" onclick={onAddFolder}>
      {t("+ Thêm thư mục")}
    </Button>
    <Button variant="primary" actionId="UI-007.close" onclick={onClose}>{t("Đóng")}</Button>
  {/snippet}
</SidePanel>

<style>
  .fm-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .fm-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    color: var(--muted);
  }

  .fm-row__info {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .fm-row__name {
    font-size: var(--text-body-sm);
    font-weight: 500;
    color: var(--text);
  }

  .fm-row__actions {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }
</style>
