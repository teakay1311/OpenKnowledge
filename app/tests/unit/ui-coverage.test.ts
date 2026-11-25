import { describe, it, expect } from 'vitest';
import { render } from '@testing-library/svelte';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

import SlideTemplateRenderer from '../../src/components/templates/SlideTemplateRenderer.svelte';
import FlashcardTemplateRenderer from '../../src/components/templates/FlashcardTemplateRenderer.svelte';
import QaTemplateRenderer from '../../src/components/templates/QaTemplateRenderer.svelte';
import GameTemplateRenderer from '../../src/components/templates/GameTemplateRenderer.svelte';
import {
  TEMPLATE_SLIDE_SAMPLES,
  FIXTURE_FLASHCARDS,
  FIXTURE_QA_ITEMS,
  FIXTURE_GAMES,
} from '../../src/lib/fixtures/app.fixture';
import { settingsStore } from '../../src/lib/stores/settings.svelte';

const APP_DIR = process.cwd();

describe('All 19 Fixed Learning Templates Coverage', () => {
  it('renders all 8 Slide templates (S-T01..S-T08)', () => {
    const ids = ['S-T01', 'S-T02', 'S-T03', 'S-T04', 'S-T05', 'S-T06', 'S-T07', 'S-T08'] as const;
    for (const id of ids) {
      const { container, unmount } = render(SlideTemplateRenderer, {
        props: { payload: TEMPLATE_SLIDE_SAMPLES[id] },
      });
      const el = container.querySelector(`[data-template-id="${id}"]`);
      expect(el, `Missing rendered template ${id}`).not.toBeNull();
      unmount();
    }
  });

  it('renders all 3 Flashcard templates (F-T01..F-T03) and NEVER leaks back answer in DOM before flip (§8.8)', () => {
    for (const card of FIXTURE_FLASHCARDS) {
      const { container, unmount } = render(FlashcardTemplateRenderer, {
        props: { card, flipped: false, onFlip: () => {} },
      });
      expect(container.querySelector(`[data-template-id="${card.templateId}"]`)).not.toBeNull();
      expect(container.textContent).not.toContain(card.backAnswer);
      expect(container.textContent).toContain(card.frontPrompt);
      unmount();

      const flippedRender = render(FlashcardTemplateRenderer, {
        props: { card, flipped: true, onFlip: () => {} },
      });
      expect(flippedRender.container.textContent).toContain(card.backAnswer);
      flippedRender.unmount();
    }
  });

  it('renders all 4 Q&A templates (Q-T01..Q-T04) and NEVER leaks explanation before submission (§8.9)', () => {
    for (const item of FIXTURE_QA_ITEMS) {
      const { container, unmount } = render(QaTemplateRenderer, {
        props: { item, phase: 'before' },
      });
      expect(container.querySelector(`[data-template-id="${item.templateId}"]`)).not.toBeNull();
      if (item.explanation) {
        expect(container.textContent).not.toContain(item.explanation);
      }
      unmount();
    }
  });

  it('renders all 4 Mini Game templates (G-T01..G-T04)', () => {
    const rounds = [
      FIXTURE_GAMES.matching,
      FIXTURE_GAMES.order,
      FIXTURE_GAMES.find,
      FIXTURE_GAMES.complete,
    ];
    for (const data of rounds) {
      const { container, unmount } = render(GameTemplateRenderer, {
        props: { data, mode: 'before' },
      });
      expect(container.querySelector(`[data-template-id="${data.templateId}"]`)).not.toBeNull();
      unmount();
    }
  });
});

describe('Scale Independence & Production Bundle Hygiene', () => {
  it('supports 150% UI scale + 200% reading scale independently without compounding', () => {
    settingsStore.resetAll();
    settingsStore.update('appearance.ui_scale', 150);
    settingsStore.update('appearance.reading_scale', 200);
    expect(document.documentElement.style.getPropertyValue('--ui-scale')).toBe('1.5');
    expect(document.documentElement.style.getPropertyValue('--reading-scale')).toBe('2');
    settingsStore.resetAll();
  });

  it('has ZERO undefined CSS custom property var(--...) references across all app/src files', () => {
    const stylesDir = resolve(APP_DIR, 'src/styles');
    const defined = new Set<string>();
    for (const f of readdirSync(stylesDir)) {
      if (!f.endsWith('.css')) continue;
      const css = readFileSync(resolve(stylesDir, f), 'utf8');
      for (const m of css.matchAll(/(--[a-zA-Z0-9_-]+)\s*:/g)) {
        defined.add(m[1]);
      }
    }

    const collectFiles = (dir: string): string[] => {
      const out: string[] = [];
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const full = resolve(dir, entry.name);
        if (entry.isDirectory()) out.push(...collectFiles(full));
        else if (entry.name.endsWith('.svelte') || entry.name.endsWith('.css')) out.push(full);
      }
      return out;
    };

    const missing: string[] = [];
    for (const file of collectFiles(resolve(APP_DIR, 'src'))) {
      const txt = readFileSync(file, 'utf8');
      const localVars = new Set<string>();
      for (const m of txt.matchAll(/(--[a-zA-Z0-9_-]+)\s*:/g)) localVars.add(m[1]);
      for (const m of txt.matchAll(/var\((--[a-zA-Z0-9_-]+)/g)) {
        if (!defined.has(m[1]) && !localVars.has(m[1])) {
          missing.push(`${m[1]} in ${file.replace(APP_DIR + '/', '')}`);
        }
      }
    }
    expect(missing).toEqual([]);
  });

  it('excludes dev harness and external network URLs from production dist/ bundle', () => {
    const distDir = resolve(APP_DIR, 'dist');
    if (!existsSync(distDir)) return;
    const htmlFiles = readdirSync(distDir).filter((f) => f.endsWith('.html'));
    expect(htmlFiles.sort()).toEqual(['index.html', 'settings.html']);
    expect(existsSync(resolve(distDir, 'harness.html'))).toBe(false);

    const assetsDir = resolve(distDir, 'assets');
    if (existsSync(assetsDir)) {
      const files = readdirSync(assetsDir);
      for (const f of files) {
        expect(f.toLowerCase()).not.toContain('harness');
        if (f.endsWith('.css')) {
          const css = readFileSync(resolve(assetsDir, f), 'utf8');
          expect(css).not.toMatch(/https?:\/\//i);
        }
      }
    }
  });
});
