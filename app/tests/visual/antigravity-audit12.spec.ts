import { expect, test, type Page } from '@playwright/test';
import type { EntityNodeProjection, TopicProjection } from '../../src/lib/ipc/commands';

const definition = 'Tập hợp hữu hạn các bước để giải quyết một bài toán.';

function fixtureEntity(
  id: string,
  parent_id: string | null,
  kind: string,
  title: string,
  sort_order: number,
  template_id?: string,
  payload: Record<string, unknown> = {},
): EntityNodeProjection {
  return { id, parent_id, kind, title, sort_order, template_id, payload,
    completed: false, status: 'valid', current_revision_id: `${id}-revision` };
}

async function openTopic(page: Page, variant: 'default' | 'protected' | 'catalogueOnly' = 'default', beforeOpen?: (page: Page) => Promise<void>) {
  const slides = ['Slide dài', 'Slide giữa', 'Slide cuối'].map((title, index) =>
    fixtureEntity(`slide-${index}`, 'lesson', 'slide', title, index, 'S-T02', {
      title,
      definition: index === 0 ? 'Nội dung bài học có nhiều dòng. '.repeat(300) : 'Nội dung ngắn.',
      explanation: '',
    }),
  );
  const editor: TopicProjection = {
    id: 'postfix-topic', folder_id: 'folder', folder_name: 'Chưa phân loại', title: 'Chủ đề hồi quy',
    description: '', kind: 'structured', metadata_rev: 1, completed_lessons: 0, valid_lessons: 1,
    readiness: 'ready', open_issue_count: 0, sources: [], issues: [],
    entities: [
      fixtureEntity('chapter', null, 'chapter', 'Chương A', 0),
      fixtureEntity('lesson', 'chapter', 'lesson', 'Bài A', 0),
      ...slides,
      fixtureEntity('card', 'lesson', 'flashcard', 'Thuật toán', 0, 'F-T02', {
        template_id: 'F-T02', term: 'Thuật toán', definition,
      }),
    ],
  };
  if (variant === 'protected') {
    editor.sources = [{ id: 'protected-source', filename: 'Protected.pdf', format: 'pdf', byte_length: 100, page_count: 1, is_missing: false }];
  }
  await page.addInitScript(({ topic, catalogueOnly }) => {
    const publicTopic = structuredClone(topic);
    delete publicTopic.entities.find((entity) => entity.id === 'card')?.payload.definition;
    // A second topic is listed as a summary only, so its detail has to be read before editing.
    const summaryTopic = { ...structuredClone(publicTopic), id: 'summary-topic', title: 'Chủ đề chờ tải' };
    const calls: Array<[string, Record<string, unknown>]> = [];
    const callbacks: Record<number, (event: unknown) => void> = {};
    const listeners: Record<string, number> = {};
    let callbackId = 0;
    Object.assign(window, {
      postfixCallbacks: callbacks, postfixListeners: listeners,
      postfixFixture: { publicTopic, editor: topic, summaryTopic },
      postfixCalls: calls,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: (callback: (event: unknown) => void) => { callbacks[++callbackId] = callback; return callbackId; },
        invoke: async (command: string, args: Record<string, unknown> = {}) => {
          if (command === 'plugin:event|listen') { listeners[String(args.event)] = Number(args.handler); return 1; }
          if (command.startsWith('plugin:')) return 1;
          calls.push([command, args]);
          const values: Record<string, unknown> = {
            bootstrap_app: { database_generation_id: 'fixture', data_revision: 1, data_dir: '/fixture' },
            get_settings_snapshot: { values: {}, data_revision: 1 },
            get_library_snapshot: catalogueOnly
              ? [publicTopic, { ...summaryTopic, catalogue_only: true, entities: [] }]
              : [publicTopic],
            get_topic_detail: args.topicId === 'summary-topic'
              ? summaryTopic
              : args.forEditor === true ? topic : publicTopic,
            get_dashboard_snapshot: { active_topic_count: 1, valid_lessons: topic.valid_lessons, completed_lessons: 0, progress_percent: 0, due_count: 0, due_topic_count: 0, reviewed_today_unique: 0, daily_review: { action: 'none', waiting_only: false }, resume: { action: 'start_lesson', topic_id: topic.id }, recent_topics: [publicTopic], new_topics: [], chapter_flashcard_review: {} },
            get_task_snapshot: [],
            get_search_page: { items: [], next_cursor: null },
            list_folders: [],
            record_topic_access: true,
            load_content_draft: null,
            load_content_editor_draft: null,
            save_content_draft: 'fixture-draft',
            publish_content_revision: true,
            complete_lesson: true,
            render_source_page: { source_version_id: args.sourceVersionId, filename: 'Protected.pdf', format: 'markdown', page: args.page, total_pages: 1, is_missing: false, image_data_url: null, text_content: 'Nội dung nguồn để tìm kiếm' },
          };
          return { status: 'ok', data: values[command], database_generation_id: 'fixture', data_revision: 1 };
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, { topic: editor, catalogueOnly: variant === 'catalogueOnly' });
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto('/index.html');
  await page.getByRole('button', { name: 'Thư viện', exact: true }).click();
  if (beforeOpen) await beforeOpen(page);
  await page.getByRole('button', { name: variant === 'catalogueOnly' ? /^Chủ đề chờ tải/ : /^Chủ đề hồi quy/ }).click();
}

test('audit #1 the review panel waits for a loaded topic detail', async ({ page }) => {
  await openTopic(page, 'catalogueOnly', async (target) => {
    // Gate the detail read so the panel flag is set while the topic is still a summary.
    await target.evaluate(() => {
      const w = window as unknown as Record<string, unknown>;
      let release!: () => void;
      const gate = new Promise<void>((resolve) => { release = resolve; });
      w.auditReleaseDetail = () => release();
      const internals = w.__TAURI_INTERNALS__ as { invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown> };
      const inner = internals.invoke;
      internals.invoke = async (command: string, args: Record<string, unknown> = {}) => {
        if (command === 'get_topic_detail' && args.topicId === 'summary-topic') await gate;
        return inner(command, args);
      };
    });
  });
  await page.evaluate(async () => {
    const statePath = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ statePath);
    // The Library quick action sets this flag right after starting the detail read.
    appStore.reviewPanelOpen = true;
  });
  const panel = page.getByRole('complementary', { name: 'Phần cần kiểm tra' });
  await expect(panel).toHaveCount(0);
  await page.evaluate(() => (window as unknown as { auditReleaseDetail: () => void }).auditReleaseDetail());
  await expect(panel).toBeVisible();
});

test('audit #1 a queued review panel stays closed after leaving the library', async ({ page }) => {
  await openTopic(page, 'catalogueOnly', async (target) => {
    // Gate the detail read so the panel flag is set while the topic is still a summary.
    await target.evaluate(() => {
      const w = window as unknown as Record<string, unknown>;
      let release!: () => void;
      const gate = new Promise<void>((resolve) => { release = resolve; });
      w.auditReleaseDetail = () => release();
      const internals = w.__TAURI_INTERNALS__ as { invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown> };
      const inner = internals.invoke;
      internals.invoke = async (command: string, args: Record<string, unknown> = {}) => {
        if (command === 'get_topic_detail' && args.topicId === 'summary-topic') await gate;
        return inner(command, args);
      };
    });
  });
  await page.evaluate(async () => {
    const statePath = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ statePath);
    // The Library quick action sets this flag right after starting the detail read.
    appStore.reviewPanelOpen = true;
  });
  const panel = page.getByRole('complementary', { name: 'Phần cần kiểm tra' });
  await expect(panel).toHaveCount(0);
  await page.getByRole('button', { name: 'Học tập', exact: true }).click();
  await page.evaluate(() => (window as unknown as { auditReleaseDetail: () => void }).auditReleaseDetail());
  await expect.poll(() => page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    return appStore.selectedTopic?.catalogueOnly;
  })).toBe(false);
  await expect(panel).toHaveCount(0);
  await page.getByRole('button', { name: 'Thư viện', exact: true }).click();
  await expect(panel).toHaveCount(0);
});

