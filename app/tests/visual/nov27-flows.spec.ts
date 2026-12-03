import {expect,test} from '@playwright/test';

test('slide menu cannot create a fake practice result',async({page})=>{
 await page.goto('/index.html');await page.getByRole('button',{name:'Học tập',exact:true}).click();await page.getByRole('button',{name:'Học tiếp'}).first().click();
 await page.getByTestId('slide-session-view').waitFor();await page.getByRole('button',{name:'Tùy chọn phiên học'}).click();
 await expect(page.getByRole('menuitem',{name:'Kết thúc phiên…'})).toHaveCount(0);await expect(page.getByRole('menuitem',{name:'Tùy chọn luyện tập…'})).toHaveCount(0);
});
test('slide navigation resets on exit and total review has a return button',async({page})=>{
 await page.goto('/index.html');await page.getByRole('button',{name:'Học tập',exact:true}).click();await page.getByRole('button',{name:'Học tiếp'}).first().click();
 await page.getByTestId('slide-session-view').locator('button').filter({hasText:/\d+\s*\/\s*\d+/}).first().click();
 await expect(page.getByText('Danh sách Slide',{exact:true})).toBeVisible();
 await page.locator('.session-shell__header').getByRole('button',{name:'Học tập',exact:true}).click();
 await page.getByRole('button',{name:'Học tiếp'}).first().click();await expect(page.getByText('Danh sách Slide',{exact:true})).toHaveCount(0);
 await page.locator('.session-shell__header').getByRole('button',{name:'Học tập',exact:true}).click();
 await page.getByRole('button',{name:/Tổng ôn/}).first().click();await page.getByRole('button',{name:'Quay về Học tập',exact:true}).click();await expect(page.getByTestId('learning-home-page')).toBeVisible();
});
test('English Library updates its labels while preserving topic data',async({page})=>{
 await page.goto('/index.html');await page.getByRole('button',{name:'Cài đặt',exact:true}).click();await page.getByLabel('Ngôn ngữ').selectOption('en');await page.keyboard.press('Escape');
 await page.getByRole('button',{name:'Library',exact:true}).click();
 await expect(page.getByRole('heading',{name:'Knowledge library'})).toBeVisible();
 await expect(page.getByText('Topic',{exact:true})).toBeVisible();
 await expect(page.getByText('Folder',{exact:true})).toBeVisible();
 await expect(page.getByText('AI & Prompt',{exact:true}).first()).toBeVisible();
});

test('source search stays local and Escape closes only the top drawer',async({page})=>{
 await page.goto('/index.html');await page.getByRole('button',{name:'Thư viện',exact:true}).click();await page.getByText('AI & Prompt',{exact:true}).first().click();
 await page.getByRole('button',{name:/Phần cần kiểm tra/}).first().click();
 const issues=page.getByRole('complementary',{name:'Phần cần kiểm tra',exact:false});await expect(issues).toBeVisible();
 // Build the nested drawer state through its existing source action; the backdrop blocks pointer interaction.
 await page.getByRole('button',{name:'Xem nguồn',exact:true}).first().evaluate((el:HTMLButtonElement)=>el.click());
 const viewer=page.getByLabel('Xem tài liệu nguồn',{exact:true});await expect(viewer).toBeVisible();
 await page.keyboard.press('Control+f');await expect(page.getByPlaceholder(/Tìm văn bản trong nguồn/)).toBeFocused();
 await expect(page.getByPlaceholder(/Tìm trong kiến thức/)).toHaveCount(0);
 // The find bar is the top layer, so the first Escape closes it and leaves the viewer open.
 await page.keyboard.press('Escape');await expect(page.getByPlaceholder(/Tìm văn bản trong nguồn/)).toHaveCount(0);await expect(viewer).toBeVisible();
 await page.keyboard.press('Escape');await expect(viewer).toHaveCount(0);await expect(issues).toBeVisible();
 await page.keyboard.press('Escape');await expect(issues).toHaveCount(0);
});


test('English detach and Q&A validation stay localized in the real Library flow',async({page})=>{
 await page.goto('/index.html');await page.getByRole('button',{name:'Cài đặt',exact:true}).click();await page.getByLabel('Ngôn ngữ').selectOption('en');await page.keyboard.press('Escape');
 await page.getByRole('button',{name:'Library',exact:true}).click();await page.getByText('AI & Prompt',{exact:true}).first().click();
 await page.getByRole('button',{name:/Source options/}).first().click();await page.getByRole('menuitem',{name:'Detach source',exact:true}).click();
 const detach=page.getByRole('dialog',{name:'Detach source?',exact:true});await expect(detach).toContainText('from this topic');await expect(detach).not.toContainText('khỏi chủ đề');await detach.getByRole('button',{name:'Cancel',exact:true}).click();
 await page.getByRole('button',{name:/Advanced editing/}).click();await page.getByRole('tab',{name:'Q&A',exact:true}).click();await page.getByRole('button',{name:'+ Add question',exact:true}).click();
 const editor=page.getByRole('dialog',{name:'Edit Q&A',exact:true});await editor.getByLabel('Question',{exact:true}).fill('Keep question');
 const fields=editor.locator('.lp-opt-row input[type="text"]');
 await expect(fields).toHaveCount(2);await fields.nth(0).fill('Same');await fields.nth(1).fill('Same');
 await expect(editor.getByRole('status')).toHaveText('At least two distinct answer options are required.');await expect(editor.getByRole('button',{name:'Apply',exact:true})).toBeDisabled();
 await fields.nth(1).fill('Different');
 await expect(editor.getByRole('status')).toHaveText('Select a correct answer option with nonempty text.');
 await expect(editor.getByRole('button',{name:'Apply',exact:true})).toBeDisabled();
 await expect(editor.getByRole('button',{name:'Save draft',exact:true})).toBeEnabled();
 await editor.getByRole('radio').nth(1).check();
 await expect(editor.getByRole('status')).toHaveCount(0);
 await expect(editor.getByRole('button',{name:'Apply',exact:true})).toBeEnabled();
 await expect(editor.getByRole('radio').nth(1)).toBeChecked();
 await expect(editor.getByLabel('Question',{exact:true})).toHaveValue('Keep question');
 await expect(fields.nth(0)).toHaveValue('Same');await expect(fields.nth(1)).toHaveValue('Different');
 await page.screenshot({path:test.info().outputPath('english-qa-valid-selection.png')});
 await editor.getByRole('button',{name:'Cancel',exact:true}).click();
 await expect(editor).toHaveCount(0);
});
