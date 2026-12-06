import { expect, type Page, test } from '@playwright/test';
import { databaseId, documentDatabaseDetail } from './document-data';

const proofDir = process.env.DATABASE_PICKER_PROOF_DIR;

test.beforeEach(async ({ page, baseURL }) => {
  await page.routeWebSocket('**', (socket) => {
    if (!socket.url().includes('connection-gateway')) return socket.close();
    socket.onMessage((message) => {
      if (message === 'ping') socket.send('pong');
    });
  });
  await page.route('**/*', (route) => route.abort());
  // Serve local modules through Playwright so host network changes cannot
  // cancel Chromium's requests midway through the fixture's module graph.
  await page.route(
    (url) => url.origin === baseURL,
    async (route) => {
      await route.fulfill({ response: await route.fetch({ maxRetries: 2 }) });
    }
  );
});

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

async function fixture(page: Page, createGate?: Promise<void>) {
  const details = new Map<string, ReturnType<typeof documentDatabaseDetail>>();
  const list = () => page.evaluate(() => window.databasePickerFixture.list);
  const record = (call: Window['databasePickerFixture']['calls'][number]) =>
    page.evaluate((entry) => {
      window.databasePickerFixture.calls.push(entry);
    }, call);
  const mutationSuccess = {
    results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
  };

  const servicePath =
    /^\/(?:__macro_dev\/|(?:dss\/)?(?:databases(?:\/|$)|items\/soup\/graphql$))/;
  await page.route(
    (url) => servicePath.test(url.pathname),
    async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname;

      if (path.endsWith('/items/soup/graphql')) {
        const body = request.postDataJSON();
        const database = details.get(body.variables?.id);

        switch (body.operationName) {
          case 'RenameDatabase':
            if (database) database.database.name = body.variables.displayName;
            await record({
              kind: 'rename',
              id: body.variables.id,
              name: body.variables.displayName,
            });
            await route.fulfill({
              json: { data: { renameEntities: mutationSuccess } },
            });
            return;
          case 'TrashDatabase':
            if (database)
              database.database.trashed_at = new Date().toISOString();
            await record({ kind: 'trash', id: body.variables.id });
            await route.fulfill({
              json: { data: { trashEntities: mutationSuccess } },
            });
            return;
          case 'RestoreEntities': {
            const { id } = body.variables.entities[0];
            const restored = details.get(id);
            if (restored) restored.database.trashed_at = null;
            await record({ kind: 'restore', id });
            await route.fulfill({
              json: { data: { restoreEntities: mutationSuccess } },
            });
            return;
          }
          default: {
            const detail = documentDatabaseDetail();
            const user = {
              id: detail.database.owner_id,
              databaseViewRows: { items: [], nextCursor: null, version: 1 },
              soup: { items: [], nextCursor: null },
            };
            await route.fulfill({ json: { data: { user } } });
            return;
          }
        }
      }

      if (path.endsWith('/databases')) {
        if (request.method() === 'POST') {
          const { name } = request.postDataJSON();
          await record({ kind: 'create', name });
          await createGate;
          const detail = documentDatabaseDetail();
          detail.database.name = name;
          details.set(databaseId, detail);
          await route.fulfill({ json: { id: databaseId } });
          return;
        }

        const created = details.get(databaseId);
        const databases = await list();
        if (created && !created.database.trashed_at) {
          databases.push({
            database: created.database,
            grant: created.grant,
            tables: created.tables.map(({ table }) => table),
          });
        }
        await route.fulfill({ json: databases });
        return;
      }

      const id = /\/databases\/([^/]+)$/.exec(path)?.[1];
      if (id) {
        const detail = details.get(id);
        if (detail?.database.trashed_at) {
          // As the service does: a trashed database has no detail.
          await route.fulfill({ status: 404, json: { message: 'not found' } });
          return;
        }
        if (detail) {
          await route.fulfill({ json: detail });
          return;
        }
        const existing = (await list()).find(
          ({ database }) => database.id === id
        );
        if (existing) {
          const detail = documentDatabaseDetail();
          detail.database = existing.database;
          for (const table of detail.tables) {
            table.table.database_id = id;
            for (const { definition } of table.columns) {
              definition.definition.owner = {
                scope: 'database',
                database_id: id,
              };
            }
          }
          await route.fulfill({ json: detail });
          return;
        }
      }

      await route.abort();
    }
  );

  await page.goto('/src/features/block-database/browser-test/picker.html');

  const editor = page.getByRole('textbox', { name: 'Document', exact: true });
  const state = page.getByLabel('Document state');
  const search = page.getByRole('combobox', { name: 'Choose a database' });

  await expect(editor).toBeFocused();
  await expect(state).toContainText('Next steps');

  return {
    editor,
    state,
    search,
    calls: () => page.evaluate(() => window.databasePickerFixture.calls),
    open: async () => {
      await page.keyboard.type('/database');
      // The slash menu debounces its filter. Wait for the row Enter will use.
      await expect(
        page.locator('[data-holds-prompts] [class~="bg-ink/5"]')
      ).toHaveText('Database');
      await page.keyboard.press('Enter');
      await expect(search).toBeVisible();
    },
  };
}

