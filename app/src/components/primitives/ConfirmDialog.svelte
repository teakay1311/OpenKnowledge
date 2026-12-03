<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import ModalDialog from './ModalDialog.svelte';
  import Button from './Button.svelte';
  import Input from './Input.svelte';

  interface Props {
    title: string;
    busy?: boolean;
    confirmDisabled?: boolean;
    description: string;
    impactItems?: readonly string[];
    confirmLabel: string;
    cancelLabel?: string;
    destructive?: boolean;
    requireTextMatch?: string;
    requireTextLabel?: string;
    initialTypedText?: string;
    width?: number;
    popId?: string;
    inlinePreview?: boolean;
    onCancel: () => void;
    onConfirm: () => void;
  }

  let {
    title,
    busy = false,
    confirmDisabled = false,
    description,
    impactItems = [],
    confirmLabel,
    cancelLabel,
    destructive = false,
    requireTextMatch,
    requireTextLabel,
    initialTypedText = '',
    width = 420,
    popId,
    inlinePreview = false,
    onCancel,
    onConfirm,
  }: Props = $props();

  let typedText = $state('');

  $effect(() => {
    typedText = initialTypedText;
  });

  const canConfirm = $derived(
    requireTextMatch ? typedText.trim().normalize('NFC') === requireTextMatch : true,
  );
</script>

<ModalDialog closeDisabled={busy} {title} {width} {popId} {inlinePreview} onClose={onCancel}>
  <p class="k-confirm__desc">{description}</p>

  {#if impactItems.length > 0}
    <ul class="k-confirm__impact">
      {#each impactItems as item (item)}
        <li>{item}</li>
      {/each}
    </ul>
  {/if}

  {#if requireTextMatch}
    <Input
      bind:value={typedText}
      label={requireTextLabel ?? (settingsStore.values['appearance.locale'] === 'en'
        ? `Enter "${requireTextMatch}" to confirm` : `Nhập "${requireTextMatch}" để xác nhận`)}
      placeholder={requireTextMatch}
      actionId={popId ? `${popId}.confirm-input` : undefined}
    />
  {/if}

  {#snippet footer()}
    <Button
      disabled={busy}
      variant="secondary"
      actionId={popId ? `${popId}.cancel` : undefined}
      onclick={onCancel}
    >
      {cancelLabel ?? translateUi('Hủy', settingsStore.values['appearance.locale'])}
    </Button>
    <Button
      variant={destructive ? 'destructive' : 'primary'}
      disabled={busy || confirmDisabled || !canConfirm}
      actionId={popId ? `${popId}.confirm` : undefined}
      onclick={onConfirm}
    >
      {confirmLabel}
    </Button>
  {/snippet}
</ModalDialog>

<style>
  .k-confirm__desc {
    font-size: var(--text-body);
    color: var(--muted);
    line-height: 1.5;
  }

  .k-confirm__impact {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 14px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    font-size: var(--text-body-sm);
    color: var(--text);
  }
</style>
