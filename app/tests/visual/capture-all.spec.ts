import { test, expect } from '@playwright/test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

interface ManifestRecord {
  id: string;
  state: string;
  title: string;
  theme: 'light' | 'dark';
  png: string;
  width: number;
  height: number;
  kind: string;
}

const THIS_DIR = fileURLToPath(new URL('.', import.meta.url));
const APP_DIR = resolve(THIS_DIR, '../..');
const PACK_DIR = resolve(APP_DIR, '../Knowledge_UI_Reference_Pack_V3.0');
const OUT_DIR = resolve(APP_DIR, '.visual-output');
const SHOT_DIR = resolve(OUT_DIR, 'shots');

const rawManifest = JSON.parse(readFileSync(resolve(PACK_DIR, 'manifest.json'), 'utf8'));
const allRecords: ManifestRecord[] = Array.isArray(rawManifest)
  ? rawManifest
  : (Object.values(rawManifest).find((v) => Array.isArray(v)) as ManifestRecord[]);

// Deduplicate by target png path (388 unique images across Light + Dark)
const uniqueByPng = new Map<string, ManifestRecord>();
for (const rec of allRecords) {
  if (!uniqueByPng.has(rec.png)) {
    uniqueByPng.set(rec.png, rec);
  }
}
const targets = Array.from(uniqueByPng.values());

test('captures all unique Reference Pack V3.0 states (Light + Dark) with zero runtime errors', async ({ page }) => {
  mkdirSync(SHOT_DIR, { recursive: true });
  const errors: string[] = [];
  page.on('pageerror', (err) => errors.push(`pageerror: ${err.message}`));

  const captured: {
    id: string;
    state: string;
    theme: string;
    title: string;
    width: number;
    height: number;
    kind: string;
    refPng: string;
    actualPng: string;
    overflowX: boolean;
    clippedButtons: number;
    bodyOverflowY: number;
  }[] = [];

  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/harness.html?id=UI-001&state=default&theme=light&w=1280&h=800', {
    waitUntil: 'domcontentloaded',
  });
  await page.waitForSelector('[data-harness-ready="true"]', { timeout: 15_000 });

  for (const rec of targets) {
    await page.setViewportSize({ width: rec.width, height: rec.height });
    await page.evaluate(
      ([nextId, nextState, nextTheme, w, h]) => {
        const win = window as unknown as {
          __setHarness?: (a: string, b: string, c: 'light' | 'dark', d: number, e: number) => void;
        };
        win.__setHarness?.(nextId, nextState, nextTheme as 'light' | 'dark', w, h);
        window.scrollTo(0, 0);
      },
      [rec.id, rec.state, rec.theme, rec.width, rec.height] as const,
    );
    await page.waitForSelector(
      `[data-harness-ready="true"][data-harness-id="${rec.id}"][data-harness-state="${rec.state}"]`,
      { timeout: 5_000 },
    );
    await page.evaluate(
      () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
    );

    const geometry = await page.evaluate(() => {
      const overflowX = document.documentElement.scrollWidth > document.documentElement.clientWidth + 2;
      let clippedButtons = 0;
      const dialogFooterBtns = document.querySelectorAll('.k-dialog__footer button');
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      for (const btn of dialogFooterBtns) {
        const r = btn.getBoundingClientRect();
        if (r.width === 0 || r.height === 0 || r.right > vw + 2 || r.bottom > vh + 2) {
          clippedButtons += 1;
        }
      }
      let bodyOverflowY = 0;
      const dialogBodies = document.querySelectorAll('.k-dialog__body, .imp-files');
      for (const el of dialogBodies) {
        const delta = Math.ceil(el.scrollHeight - el.clientHeight);
        if (delta > 2) {
          bodyOverflowY = Math.max(bodyOverflowY, delta);
        }
      }
      return { overflowX, clippedButtons, bodyOverflowY };
    });

    const slug = `${rec.id.toLowerCase()}-${rec.state}-${rec.theme}.png`;
    const actualPath = resolve(SHOT_DIR, slug);
    await page.screenshot({ path: actualPath, fullPage: false });

    captured.push({
      id: rec.id,
      state: rec.state,
      theme: rec.theme,
      title: rec.title,
      width: rec.width,
      height: rec.height,
      kind: rec.kind,
      refPng: rec.png,
      actualPng: `shots/${slug}`,
      overflowX: geometry.overflowX,
      clippedButtons: geometry.clippedButtons,
      bodyOverflowY: geometry.bodyOverflowY,
    });
  }

  writeFileSync(resolve(OUT_DIR, 'captured.json'), JSON.stringify(captured, null, 2));
  const clippedTotal = captured.reduce((acc, c) => acc + c.clippedButtons, 0);
  const overflowingBodies = captured
    .filter((c) => c.bodyOverflowY > 0)
    .map((c) => `${c.id}/${c.state} (${c.theme}, ${c.width}x${c.height}): +${c.bodyOverflowY}px`);
  expect(errors, `Runtime page errors:\n${errors.join('\n')}`).toEqual([]);
  expect(clippedTotal, `Clipped modal footer buttons detected across captured screens`).toBe(0);
  expect(
    overflowingBodies,
    `Modal body vertical overflow detected on ${overflowingBodies.length} screen(s):\n${overflowingBodies.join('\n')}`,
  ).toEqual([]);
  expect(captured.length).toBe(targets.length);
});
