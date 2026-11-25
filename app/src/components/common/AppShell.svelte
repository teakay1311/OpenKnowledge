<script lang="ts">
  import type { Snippet } from 'svelte';
  import Sidebar from './Sidebar.svelte';
  import Header from './Header.svelte';
  import type { LayoutMetrics, MainTab } from '../../lib/stores/layout';

  interface Props {
    activeTab: MainTab;
    headerTitle: string;
    layout: LayoutMetrics;
    overlaySidebarOpen?: boolean;
    onSelectTab: (tab: MainTab) => void;
    onToggleSidebar: () => void;
    onCloseOverlaySidebar: () => void;
    onOpenSearch: () => void;
    onOpenSettings: () => void;
    headerActions?: Snippet;
    children?: Snippet;
  }

  let {
    activeTab,
    headerTitle,
    layout,
    overlaySidebarOpen = false,
    onSelectTab,
    onToggleSidebar,
    onCloseOverlaySidebar,
    onOpenSearch,
    onOpenSettings,
    headerActions,
    children,
  }: Props = $props();
</script>

<div class="k-shell" data-ui-id="UI-001">
  {#if layout.sidebarMode !== 'overlay'}
    <Sidebar
      {activeTab}
      collapsed={layout.sidebarMode === 'collapsed'}
      {onSelectTab}
      {onOpenSearch}
      {onOpenSettings}
    />
  {:else if overlaySidebarOpen}
    <div
      class="k-shell__scrim"
      role="presentation"
      onmousedown={onCloseOverlaySidebar}
    ></div>
    <Sidebar
      {activeTab}
      overlay
      {onSelectTab}
      {onOpenSearch}
      {onOpenSettings}
      onCloseOverlay={onCloseOverlaySidebar}
    />
  {/if}

  <div class="k-shell__main">
    <Header title={headerTitle} {onToggleSidebar} actions={headerActions} />
    <main
      class="k-shell__content"
      style="padding: 24px {layout.padding}px 32px"
    >
      {@render children?.()}
    </main>
  </div>
</div>

<style>
  .k-shell {
    display: flex;
    width: 100%;
    height: 100vh;
    min-height: 100%;
    overflow: hidden;
    background: var(--bg);
  }

  .k-shell__scrim {
    position: fixed;
    inset: 0;
    background: var(--overlay);
    z-index: 75;
  }

  .k-shell__main {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .k-shell__content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
  }
</style>
