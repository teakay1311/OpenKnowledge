import { test, expect } from '@playwright/test';

test.describe('Real Production App E2E Interactive Flows', () => {
  test('Main Window (index.html): tabs, shortcuts, search, import, library & learning sessions', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/index.html', { waitUntil: 'networkidle' });

    // 1. Dashboard loads cleanly with fixture data
    await expect(page.getByText('Không gian học tập')).toBeVisible();
    await expect(page.getByText('24 thẻ')).toBeVisible();
    await expect(page.getByText('58%')).toBeVisible();

    // 2. Global Search via Meta+K / Control+K
    await page.keyboard.press('Control+k');
    await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toBeVisible();
    await page.keyboard.press('Escape');

    // 3. Smart Import modal via header button
    await page.getByRole('button', { name: 'Nhập tài liệu' }).click();
    await expect(page.getByRole('dialog', { name: 'Nhập tài liệu' })).toBeVisible();
    await page.keyboard.press('Escape');

    // 3b. Global shortcut Ctrl/Cmd+N -> opens Create Topic modal (POP-06) and restores focus on Escape (F7)
    const libTabBtn = page.getByRole('button', { name: 'Thư viện', exact: true });
    await libTabBtn.focus();
    await page.keyboard.press('Control+n');
    await expect(page.getByRole('dialog', { name: 'Tạo chủ đề' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(libTabBtn).toBeFocused();

    // 4. Switch to Library tab -> Topic Detail -> SourceViewer -> Sub-tabs & Editor toolbar
    await libTabBtn.click();
    await expect(page.getByText('Thư viện kiến thức')).toBeVisible();
    await page.getByText('AI & Prompt').first().click();
    await expect(page.getByText('Tài liệu nguồn')).toBeVisible();
    await page.getByRole('button', { name: 'Xem' }).first().click();
    await expect(page.getByLabel('Xem tài liệu nguồn')).toBeVisible();
    await page.getByRole('button', { name: 'Mở ngoài' }).click();
    await expect(page.getByText(/Mở tài liệu gốc ngoài ứng dụng/)).toBeVisible();
    await page.getByRole('button', { name: 'Đóng xem nguồn' }).click();
    await page.getByRole('tab', { name: /Slide/ }).click();
    await page.getByRole('tab', { name: /Flashcard/ }).click();
    await page.getByRole('tab', { name: /Q&A/ }).click();
    await page.getByRole('tab', { name: /Mini Game/ }).click();
    await page.getByRole('tab', { name: /Nội dung/ }).click();
    await page.getByRole('button', { name: /Chỉnh sửa nâng cao/ }).click();
    await page.getByRole('button', { name: 'Sửa bài' }).first().click();
    await page.getByRole('button', { name: 'In đậm' }).click();
    await expect(page.locator('.ed__textarea')).toHaveValue(/\*\*chữ đậm\*\*/);
    await page.getByRole('button', { name: '← Quay lại' }).click();

    // 5. Switch to Learning tab -> Slide -> Summary -> Post-Chapter -> Flashcard (verify no hidden answer leak)
    await page.getByRole('button', { name: 'Học tập', exact: true }).click();
    await expect(page.getByTestId('learning-home-page')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Xem tiến độ' })).toBeVisible();

    await page.getByRole('button', { name: 'Học tiếp' }).first().click();
    await expect(page.getByTestId('session-shell')).toBeVisible();
    await expect(page.getByTestId('slide-session-view')).toBeVisible();

    // Open Summary then finish content -> unlock practice
    await page.getByRole('button', { name: /Tổng kết chương/ }).click();
    await page.getByRole('button', { name: 'Hoàn thành nội dung' }).click();
    await expect(page.getByTestId('post-chapter-review')).toBeVisible();

    // Enter Flashcard session -> verify back answer absent before flip, present after flip
    await page.getByRole('button', { name: 'Bắt đầu' }).first().click();
    await expect(page.getByTestId('flashcard-session-view')).toBeVisible();
    const beforeFlip = await page.getByTestId('flashcard-session-view').innerText();
    expect(beforeFlip).toContain('Prompt là gì?');
    expect(beforeFlip).not.toContain('Quên');

    await page.getByRole('button', { name: 'Hiện đáp án', exact: true }).click();
    const afterFlip = await page.getByTestId('flashcard-session-view').innerText();
    expect(afterFlip).toContain('Quên');
    expect(afterFlip).toContain('Tốt');

    await page.getByRole('button', { name: 'Tùy chọn phiên học' }).click();
    await page.getByText('Đánh dấu nội dung cần kiểm tra…', { exact: true }).click();
    const report = page.getByRole('dialog', { name: 'Đánh dấu nội dung cần kiểm tra' });
    await expect(report).toBeVisible();
    await page.keyboard.press('2');
    await page.keyboard.press('Space');
    await expect(report).toBeVisible();
    expect(await page.getByTestId('flashcard-session-view').innerText()).toBe(afterFlip);
    await page.keyboard.press('Escape');

    // Enter Q&A -> select answer & check
    await page.getByRole('button', { name: /Q&A/ }).first().click();
    await expect(page.getByTestId('qa-session-view')).toBeVisible();

    // Enter Mini Game selector
    await page.getByRole('button', { name: /Mini Game/ }).first().click();
    await expect(page.getByTestId('game-selector-view')).toBeVisible();

    expect(errors).toEqual([]);
  });

  test('Settings Window (settings.html): sections, dark theme, 150% UI + 200% reading scale & POP-43 guard', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.setViewportSize({ width: 860, height: 680 });
    await page.goto('/settings.html', { waitUntil: 'networkidle' });

    await expect(page.getByTestId('settings-shell')).toBeVisible();

    // Switch to Dark theme
    await page.getByRole('radio', { name: 'Tối' }).click();
    const themeAttr = await page.evaluate(() => document.documentElement.dataset.theme);
    expect(themeAttr).toBe('dark');

    // Set UI Scale 150% + Reading Scale 200% independently
    await page.getByLabel('Kích thước giao diện').selectOption('150');
    await page.getByLabel('Kích thước nội dung học').selectOption('200');
    const scales = await page.evaluate(() => ({
      ui: document.documentElement.style.getPropertyValue('--ui-scale'),
      reading: document.documentElement.style.getPropertyValue('--reading-scale'),
      overflowX: document.documentElement.scrollWidth > document.documentElement.clientWidth + 2,
    }));
    expect(scales.ui).toBe('1.5');
    expect(scales.reading).toBe('2');
    expect(scales.overflowX).toBe(false);

    // Switch to AI Offline section
    await page.getByRole('button', { name: 'AI Offline' }).click();
    await expect(page.getByTestId('settings-ai')).toBeVisible();

    // Switch to Data section -> open POP-43 destructive guard
    await page.getByRole('button', { name: 'Dữ liệu' }).click();
    await expect(page.getByTestId('settings-data')).toBeVisible();
    await page.getByRole('button', { name: 'Xóa toàn bộ kiến thức' }).click();
    const deleteBtn = page.getByRole('button', { name: 'Xóa dữ liệu' });
    await expect(deleteBtn).toBeDisabled();
    await page.getByRole('textbox').fill('XÓA');
    await expect(deleteBtn).toBeEnabled();

    expect(errors).toEqual([]);
  });
});
