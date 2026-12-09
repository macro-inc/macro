import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const ROW_LAUNCH = {
  id: '20000000-0000-4000-8000-000000000001',
  tableId: '30000000-0000-4000-8000-000000000001',
  databaseId: '40000000-0000-4000-8000-000000000001',
  title: 'Q4 Launch Plan',
  tableName: 'Milestones',
  databaseName: 'Product Roadmap',
  databaseAppearance: {
    icon: { kind: 'macro', name: 'rocket' },
    color: 'blue',
  },
  updatedAt: '2026-12-09T18:00:00Z',
};

const ROW_CHECKLIST = {
  id: '20000000-0000-4000-8000-000000000002',
  tableId: '30000000-0000-4000-8000-000000000001',
  databaseId: '40000000-0000-4000-8000-000000000001',
  title: 'Onboarding Checklist',
  tableName: 'Milestones',
  databaseName: 'Product Roadmap',
  databaseAppearance: {
    icon: { kind: 'macro', name: 'rocket' },
    color: 'blue',
  },
  updatedAt: '2026-12-08T14:30:00Z',
};

const ROW_EXPORT = {
  id: '20000000-0000-4000-8000-000000000003',
  tableId: '30000000-0000-4000-8000-000000000002',
  databaseId: '40000000-0000-4000-8000-000000000002',
  title: 'Mobile Export Support',
  tableName: 'Requests',
  databaseName: 'Customer Feedback',
  databaseAppearance: {
    icon: { kind: 'macro', name: 'target' },
    color: 'teal',
  },
  updatedAt: '2026-12-07T09:15:00Z',
};

const ALL_ROWS = [ROW_LAUNCH, ROW_CHECKLIST, ROW_EXPORT];

const SOUP_ROW_BY_ID = new Map(
  ALL_ROWS.map((row) => [
    row.id,
    {
      __typename: 'GraphqlSoupDatabaseRow',
      id: row.id,
      displayName: row.title,
      tableId: row.tableId,
      databaseId: row.databaseId,
      tableName: row.tableName,
      databaseName: row.databaseName,
      databaseAppearance: row.databaseAppearance,
    },
  ])
);

function collectRequestedRowIds(node: unknown, out: Set<string>) {
  if (!node || typeof node !== 'object') return;
  if ('literal' in node && node.literal && typeof node.literal === 'object') {
    const id = (node.literal as { id?: unknown }).id;
    if (typeof id === 'string') out.add(id);
  }
  if ('or' in node && node.or && typeof node.or === 'object') {
    const pair = node.or as { left?: unknown; right?: unknown };
    collectRequestedRowIds(pair.left, out);
    collectRequestedRowIds(pair.right, out);
  }
}

function notesCell(page: Page) {
  return page.locator('[data-grid-row-id="record"] [data-grid-column="2"]');
}

async function setupRoutes(page: Page, baseURL: string | undefined) {
  const context = page.context();
  await context.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());

    if (
      request.method() === 'POST' &&
      url.pathname.endsWith('/items/soup/graphql')
    ) {
      const body = request.postDataJSON();
      if (body?.operationName === 'SearchDatabaseRows') {
        const query = String(body.variables?.query ?? '')
          .trim()
          .toLowerCase();
        const limit = Number(body.variables?.limit ?? 20);
        const hits = ALL_ROWS.filter(
          (row) => !query || row.title.toLowerCase().includes(query)
        ).slice(0, limit);
        return route.fulfill({
          json: {
            data: {
              user: {
                id: 'macro|fixture@example.invalid',
                searchDatabaseRows: hits,
              },
            },
          },
        });
      }

      const rowFilter =
        body?.variables?.input?.initial?.filters?.databaseRowFilter;
      if (rowFilter) {
        const ids = new Set<string>();
        collectRequestedRowIds(rowFilter, ids);
        const items = [...ids]
          .map((id) => SOUP_ROW_BY_ID.get(id))
          .filter((item): item is NonNullable<typeof item> => Boolean(item));
        return route.fulfill({
          json: {
            data: {
              user: {
                id: 'macro|fixture@example.invalid',
                soup: { items, nextCursor: null },
              },
            },
          },
        });
      }
    }

    if (request.method() === 'POST' && url.pathname.endsWith('/dss/search')) {
      return route.fulfill({ json: { results: [] } });
    }

    if (
      url.origin === baseURL &&
      request.method() === 'GET' &&
      !url.pathname.startsWith('/__macro_dev/')
    ) {
      return route.continue();
    }

    return route.abort('blockedbyclient');
  });

  await context.routeWebSocket('**/*', async (socket) => {
    if (new URL(socket.url()).host === new URL(baseURL ?? '').host) {
      socket.connectToServer();
    } else {
      await socket.close();
    }
  });
}