async function capture(page: Page, name: string) {
  if (!proofDir) return;
  for (const theme of ['light', 'dark'] as const) {
    await page.evaluate((mode) => {
      window.databasePickerFixture.setTheme(mode);
    }, theme);
    await page.screenshot({
      path: `${proofDir}/${name}-${theme}.png`,
      animations: 'disabled',
      caret: 'initial',
    });
  }
  await page.evaluate(() => {
    window.databasePickerFixture.setTheme('light');
  });
}

test('canceling the picker preserves document state and the caret', async ({
  page,
}) => {
  const { editor, state, search, calls, open } = await fixture(page);
  const before = await state.textContent();
  const commandBlock = editor.locator(':scope > p').nth(1);
  const caret = () =>
    commandBlock.evaluate((block) => {
      const selection = window.getSelection();
      return {
        inBlock: block.contains(selection?.anchorNode ?? null),
        offset: selection?.anchorOffset,
        collapsed: selection?.isCollapsed,
      };
    });
  const beforeCaret = await caret();
  expect(beforeCaret).toEqual({ inBlock: true, offset: 0, collapsed: true });

  await open();
  const placeholder = page.getByRole('button', {
    name: 'New database. Pick a source, or press Esc to remove',
  });
  await expect(placeholder).toBeVisible();
  await expect(commandBlock).toHaveAttribute('data-pending-embed', 'replace');
  await expect(editor.locator('[data-pending-embed]')).toHaveCount(1);
  expect(await state.textContent()).toBe(before);
  expect(await calls()).toEqual([]);
  await capture(page, 'picker-open');

  await expect(search).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(search).toHaveCount(0);
  await expect(placeholder).toHaveCount(0);
  await expect(editor.locator('[data-pending-embed]')).toHaveCount(0);
  expect(await state.textContent()).toBe(before);
  await expect(editor).toBeFocused();
  await expect.poll(caret).toEqual(beforeCaret);
});

test('listing and choosing an existing database embeds it without creating', async ({
  page,
}) => {
  const { search, calls, open } = await fixture(page);
  await open();
  const options = page.getByRole('option');
  const firstPage = [
    'New empty database',
    'Launch tasks',
    'Release checklist',
    'Design reviews',
    'Content calendar',
    'Research notes',
    'Show more',
  ];
  await expect(options).toHaveCount(firstPage.length);
  for (const [index, name] of firstPage.entries()) {
    await expect(options.nth(index)).toHaveAccessibleName(name);
  }
  await page.getByRole('option', { name: 'Show more', exact: true }).click();
  await expect(
    page.getByRole('option', { name: 'Team directory' })
  ).toBeVisible();
  await search.fill('Launch');
  const existing = page.getByRole('option', { name: 'Launch tasks' });
  await expect(options).toHaveCount(2);
  await expect(existing).toBeVisible();
  await capture(page, 'picker-search');

  await existing.click();
  await expect(
    page.getByRole('region', { name: 'Database: Launch tasks' })
  ).toBeVisible();
  await expect(search).toHaveCount(0);
  expect(await calls()).toEqual([]);
});

