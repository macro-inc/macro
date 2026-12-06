import { expect, type Page, test, type WebSocketRoute } from '@playwright/test';
import {
  columnId,
  databaseId,
  definitionId,
  documentDatabaseDetail,
  rowId,
  tableId,
} from './document-data';

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

async function fixture(
  page: Page,
  { multipleTables = false, empty = false, theme = 'light' } = {}
) {
  let storedName = 'Finish onboarding';
  let writes = 0;
  let creates = 0;
  const detail = documentDatabaseDetail();
  if (multipleTables) {
    const next = structuredClone(detail.tables[0]);
    next.table.id = tableId.replace(/1$/, '2');
    next.table.name = 'Contacts and customer research';
    next.views = [
      {
        id: '01990000-0000-7000-8000-00000000b001',
        databaseId,
        tableId: next.table.id,
        name: 'Research',
        position: '80',
        query: { filter: null, sort: [] },
        layout: { kind: 'table', columns: [] },
        createdAt: detail.database.created_at,
        updatedAt: detail.database.created_at,
      },
    ];
    for (const column of next.columns) {
      column.column.id = column.column.id.replace(/1$/, '2');
      column.column.table_id = next.table.id;
    }
    detail.tables.push(next);
  }
  const externalRows: string[] = [];
  let gateway: WebSocketRoute | undefined;
  const tracking: { action: string; entity_id: string }[] = [];
  const errors: string[] = [];
  page.on('pageerror', (error) => {
    errors.push(error.message);
    console.error(error);
  });
  await page.routeWebSocket('**', async (socket) => {
    if (!socket.url().includes('connection-gateway')) {
      await socket.close();
      return;
    }
    gateway = socket;
    socket.onMessage((message) => {
      if (message === 'ping') socket.send('pong');
      else tracking.push(JSON.parse(message.toString()));
    });
  });
  await page.route('https://**', (route) => route.abort());
  // Serve the fixture's module graph through Playwright's request context.
  // Chromium otherwise cancels local module loads when host interfaces change.
  await page.route(/^http:\/\/localhost:\d+\//, async (route) => {
    await route.fulfill({ response: await route.fetch({ maxRetries: 2 }) });
  });
  await page.route('**/__macro_dev/**', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    if (url.pathname.endsWith('/items/soup/graphql')) {
      const operation = request.postDataJSON();
      if (operation?.operationName === 'RenameDatabase') {
        detail.database.name = operation.variables.displayName;
        await route.fulfill({
          json: {
            data: {
              renameEntities: {
                results: [{ __typename: 'GraphqlMutationSuccess' }],
              },
            },
          },
        });
        return;
      }
      const items = [...(empty ? [] : [storedName]), ...externalRows].map(
        (name, index) => ({
          __typename: 'GraphqlSoupDatabaseRow',
          id: index
            ? `${rowId.slice(0, -4)}${String(index + 1).padStart(4, '0')}`
            : rowId,
          tableId,
          position: '80',
          ownerId: detail.database.owner_id,
          createdAt: detail.database.created_at,
          updatedAt: detail.database.created_at,
          cacheProjection: null,
          notifications: [],
          properties: [
            {
              id: definitionId,
              propertyDefinitionId: definitionId,
              value: {
                __typename: 'GraphqlStringPropertyValue',
                stringValue: name,
              },
            },
          ],
        })
      );
      // Rows are read through the view's own page; other queries read soup.
      const user =
        operation?.operationName === 'DatabaseViewRows'
          ? {
              id: detail.database.owner_id,
              databaseViewRows: {
                items,
                nextCursor: null,
                version: detail.tables[0].table.version,
              },
            }
          : { soup: { nextCursor: null, items } };
      await route.fulfill({ json: { data: { user } } });
      return;
    }
    if (url.pathname.endsWith('/databases') && request.method() === 'POST') {
      creates++;
      detail.database.name = request.postDataJSON().name;
      await route.fulfill({ json: { id: databaseId } });
      return;
    }
    if (url.pathname.endsWith(`/databases/${databaseId}/ops`)) {
      const body = request.postDataJSON();
      const change = body.ops.find(
        (op: { kind: string }) => op.kind === 'rows'
      )?.change;
      if (change?.kind === 'update') {
        storedName = change.changes.rows[0].cells.find(
          (cell: { column: string }) => cell.column === columnId
        ).value.value;
      }
      writes++;
      detail.tables[0].table.version++;
      await route.fulfill({
        json: {
          results: [
            {
              kind: 'rows',
              table: tableId,
              tableVersion: detail.tables[0].table.version,
              change: { kind: 'updated', affected: 1 },
            },
          ],
          changes: [
            {
              table: tableId,
              version: detail.tables[0].table.version,
              change: writes,
            },
          ],
        },
      });
      return;
    }
    if (url.pathname.endsWith(`/databases/${databaseId}`)) {
      await route.fulfill({ json: detail });
      return;
    }
    await route.fulfill({ json: [] });
  });
  await page.goto(
    `/src/features/block-database/browser-test/document.html?theme=${theme}`
  );
  return {
    tracking,
    gatewayConnected: () => !!gateway,
    addExternalRows: (names: string[]) => {
      externalRows.push(...names);
      detail.tables[0].table.version++;
      gateway?.send(
        JSON.stringify({
          type: 'database_table_changed',
          data: {
            databaseId,
            tableId,
            version: detail.tables[0].table.version,
          },
        })
      );
    },
    storedName: () => storedName,
    writes: () => writes,
    creates: () => creates,
    databaseName: () => detail.database.name,
    errors,
  };
}

