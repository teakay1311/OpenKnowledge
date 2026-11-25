/** Breakpoint & container layout calculations matching Master Spec §11.1 */

export type UiScale = 90 | 100 | 110 | 125 | 150;
export type ReadingScale = 100 | 110 | 120 | 130 | 140 | 150 | 160 | 170 | 180 | 190 | 200;
export type SidebarPref = 'auto' | 'expanded' | 'collapsed';
export type MainTab = 'dashboard' | 'library' | 'learning';

export interface LayoutMetrics {
  windowWidth: number;
  windowHeight: number;
  effectiveWidth: number; // W = windowWidth / (uiScale / 100)
  contentWidth: number; // C = W - actualSidebarWidth - 2 * padding
  padding: 32 | 24 | 16;
  sidebarMode: 'expanded' | 'collapsed' | 'overlay';
  sidebarWidth: number;
  isLarge: boolean; // W >= 1200
  isMedium: boolean; // 1000 <= W < 1200
  isCompact: boolean; // W < 1000
  dashboardTwoCol: boolean; // C >= 720
  recentColumns: 3 | 2 | 1; // >=780: 3, 520-779: 2, <520: 1
  libraryFullColumns: boolean; // C >= 940
  libraryFilterMenu: boolean; // C < 700
  editorTwoColumns: boolean; // C >= 900
  outlineOpenByDefault: boolean; // W >= 1000
  outlineOverlayInReading: boolean; // readingArea < 600
  sourceSplitAllowed: boolean; // readingArea - 420 - 16 >= 560
  ratingColumns: 4 | 2 | 1; // canvas >=600: 4, 360-599: 2, <360: 1
  settingsSidebarMode: 'sidebar' | 'horizontal'; // W >= 800
  settingsStackControls: boolean; // content < 480
}

function resolvePadding(isLarge: boolean, isMedium: boolean): 32 | 24 | 16 {
  if (isLarge) return 32;
  if (isMedium) return 24;
  return 16;
}

function resolveRecentColumns(contentWidth: number): 3 | 2 | 1 {
  if (contentWidth >= 780) return 3;
  if (contentWidth >= 520) return 2;
  return 1;
}

function resolveRatingColumns(contentWidth: number): 4 | 2 | 1 {
  if (contentWidth >= 600) return 4;
  if (contentWidth >= 360) return 2;
  return 1;
}

function resolveWantsSidebarOpen(
  manualSidebarOpen: boolean | null,
  sidebarPref: SidebarPref,
  effectiveWidth: number,
): boolean {
  if (manualSidebarOpen !== null) return manualSidebarOpen;
  if (sidebarPref === 'expanded') return true;
  if (sidebarPref === 'collapsed') return false;
  return effectiveWidth >= 1200;
}

export function computeLayoutMetrics(
  windowWidth: number,
  windowHeight: number,
  uiScale: UiScale,
  sidebarPref: SidebarPref,
  manualSidebarOpen: boolean | null,
  inLearningSession = false,
  outlineOpen = false,
  sourceViewerOpen = false,
): LayoutMetrics {
  const scaleFactor = uiScale / 100;
  const W = windowWidth / scaleFactor;

  const isLarge = W >= 1200;
  const isMedium = W >= 1000 && W < 1200;
  const isCompact = W < 1000;
  const padding = resolvePadding(isLarge, isMedium);

  let sidebarMode: 'expanded' | 'collapsed' | 'overlay';
  let sidebarWidth: number;

  if (inLearningSession) {
    if (outlineOpen) {
      sidebarMode = W < 640 ? 'overlay' : 'expanded';
      sidebarWidth = W >= 640 ? 260 : 0;
    } else {
      sidebarMode = 'collapsed';
      sidebarWidth = 0;
    }
  } else if (W < 640) {
    sidebarMode = 'overlay';
    sidebarWidth = 0;
  } else {
    const wantsOpen = resolveWantsSidebarOpen(manualSidebarOpen, sidebarPref, W);
    const candidateC = W - 220 - 2 * padding;
    if (wantsOpen && candidateC >= 640) {
      sidebarMode = 'expanded';
      sidebarWidth = 220;
    } else {
      sidebarMode = 'collapsed';
      sidebarWidth = 60;
    }
  }

  let C = Math.max(0, W - sidebarWidth - 2 * padding);
  const sourceSplitAllowed = C - 420 - 16 >= 560;
  if (sourceViewerOpen && sourceSplitAllowed) {
    C = Math.max(0, C - 420 - 16);
  }

  const settingsSidebarMode: 'sidebar' | 'horizontal' = W >= 800 ? 'sidebar' : 'horizontal';
  const settingsContentWidth = settingsSidebarMode === 'sidebar' ? W - 190 - 48 : W - 32;

  return {
    windowWidth,
    windowHeight,
    effectiveWidth: W,
    contentWidth: C,
    padding,
    sidebarMode,
    sidebarWidth,
    isLarge,
    isMedium,
    isCompact,
    dashboardTwoCol: C >= 720,
    recentColumns: resolveRecentColumns(C),
    libraryFullColumns: C >= 940,
    libraryFilterMenu: C < 700,
    editorTwoColumns: C >= 900,
    outlineOpenByDefault: W >= 1000,
    outlineOverlayInReading: C < 600,
    sourceSplitAllowed,
    ratingColumns: resolveRatingColumns(C),
    settingsSidebarMode,
    settingsStackControls: settingsContentWidth < 480,
  };
}