test('audit #5 a saved prefer_resume change refreshes the dashboard resume card', async ({ page }) => {
  await openTopic(page);
  await page.evaluate(async () => {
    const w = window as unknown as Record<string, unknown>;
    w.auditPreferResume = true;
    const internals = w.__TAURI_INTERNALS__ as { invoke: (command: string, args?: Record<string, unknown>) => Promise<any> };
    const inner = internals.invoke;
    internals.invoke = async (command: string, args: Record<string, unknown> = {}) => {
      const res = await inner(command, args);
      if (command === 'get_settings_snapshot') res.data.values = { 'advanced.prefer_resume': w.auditPreferResume };
      if (command === 'get_dashboard_snapshot') {
        res.data.resume = w.auditPreferResume
          ? { action: 'resume_session', session_id: 'fixture-session', topic_id: 'postfix-topic' }
          : { action: 'start_lesson', topic_id: 'postfix-topic' };
      }
      return res;
    };
    const statePath = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ statePath);
    // Read the dashboard once with the preference on, so the baseline card is the resumed session.
    await appStore.hydrateAll();
  });
  const resumeAction = () =>
    page.evaluate(async () => {
      const statePath = '/src/lib/stores/app-state.svelte.ts';
      return (await import(/* @vite-ignore */ statePath)).appStore.dashboardSnapshot?.resume?.action;
    });
  await expect.poll(resumeAction).toBe('resume_session');
  await page.evaluate(async () => {
    const w = window as unknown as Record<string, unknown>;
    w.auditPreferResume = false;
    // Only the settings store is refreshed here; the app effect has to re-read the dashboard.
    const settingsPath = '/src/lib/stores/settings.svelte.ts';
    const { settingsStore } = await import(/* @vite-ignore */ settingsPath);
    await settingsStore.hydrateFromBackend();
  });
  await expect.poll(resumeAction).toBe('start_lesson');
});