for (const theme of ['light', 'dark'] as const) {
  test.describe(`database row search and mentions (${theme})`, () => {
    test.beforeEach(async ({ page, baseURL }) => {
      await page.setViewportSize({ width: 1280, height: 520 });
      await setupRoutes(page, baseURL);
      await page.goto(
        `/tests/ui/database/database-row-mentions.html?theme=${theme}`
      );
      await expect(page.getByTestId('property-type-badge')).toHaveText(
        'Database row',
        { timeout: 30_000 }
      );
    });

    test('searches and picks database rows in Properties Panel and inserts @ database row mention', async ({
      page,
    }) => {
      const screenshotDir = process.env.PR2_SCREENSHOT_DIR;
      if (screenshotDir) {
        mkdirSync(screenshotDir, { recursive: true });
      }

      // 1. Properties Panel: recent rows load immediately with Database · Table subtitles.
      const panel = page.getByTestId('properties-panel-card');
      await expect(panel.getByText('Q4 Launch Plan')).toBeVisible();
      await expect(
        panel.getByText('Product Roadmap · Milestones').first()
      ).toBeVisible();
      await expect(
        panel.getByText('Customer Feedback · Requests')
      ).toBeVisible();

      // Filter by title substring and pick Q4 Launch Plan.
      const searchInput = panel.getByPlaceholder('Search database rows...');
      await searchInput.fill('Launch');
      await expect(panel.getByText('Q4 Launch Plan')).toBeVisible();
      await expect(panel.getByText('Mobile Export Support')).toHaveCount(0);
      await panel.getByText('Q4 Launch Plan').click();

      await expect(panel.getByTestId('selected-row-chip')).toContainText(
        'Q4 Launch Plan'
      );
      await expect
        .poll(() =>
          page.evaluate(() => Reflect.get(window, 'selectedDatabaseRows'))
        )
        .toEqual([
          {
            id: ROW_LAUNCH.id,
            entity_type: 'DATABASE_ROW',
            name: 'Q4 Launch Plan',
          },
        ]);

      // Clear search to show full recent picker list alongside the selected chip.
      await searchInput.fill('');
      await expect(panel.getByText('Mobile Export Support')).toBeVisible();

      if (screenshotDir) {
        await page.screenshot({
          path: join(screenshotDir, `pr2-properties-picker-${theme}.png`),
        });
      }

      // 2. @ MentionsMenu: open Notes cell, type @Launch, verify Database rows bucket.
      await notesCell(page).locator('[data-cell-display]').click();
      const editor = page.getByRole('textbox', { name: 'Edit Notes' });
      await editor.fill('Tracking @Launch');

      const mentionItem = page
        .locator('[data-mention-item="databaseRow"]')
        .filter({ hasText: 'Q4 Launch Plan' });
      await expect(mentionItem).toBeVisible();
      await expect(mentionItem).toContainText('Product Roadmap · Milestones');

      if (screenshotDir) {
        await page.screenshot({
          path: join(screenshotDir, `pr2-mentions-menu-${theme}.png`),
        });
      }

      // Select the row mention, add follow-up text, and save the cell.
      await mentionItem.click();
      await expect(editor.locator('[data-cell-mention]')).toHaveText(
        'Q4 Launch Plan'
      );
      await editor.press('End');
      await page.keyboard.insertText('for kickoff.');
      await editor.press('Enter');

      await expect
        .poll(() => page.evaluate(() => Reflect.get(window, 'databaseWrites')))
        .toEqual([
          {
            kind: 'cell',
            rowId: 'record',
            columnId: 'notes',
            value: `Tracking <m-document-mention>{"documentId":"${ROW_LAUNCH.id}","documentName":"Q4 Launch Plan","blockName":"database_row","blockParams":{"databaseId":"${ROW_LAUNCH.databaseId}","tableId":"${ROW_LAUNCH.tableId}"}}</m-document-mention> for kickoff.`,
          },
        ]);

      if (screenshotDir) {
        await page.screenshot({
          path: join(screenshotDir, `pr2-inserted-mention-${theme}.png`),
        });
      }
    });
  });
}
