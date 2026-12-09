import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const DATABASE_ID = 'db000000-0000-4000-8000-000000000001';
const TABLE_ID = '7ab00000-0000-4000-8000-000000000001';
const ROW_RENEWAL_ID = '70000000-0000-4000-8000-000000000001';
const ROW_MIGRATION_ID = '70000000-0000-4000-8000-000000000002';
const ROW_UNTITLED_ID = '70000000-0000-4000-8000-000000000003';

const ROW_RECORDS = new Map([
  [
    ROW_RENEWAL_ID,
    {
      __typename: 'GraphqlSoupDatabaseRow',
      id: ROW_RENEWAL_ID,
      displayName: 'Enterprise Renewal',
      tableId: TABLE_ID,
      databaseId: DATABASE_ID,
      tableName: 'Deals',
      databaseName: 'CRM',
      databaseAppearance: {
        icon: null,
        color: 'blue',
      },
    },
  ],
  [
    ROW_MIGRATION_ID,
    {
      __typename: 'GraphqlSoupDatabaseRow',
      id: ROW_MIGRATION_ID,
      displayName: 'Q4 Platform Migration',
      tableId: TABLE_ID,
      databaseId: DATABASE_ID,
      tableName: 'Deals',
      databaseName: 'CRM',
      databaseAppearance: {
        icon: null,
        color: 'blue',
      },
    },
  ],
  [
    ROW_UNTITLED_ID,
    {
      __typename: 'GraphqlSoupDatabaseRow',
      id: ROW_UNTITLED_ID,
      displayName: null,
      tableId: TABLE_ID,
      databaseId: DATABASE_ID,
      tableName: 'Deals',
      databaseName: 'CRM',
      databaseAppearance: {
        icon: null,
        color: 'blue',
      },
    },
  ],
]);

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

async function setupRoutes(page: Page, baseURL: string | undefined) {
  await page.context().route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    if (
      request.method() === 'POST' &&
      url.pathname.endsWith('/items/soup/graphql')
    ) {
      const body = request.postDataJSON();
      const filter =
        body?.variables?.input?.initial?.filters?.databaseRowFilter;
      const ids = new Set<string>();
      collectRequestedRowIds(filter, ids);
      const items = [...ids]
        .map((id) => ROW_RECORDS.get(id))
        .filter((item): item is NonNullable<typeof item> => Boolean(item));
      return route.fulfill({
        json: {
          data: {
            user: {
              id: 'fixture-viewer',
              soup: { items },
            },
          },
        },
      });
    }
    if (
      request.method() === 'GET' &&
      url.pathname.endsWith(`/databases/${DATABASE_ID}`)
    ) {
      return route.fulfill({
        json: {
          database: {
            id: DATABASE_ID,
            name: 'CRM',
            owner_id: 'fixture-viewer',
            appearance: { icon: null, color: 'blue' },
            created_at: '2026-01-01T00:00:00Z',
            trashed_at: null,
            project_id: null,
          },
          grant: 'owner',
          tables: [],
        },
      });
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
  await page.context().routeWebSocket('**/*', async (socket) => {
    if (new URL(socket.url()).host === new URL(baseURL ?? '').host) {
      socket.connectToServer();
    } else {
      await socket.close();
    }
  });
}

test.describe('Database row entity chips, inline mentions, and RecordPanel link sharing', () => {
  for (const theme of ['light', 'dark'] as const) {
    test(`hydrates, displays, navigates, and copies row link (${theme} mode)`, async ({
      page,
      baseURL,
    }) => {
      await page.setViewportSize({ width: 1120, height: 820 });
      await setupRoutes(page, baseURL);
      await page.goto(
        `/tests/ui/database/row-entity-chips.html?theme=${theme}`
      );

      const propsSection = page.getByTestId('properties-panel-section');
      const mentionsSection = page.getByTestId('inline-mentions-section');

      // 1. Properties panel chips + single-select pill + grid cell hydrate real row titles
      await expect(
        propsSection.getByRole('button', {
          name: 'Enterprise Renewal',
          exact: true,
        })
      ).toBeVisible({ timeout: 30_000 });
      await expect(
        propsSection.getByRole('button', {
          name: 'Untitled row',
          exact: true,
        })
      ).toBeVisible();
      await expect(propsSection.getByText('No access')).toBeVisible();
      await expect(
        propsSection.getByRole('button', {
          name: 'Open Q4 Platform Migration',
          exact: true,
        })
      ).toBeVisible();
      await expect(page.getByTestId('grid-entity-cell')).toContainText(
        'Enterprise Renewal'
      );

      // 2. Inline mentions (direct database_row + database with rowId + denied)
      await expect(page.getByTestId('direct-row-mention-line')).toContainText(
        'Enterprise Renewal'
      );
      await expect(page.getByTestId('pasted-url-mention-line')).toContainText(
        'Q4 Platform Migration'
      );
      await expect(page.getByTestId('denied-row-mention-line')).toContainText(
        'No Access'
      );

      const captureDir = process.env.CAPTURE_SCREENSHOTS_DIR;
      if (captureDir) {
        await mkdir(captureDir, { recursive: true });
        await propsSection.screenshot({
          path: join(captureDir, `properties-and-cells-${theme}.png`),
        });
        await mentionsSection.screenshot({
          path: join(captureDir, `inline-mentions-${theme}.png`),
        });
      }

      // 3. Clicking a property chip navigates to the row and opens RecordPanel
      await propsSection
        .getByRole('button', { name: 'Enterprise Renewal', exact: true })
        .click();

      const dialog = page.getByRole('dialog');
      await expect(dialog).toBeVisible();
      await expect(dialog).toContainText('Enterprise Renewal');
      await expect(dialog).toContainText('Deals');
      const copyLinkButton = dialog.getByRole('button', { name: 'Copy link' });
      const shareButton = dialog.getByRole('button', {
        name: 'Share database',
      });
      await expect(copyLinkButton).toBeVisible();
      await expect(shareButton).toBeVisible();

      // Click Copy link and verify copied URL + toast
      await copyLinkButton.click();
      await expect(page.getByTestId('copy-toast')).toContainText('Link copied');
      const copied = await page.evaluate(
        () => Reflect.get(window, 'copiedLinks') as string[]
      );
      expect(copied).toHaveLength(1);
      expect(copied[0]).toContain(
        `/app/database/${DATABASE_ID}?tableId=${TABLE_ID}&rowId=${ROW_RENEWAL_ID}`
      );

      if (captureDir) {
        await page.screenshot({
          path: join(captureDir, `record-panel-${theme}.png`),
        });
      }

      // Close RecordPanel, then click pasted-URL inline mention chip to verify it navigates to Q4 Platform Migration
      await dialog.getByRole('button', { name: 'Close record' }).click();
      await expect(dialog).toBeHidden();
      await page
        .getByTestId('pasted-url-mention-line')
        .getByRole('link', { name: 'Q4 Platform Migration' })
        .click();
      await expect(dialog).toBeVisible();
      await expect(dialog).toContainText('Q4 Platform Migration');
    });
  }
});