test('a compact database mention expands to the live editor, saves cells and collapses without losing the reference', async ({
  page,
}) => {
  const saved = await fixture(page);
  await page.getByRole('button', { name: 'Mention existing database' }).click();
  await page.getByRole('button', { name: 'Expand database' }).click();
  const grid = page.getByRole('grid', { name: 'Tasks' });
  await expect(grid).toBeVisible();
  await page
    .getByRole('button', { name: /^Name: Finish onboarding\./ })
    .dblclick();
  const input = page.getByRole('textbox', { name: 'Edit Name' });
  await input.fill('Ready to launch');
  await input.press('Tab');
  await expect.poll(saved.storedName).toBe('Ready to launch');
  await expect.poll(saved.writes).toBe(1);
  await page.getByRole('button', { name: 'Collapse', exact: true }).click();
  await expect(grid).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Expand database' })
  ).toBeVisible();
  await expect(page.getByLabel('Document state')).toContainText(
    'document-mention'
  );
  await page.getByRole('button', { name: 'Expand database' }).click();
  await expect(grid).toBeVisible();
  await expect(
    page.getByRole('button', { name: /^Name: Ready to launch\./ })
  ).toBeVisible();
  await expect(page.getByLabel('Document state')).toContainText('Launch plan');
  expect(saved.creates()).toBe(0);
  expect(saved.errors).toEqual([]);
});

test('embedded tables subscribe to the gateway and display externally added rows without reloading', async ({
  page,
}) => {
  const saved = await fixture(page);
  await page.getByRole('button', { name: 'Mention existing database' }).click();
  await page.getByRole('button', { name: 'Expand database' }).click();
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
  await expect
    .poll(() => saved.tracking.filter((event) => event.action === 'open'))
    .toContainEqual(expect.objectContaining({ entity_id: databaseId }));
  saved.addExternalRows(['Alpha widget', 'Juliet flux capacitor']);
  await expect(
    page.getByRole('button', { name: /^Name: Alpha widget\./ })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: /^Name: Juliet flux capacitor\./ })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Collapse', exact: true }).click();
  await expect
    .poll(() => saved.tracking.filter((event) => event.action === 'close'))
    .toContainEqual(expect.objectContaining({ entity_id: databaseId }));
  expect(saved.errors).toEqual([]);
});