test('audit #6 search snippets render below the title row', async ({ page }) => {
  await openTopic(page);
  await page.evaluate(async () => {
    const w = window as unknown as Record<string, unknown>;
    const internals = w.__TAURI_INTERNALS__ as { invoke: (command: string, args?: Record<string, unknown>) => Promise<any> };
    const inner = internals.invoke;
    internals.invoke = async (command: string, args: Record<string, unknown> = {}) => {
      const res = await inner(command, args);
      if (command === 'get_search_page' && args.query) {
        res.data = {
          items: [{
            entity_id: 'card', topic_id: 'postfix-topic', group_kind: 'practice', entity_kind: 'flashcard',
            group_title: 'Nhóm', title: 'Thuật toán', subtitle: 'Chủ đề hồi quy · Chương A',
            snippet: { text: 'Đoạn trích dài cần nằm dưới tiêu đề', matches: [[0, 5]] },
          }],
          next_cursor: null,
        };
      }
      return res;
    };
  });
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox').fill('thuật');
  const title = page.locator('.gs-row__title').first();
  const snippet = page.locator('.gs-row__snippet').first();
  await expect(snippet).toBeVisible();
  const titleBox = await title.boundingBox();
  const snippetBox = await snippet.boundingBox();
  expect(snippetBox!.y).toBeGreaterThan(titleBox!.y + 4);
});

test('audit #8 Escape closes the source find bar before the viewer', async ({ page }) => {
  await openTopic(page, 'protected');
  await page.evaluate(async () => {
    const statePath = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ statePath);
    appStore.openSourceDocument('protected-source', 'Protected.pdf', 1);
  });
  const viewerTitle = page.locator('.sv__title');
  await expect(viewerTitle).toHaveText('Protected.pdf');
  const find = page.getByPlaceholder(/Tìm văn bản trong nguồn/);
  await page.keyboard.press('Control+f');
  await expect(find).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(find).toHaveCount(0);
  await expect(viewerTitle).toHaveText('Protected.pdf');
  await page.keyboard.press('Escape');
  await expect(viewerTitle).toHaveCount(0);
});