test('creating an empty database focuses its title, saves the name, and enters the first cell', async ({
  page,
}) => {
  let releaseCreate!: () => void;
  const createGate = new Promise<void>((resolve) => {
    releaseCreate = resolve;
  });
  const { calls, open } = await fixture(page, createGate);
  await open();
  try {
    await page.getByRole('option', { name: 'New empty database' }).click();
    await expect(
      page.getByRole('button', { name: 'Creating database…' })
    ).toBeVisible();
    await expect
      .poll(calls)
      .toEqual([{ kind: 'create', name: 'Untitled database' }]);
    await capture(page, 'picker-saving');
  } finally {
    releaseCreate();
  }

  const card = page.getByRole('region', { name: /^Database:/ });
  const title = card.getByRole('textbox', { name: 'Database name' });
  await expect(card).toHaveAccessibleName('Database: Untitled database');
  await expect(card.getByRole('grid')).toBeVisible();
  await expect(title).toBeFocused();
  await expect(title).toHaveValue('');
  await capture(page, 'picker-focused-title');

  await title.fill('Launch milestones');
  await expect.poll(calls).toEqual([
    { kind: 'create', name: 'Untitled database' },
    { kind: 'rename', id: databaseId, name: 'Launch milestones' },
  ]);
  await expect(card).toHaveAccessibleName('Database: Launch milestones');
  await page.keyboard.press('Enter');
  await expect(card.getByRole('textbox', { name: 'Edit Name' })).toBeFocused();
});

test('creating from an unmatched search uses the typed name and enters the first cell', async ({
  page,
}) => {
  const { search, calls, open } = await fixture(page);
  await open();
  await search.fill('Release milestones');
  const create = page.getByRole('option', {
    name: 'Create "Release milestones"',
    exact: true,
  });
  await expect(page.getByRole('option')).toHaveCount(1);
  await expect(create).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');

  const card = page.getByRole('region', {
    name: 'Database: Release milestones',
  });
  await expect(card.getByRole('grid')).toBeVisible();
  expect(await calls()).toEqual([
    { kind: 'create', name: 'Release milestones' },
  ]);
  await expect(card.getByRole('textbox', { name: 'Edit Name' })).toBeFocused();
});

test('undo trashes a newly created database and redo restores it', async ({
  page,
}) => {
  const { editor, calls, open } = await fixture(page);
  await open();
  await page.getByRole('option', { name: 'New empty database' }).click();

  const card = page.getByRole('region', {
    name: 'Database: Untitled database',
  });
  await expect(
    card.getByRole('textbox', { name: 'Database name' })
  ).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(editor).toBeFocused();
  const nextBlock = editor.getByText('Next steps', { exact: true });
  await expect
    .poll(() =>
      nextBlock.evaluate((block) => {
        const selection = window.getSelection();
        return (
          block.contains(selection?.anchorNode ?? null) &&
          selection?.anchorOffset === 0
        );
      })
    )
    .toBe(true);

  const undo = process.platform === 'darwin' ? 'Meta' : 'Control';
  await page.keyboard.press(`${undo}+z`);
  await expect(card).toHaveCount(0);
  await expect.poll(calls).toEqual([
    { kind: 'create', name: 'Untitled database' },
    { kind: 'trash', id: databaseId },
  ]);

  await page.keyboard.press(`${undo}+Shift+z`);
  await expect(card).toBeVisible();
  await expect.poll(calls).toEqual([
    { kind: 'create', name: 'Untitled database' },
    { kind: 'trash', id: databaseId },
    { kind: 'restore', id: databaseId },
  ]);
  // The restored database loads again, not a missing-database fallback.
  await expect(card.getByRole('grid')).toBeVisible();
});

test('arrow keys highlight an existing row and Enter embeds it', async ({
  page,
}) => {
  const { calls, open, search } = await fixture(page);
  await open();
  await expect(search).toBeFocused();
  const highlighted = page.getByRole('option', { selected: true });
  await expect(highlighted).toHaveAccessibleName('New empty database');
  await page.keyboard.press('ArrowDown');
  await expect(highlighted).toHaveText('Launch tasks');
  await page.keyboard.press('ArrowDown');
  await expect(highlighted).toHaveText('Release checklist');
  await page.keyboard.press('ArrowUp');
  await expect(highlighted).toHaveText('Launch tasks');
  await page.keyboard.press('Enter');

  await expect(
    page.getByRole('region', { name: 'Database: Launch tasks' })
  ).toBeVisible();
  expect(await calls()).toEqual([]);
});