test('the shared toolbar changes inline filters and sorting without writing the saved view', async ({
  page,
}) => {
  const saved = await fixture(page);
  await page.getByRole('button', { name: 'Mention existing database' }).click();
  await page.getByRole('button', { name: 'Expand database' }).click();
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
  await page.getByRole('grid', { name: 'Tasks' }).hover();
  await page.getByRole('button', { name: 'Sort', exact: true }).click();
  await page.getByRole('button', { name: 'Add sort', exact: true }).click();
  await page.getByRole('button', { name: /^Sort direction/ }).click();
  await page.getByRole('option', { name: 'Descending', exact: true }).click();
  await page.getByRole('button', { name: 'Close sort' }).click();
  await expect(page.getByRole('button', { name: 'Sort 1' })).toBeFocused();
  await page.getByRole('button', { name: 'Filter', exact: true }).click();
  await page.getByRole('button', { name: 'Add condition' }).click();
  await page.getByRole('textbox', { name: 'Filter value' }).fill('Finish');
  await page.getByRole('button', { name: 'Close filter' }).click();
  await expect(page.getByRole('button', { name: 'Filter 1' })).toBeFocused();
  await page.getByRole('button', { name: 'Sort 1' }).click();
  await expect(
    page.getByRole('button', { name: /^Sort direction/ })
  ).toContainText('Descending');
  await page.getByRole('button', { name: 'Close sort' }).click();
  await page.setViewportSize({ width: 375, height: 800 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(
    375
  );
  await page.screenshot({ path: '/tmp/database-shared-toolbar-mobile.png' });
  expect(saved.writes()).toBe(0);
  expect(saved.errors).toEqual([]);
});

for (const viewport of [
  { name: 'desktop', width: 1280, height: 800 },
  { name: 'phone', width: 390, height: 844 },
]) {
  test(`a clicked row opens the underlying table at that row on ${viewport.name}`, async ({
    page,
  }) => {
    const saved = await fixture(page);
    await page.setViewportSize(viewport);
    await page
      .getByRole('button', { name: 'Mention existing database' })
      .click();
    await page.getByRole('button', { name: 'Expand database' }).click();
    await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
    await page.getByRole('row', { name: /Finish onboarding/ }).hover();
    await page
      .getByRole('button', { name: 'Open Finish onboarding', exact: true })
      .click();
    await expect
      .poll(async () =>
        JSON.parse(
          (await page.getByLabel('Opened split').textContent()) || 'null'
        )
      )
      .toEqual({
        type: 'database',
        id: databaseId,
        params: {
          databaseId,
          tableId,
          viewId: tableId,
          rowId,
        },
      });
    await expect(page.getByRole('dialog')).toHaveCount(0);
    expect(saved.errors).toEqual([]);
  });
}

test('the app table picker switches tables with the keyboard and restores focus when dismissed', async ({
  page,
}) => {
  const saved = await fixture(page, { multipleTables: true });
  await page.getByRole('button', { name: 'Mention existing database' }).click();
  await page.getByRole('button', { name: 'Expand database' }).click();
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
  await page.getByRole('grid', { name: 'Tasks' }).hover();
  const picker = page.getByRole('button', { name: /^Database table/ });
  await picker.click();
  await expect(page.getByRole('listbox')).toBeVisible();
  await picker.press('Escape');
  await expect(picker).toBeFocused();
  await picker.press('ArrowDown');
  await page
    .getByRole('option', { name: 'Tasks', exact: true })
    .press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(
    page.getByRole('grid', { name: 'Contacts and customer research' })
  ).toBeVisible();
  await expect(page.getByLabel('Document state')).toContainText(
    tableId.replace(/1$/, '2')
  );
  await expect(picker).toBeFocused();
  const views = page.getByRole('button', { name: /^Database view / });
  await views.click();
  await page.getByRole('option', { name: 'Research', exact: true }).click();
  await expect(views).toBeFocused();
  await expect(page.getByLabel('Document state')).toContainText(
    '01990000-0000-7000-8000-00000000b001'
  );
  await page.getByRole('button', { name: 'Collapse', exact: true }).click();
  await page.getByRole('button', { name: 'Expand database' }).click();
  await expect(picker).toContainText('Contacts and customer research');
  await expect(views).toContainText('Research');
  expect(saved.errors).toEqual([]);
});

async function createEmptyEmbed(page: Page) {
  await page.getByText('Launch plan', { exact: true }).click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type('/database');
  await page.getByText('Database', { exact: true }).click();
  await page.getByText('New empty database', { exact: true }).click();
}

test('slash database creates an expanded editor with a draft title', async ({
  page,
}) => {
  const saved = await fixture(page, { empty: true });
  await createEmptyEmbed(page);
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
  const title = page.getByRole('textbox', { name: 'Database name' });
  await expect(title).toBeFocused();
  await expect(title).toHaveValue('');
  await page.keyboard.type('Roadmap items');
  await expect.poll(saved.databaseName).toBe('Roadmap items');
  await title.press('Enter');
  await expect(page.getByRole('textbox', { name: 'Edit Name' })).toBeFocused();
  await expect(
    page.getByRole('region', { name: 'Database: Roadmap items' })
  ).toBeVisible();
  expect(saved.creates()).toBe(1);
  expect(saved.errors).toEqual([]);
});

test('slash query inserts the existing query node', async ({ page }) => {
  const saved = await fixture(page);
  await page.getByText('Launch plan', { exact: true }).click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type('/query');
  await page.getByText('Query', { exact: true }).click();
  await expect(page.getByLabel('Document state')).toContainText(
    'database-query'
  );
  expect(saved.creates()).toBe(0);
  expect(saved.errors).toEqual([]);
});

for (const theme of ['light', 'dark']) {
  test(`an inline table fits its rows and reveals the controls in ${theme}`, async ({
    page,
  }) => {
    const saved = await fixture(page, { empty: true, theme });
    await createEmptyEmbed(page);

    const embed = page.getByRole('region', {
      name: 'Database: Untitled database',
    });
    const title = embed.getByRole('textbox', { name: 'Database name' });
    const grid = embed.getByRole('grid', { name: 'Tasks' });
    const row = grid.locator('[data-grid-row-id]');
    const controls = [
      embed.getByRole('button', { name: /^Database table/ }),
      embed.getByRole('button', { name: 'Filter', exact: true }),
      embed.getByRole('button', { name: 'Sort', exact: true }),
      embed.getByRole('button', { name: 'Open', exact: true }),
      embed.getByRole('button', { name: 'Collapse', exact: true }),
    ];
    const toolbar = controls[4].locator('..');
    await expect(title).toBeFocused();
    await expect(grid.getByText('+ New row', { exact: true })).toBeVisible();
    await expect(embed).not.toContainText(/\d+ records?/);
    const emptyHeight = (await embed.boundingBox())?.height;
    expect(emptyHeight).toBeLessThanOrEqual(190);
    expect((await grid.boundingBox())?.height).toBe(144);
    await expect(row).toHaveCSS('height', '36px');
    await expect(embed).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
    await expect(embed).toHaveCSS('border-top-width', '0px');

    await page.mouse.move(1, 1);
    for (const control of controls) {
      await page.keyboard.press('Tab');
      await expect(control).toBeFocused();
    }
    await expect(toolbar).toHaveCSS('opacity', '1');
    await expect(toolbar).toHaveCSS('transition-duration', '0.12s');
    const proof = process.env.INLINE_DATABASE_PROOF_DIR;
    if (proof) await embed.screenshot({ path: `${proof}/${theme}-focus.png` });

    await page
      .getByRole('button', { name: 'Mention existing database' })
      .focus();
    await expect(toolbar).toHaveCSS('opacity', '0');
    if (proof) await embed.screenshot({ path: `${proof}/${theme}-rest.png` });
    await grid.hover();
    await expect(toolbar).toHaveCSS('opacity', '1');
    if (proof) await embed.screenshot({ path: `${proof}/${theme}-hover.png` });

    await expect.poll(saved.gatewayConnected).toBe(true);
    saved.addExternalRows(['Record 1']);
    await expect(embed.getByText('1 record', { exact: true })).toBeVisible();
    saved.addExternalRows(
      Array.from({ length: 12 }, (_, index) => `Record ${index + 2}`)
    );
    const more = embed.getByRole('button', {
      name: 'Open to see all 13 records',
    });
    await expect(more).toBeVisible();
    await expect(
      grid.getByRole('button', { name: /^Open Record \d+$/ })
    ).toHaveCount(12);
    await expect(
      grid.getByRole('button', { name: 'Open Record 13' })
    ).toHaveCount(0);
    expect(
      await row.evaluateAll((rows) => [
        ...new Set(rows.map((row) => row.getBoundingClientRect().height)),
      ])
    ).toEqual([36]);
    if (proof) {
      await embed.screenshot({ path: `${proof}/${theme}-capped.png` });
      console.log(
        `${theme}: empty embed ${emptyHeight}px, 36px rows, 12 of 13 records`
      );
    }
    await more.click();
    await expect(page.getByLabel('Opened split')).toContainText(tableId);
    await controls[4].click();
    await expect(grid).toHaveCount(0);
    await expect(page.getByLabel('Document state')).toContainText(
      'document-mention'
    );
    expect(saved.errors).toEqual([]);
  });
}

test.describe('inline table touch controls', () => {
  test.use({ hasTouch: true, viewport: { width: 390, height: 844 } });

  test('touch controls are visible without hover or focus', async ({
    page,
  }) => {
    await fixture(page, { empty: true });
    await page
      .getByRole('button', { name: 'Mention existing database' })
      .click();
    await page.getByRole('button', { name: 'Expand database' }).click();
    const embed = page.getByRole('region', { name: 'Database: Launch tasks' });
    await expect(embed.getByRole('grid', { name: 'Tasks' })).toBeVisible();
    await page
      .getByRole('button', { name: 'Mention existing database' })
      .focus();
    const collapse = embed.getByRole('button', {
      name: 'Collapse',
      exact: true,
    });
    await expect(collapse.locator('..')).toHaveCSS('opacity', '1');
    expect((await embed.boundingBox())?.height).toBeLessThanOrEqual(190);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth)
    ).toBe(390);
  });
});

