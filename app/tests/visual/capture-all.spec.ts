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

    const overflowX = await page.evaluate(() => {
      return document.documentElement.scrollWidth > document.documentElement.clientWidth + 2;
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
      overflowX,
    });
  }

  writeFileSync(resolve(OUT_DIR, 'captured.json'), JSON.stringify(captured, null, 2));
  expect(errors, `Runtime page errors:\n${errors.join('\n')}`).toEqual([]);
  expect(captured.length).toBe(targets.length);
});