test('audit #9 selecting a fixed file refreshes its staged row in place', async ({ page }) => {
  await openTopic(page);
  await page.evaluate(async () => {
    const w = window as unknown as Record<string, unknown>;
    const internals = w.__TAURI_INTERNALS__ as { invoke: (command: string, args?: Record<string, unknown>) => Promise<any> };
    const inner = internals.invoke;
    let attempt = 0;
    internals.invoke = async (command: string, args: Record<string, unknown> = {}) => {
      if (command === 'register_import_paths') {
        attempt += 1;
        (w.postfixCalls as Array<[string, unknown]>).push([command, args]);
        return {
          status: 'ok', database_generation_id: 'fixture', data_revision: 1,
          data: [{
            handle_id: 'handle-1', display_name: 'empty.txt',
            byte_length: attempt === 1 ? 0 : 12,
            error: attempt === 1 ? 'EMPTY_FILE' : null,
          }],
        };
      }
      return inner(command, args);
    };
  });
  const drop = () => page.evaluate(() => {
    const w = window as unknown as { postfixCallbacks: Record<number, (event: unknown) => void>; postfixListeners: Record<string, number> };
    w.postfixCallbacks[w.postfixListeners['tauri://drag-drop']]({ payload: { paths: ['/qa/empty.txt'], position: { x: 100, y: 100 } } });
  });
  await drop();
  const modal = page.getByRole('dialog', { name: 'Nhập tài liệu' });
  await expect(modal).toBeVisible();
  await expect(modal.getByText('EMPTY_FILE')).toBeVisible();
  await expect(modal.getByRole('button', { name: 'Nhập tài liệu', exact: true })).toBeDisabled();
  await drop();
  await expect(modal.getByText('EMPTY_FILE')).toHaveCount(0);
  await expect(modal.getByText('empty.txt')).toHaveCount(1);
  await expect(modal.getByRole('button', { name: 'Nhập tài liệu', exact: true })).toBeEnabled();
});


test('audit #8 opening find in the drawer leaves the editor viewer alone', async ({ page }) => {
  await openTopic(page, 'protected');
  await page.setViewportSize({ width: 1800, height: 900 });
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.libraryEditorLessonId = 'slide-0';
  });
  await page.getByRole('button', { name: 'Nguồn', exact: true }).click();
  const embedded = page.locator('.ed__src-embed');
  const drawer = page.locator('.overlay-drawer').filter({ hasText: 'Protected.pdf' });
  const search = /Tìm văn bản trong nguồn/;
  await embedded.getByRole('button', { name: 'Tìm trong nguồn' }).click();
  await embedded.getByPlaceholder(search).fill('Nội dung nguồn');
  await page.evaluate(async () => {
    const path = '/src/lib/stores/app-state.svelte.ts';
    const { appStore } = await import(/* @vite-ignore */ path);
    appStore.openSourceDocument('protected-source', 'Protected.pdf', 1);
  });
  await expect(drawer).toBeVisible();
  await page.keyboard.press('Control+f');
  await expect(drawer.getByPlaceholder(search)).toBeFocused();
  await expect(embedded.getByPlaceholder(search)).toHaveValue('Nội dung nguồn');
  await page.keyboard.press('Escape');
  await expect(drawer.getByPlaceholder(search)).toHaveCount(0);
  await expect(drawer).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(drawer).toHaveCount(0);
  await expect(embedded.getByPlaceholder(search)).toHaveValue('Nội dung nguồn');
});


test('a delayed settings snapshot cannot replace newer settings', async ({ page }) => {
  await openTopic(page);
  const currentFontScale = await page.evaluate(async () => {
    const path = '/src/lib/stores/settings.svelte.ts';
    const { settingsStore } = await import(/* @vite-ignore */ path);
    const bridge = (window as unknown as { __TAURI_INTERNALS__: { invoke: (name: string, args?: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const original = bridge.invoke;
    let release!: () => void;
    let entered!: () => void;
    const waiting = new Promise<void>((resolve) => { entered = resolve; });
    const gate = new Promise<void>((resolve) => { release = resolve; });
    let first = true;
    bridge.invoke = async (name, args) => {
      if (name !== 'get_settings_snapshot') return original(name, args);
      const delayed = first;
      first = false;
      if (delayed) {
        entered();
        await gate;
      }
      return {
        status: 'ok',
        data: { data_revision: delayed ? 2 : 3, values: { 'appearance.ui_scale': delayed ? 100 : 120 } },
        database_generation_id: 'fixture',
        data_revision: delayed ? 2 : 3,
      };
    };
    try {
      const oldSnapshot = settingsStore.hydrateFromBackend();
      await waiting;
      await settingsStore.hydrateFromBackend();
      release();
      await oldSnapshot;
      return settingsStore.values['appearance.ui_scale'];
    } finally {
      bridge.invoke = original;
    }
  });
  expect(currentFontScale).toBe(120);
});