test('database permissions control edits independently of the document', async ({
  page,
}) => {
  const saved = await fixture(page);
  await page.getByRole('button', { name: 'Mention existing database' }).click();
  await page.getByRole('button', { name: 'Expand database' }).click();
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
  await page.getByRole('button', { name: 'Toggle document editing' }).click();
  await page
    .getByRole('button', { name: /^Name: Finish onboarding\./ })
    .dblclick();
  const input = page.getByRole('textbox', { name: 'Edit Name' });
  await input.fill('Edited through a read-only document');
  await input.press('Tab');
  await expect
    .poll(saved.storedName)
    .toBe('Edited through a read-only document');
  await page.getByRole('button', { name: 'Collapse', exact: true }).click();
  await expect(page.getByRole('grid', { name: 'Tasks' })).toHaveCount(0);
  await expect(page.getByLabel('Document state')).toContainText(
    'document-card'
  );
  await page.getByRole('button', { name: 'Expand', exact: true }).click();
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
  await page.getByRole('button', { name: 'Database viewer' }).click();
  await expect(page.getByText('Read only', { exact: true })).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Add column', exact: true })
  ).toHaveCount(0);
  await page
    .getByRole('button', {
      name: /^Name: Edited through a read-only document$/,
    })
    .dblclick();
  await expect(page.getByRole('textbox', { name: 'Edit Name' })).toHaveCount(0);
  expect(saved.writes()).toBe(1);
  expect(saved.errors).toEqual([]);
});
