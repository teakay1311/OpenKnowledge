import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { render, fireEvent } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { computeLayoutMetrics } from '../../src/lib/stores/layout';
import { DEFAULT_SETTINGS, settingsStore } from '../../src/lib/stores/settings.svelte';
import Button from '../../src/components/primitives/Button.svelte';
import Toggle from '../../src/components/primitives/Toggle.svelte';
import ConfirmDialog from '../../src/components/primitives/ConfirmDialog.svelte';

const currentDir = dirname(fileURLToPath(import.meta.url));

describe('Design System Tokens Parity', () => {
  it('matches all 29 light & dark color tokens from design-tokens.json', () => {
    const tokensJson = JSON.parse(
      readFileSync(
        resolve(currentDir, '../../../Knowledge_UI_Reference_Pack_V3.0/design-tokens.json'),
        'utf-8',
      ),
    );
    const tokensCss = readFileSync(resolve(currentDir, '../../src/styles/tokens.css'), 'utf-8');

    const normalize = (v: string) => v.toLowerCase().replace(/\s+/g, '');
    const cssNorm = normalize(tokensCss);

    for (const [token, value] of Object.entries(tokensJson.colors.light as Record<string, string>)) {
      const normalizedVal = value === 'rgba(0,0,0,.32)' ? 'rgba(0,0,0,0.32)' : value;
      expect(cssNorm).toContain(normalize(`${token}:${normalizedVal}`));
    }
    for (const [token, value] of Object.entries(tokensJson.colors.dark as Record<string, string>)) {
      const normalizedVal = value === 'rgba(0,0,0,.48)' ? 'rgba(0,0,0,0.48)' : value;
      expect(cssNorm).toContain(normalize(`${token}:${normalizedVal}`));
    }
  });

  it('has exactly 31 canonical settings default keys matching Spec Part O', () => {
    expect(Object.keys(DEFAULT_SETTINGS)).toHaveLength(31);
    expect(DEFAULT_SETTINGS['appearance.theme']).toBe('system');
    expect(DEFAULT_SETTINGS['appearance.locale']).toBe('vi');
    expect(DEFAULT_SETTINGS['appearance.ui_scale']).toBe(100);
    expect(DEFAULT_SETTINGS['appearance.reading_scale']).toBe(100);
    expect(DEFAULT_SETTINGS['ai.enabled']).toBe(false);
    expect(DEFAULT_SETTINGS['audio.enabled']).toBe(false);
  });
});

describe('Dual Independent Scale Engine (§9.2)', () => {
  it('keeps reading scale independent from UI scale without multiplying', () => {
    settingsStore.resetAll();
    settingsStore.update('appearance.ui_scale', 125);
    settingsStore.update('appearance.reading_scale', 150);

    const root = document.documentElement;
    expect(root.style.getPropertyValue('--ui-scale')).toBe('1.25');
    expect(root.style.getPropertyValue('--reading-scale')).toBe('1.5');
    settingsStore.resetAll();
  });
});

describe('Deterministic Container Breakpoints (§11.1)', () => {
  it('computes Large desktop 1280x800 @ 100%', () => {
    const m = computeLayoutMetrics(1280, 800, 100, 'auto', null);
    expect(m.isLarge).toBe(true);
    expect(m.sidebarMode).toBe('expanded');
    expect(m.sidebarWidth).toBe(220);
    expect(m.padding).toBe(32);
    expect(m.contentWidth).toBe(996);
    expect(m.dashboardTwoCol).toBe(true);
    expect(m.recentColumns).toBe(3);
    expect(m.libraryFullColumns).toBe(true);
  });

  it('computes Compact 760x520 @ 100%', () => {
    const m = computeLayoutMetrics(760, 520, 100, 'auto', null);
    expect(m.isCompact).toBe(true);
    expect(m.sidebarMode).toBe('collapsed');
    expect(m.sidebarWidth).toBe(60);
    expect(m.padding).toBe(16);
    expect(m.contentWidth).toBe(668);
    expect(m.dashboardTwoCol).toBe(false);
    expect(m.recentColumns).toBe(2);
    expect(m.libraryFullColumns).toBe(false);
  });

  it('computes Settings horizontal nav at 640x480 and at 860x680 @ 150% UI scale', () => {
    const mCompact = computeLayoutMetrics(640, 480, 100, 'auto', null);
    expect(mCompact.settingsSidebarMode).toBe('horizontal');

    const mScaled = computeLayoutMetrics(860, 680, 150, 'auto', null);
    expect(mScaled.effectiveWidth).toBeCloseTo(573.33, 1);
    expect(mScaled.settingsSidebarMode).toBe('horizontal');
  });
});

describe('Primitives accessibility & interactions', () => {
  it('disables button when loading and exposes aria-busy', () => {
    const { getByRole } = render(Button, {
      props: { variant: 'primary', loading: true, actionId: 'TEST-BTN', ariaLabel: 'Đang lưu' },
    });
    const btn = getByRole('button');
    expect(btn).toBeDisabled();
    expect(btn).toHaveAttribute('aria-busy', 'true');
    expect(btn).toHaveAttribute('data-action-id', 'TEST-BTN');
  });

  it('toggles switch role properly', async () => {
    let val = false;
    const { getByRole } = render(Toggle, {
      props: {
        checked: false,
        ariaLabel: 'Bật âm thanh',
        onchange: (next: boolean) => {
          val = next;
        },
      },
    });
    const sw = getByRole('switch');
    expect(sw).toHaveAttribute('aria-checked', 'false');
    await fireEvent.click(sw);
    expect(val).toBe(true);
  });

  it('enforces exact confirmation text match on destructive ConfirmDialog (POP-43)', async () => {
    let confirmed = false;
    const { getByRole, getByPlaceholderText } = render(ConfirmDialog, {
      props: {
        title: 'Xóa toàn bộ kiến thức?',
        description: 'Hành động không thể hoàn tác.',
        confirmLabel: 'Xóa dữ liệu',
        destructive: true,
        requireTextMatch: 'XÓA',
        popId: 'POP-43',
        onCancel: () => {},
        onConfirm: () => {
          confirmed = true;
        },
      },
    });
    const confirmBtn = getByRole('button', { name: 'Xóa dữ liệu' });
    expect(confirmBtn).toBeDisabled();
    await fireEvent.input(getByPlaceholderText('XÓA'), { target: { value: 'XÓA' } });
    expect(confirmBtn).not.toBeDisabled();
    await fireEvent.click(confirmBtn);
    expect(confirmed).toBe(true);
  });
});
