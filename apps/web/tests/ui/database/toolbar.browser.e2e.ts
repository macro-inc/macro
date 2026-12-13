import { expect, type Page, test } from '@playwright/test';
import type { AccessRequest } from '../../../src/lib/service-clients/service-storage/generated/schemas/accessRequest';
import type { DatabaseDetail } from '../../../src/lib/service-clients/service-storage/generated/schemas/databaseDetail';

async function open(page: Page, query: string) {
  await page.goto(`/tests/ui/database/toolbar.html?${query}`);
  await expect(page.getByRole('group', { name: 'Views' })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

/**
 * How far the pressed view tab reaches past either edge of the view rail, in
 * pixels. Tests poll it: no locator assertion measures one box against another.
 */
function selectedTabOverflow(page: Page) {
  return page.getByRole('group', { name: 'Views' }).evaluate((rail) => {
    const tab = rail.querySelector('[aria-pressed="true"]');
    if (!tab) throw new Error('No view tab is pressed.');
    const railBox = rail.getBoundingClientRect();
    const tabBox = tab.getBoundingClientRect();
    return Math.max(
      railBox.left - tabBox.left,
      tabBox.right - railBox.right,
      0
    );
  });
}

for (const width of [320, 390, 430]) {
  test.describe(`phone database page at ${width}px`, () => {
    test.use({
      viewport: { width, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    // When this fails, a phone has to scroll the page sideways to reach a
    // toolbar control, or a control is too small to tap.
    test('keeps every control on screen at a tappable size', async ({
      page,
    }) => {
      await open(page, '');

      const pageWidths = await page.evaluate(() => ({
        scroll: document.documentElement.scrollWidth,
        client: document.documentElement.clientWidth,
      }));
      expect(pageWidths.scroll).toBe(pageWidths.client);

      const toolbar = page.locator('[data-database-toolbar]');
      for (const name of [
        'Table: Contract renewals for the coming fiscal year',
        'New record',
        'Search',
        'Filter',
        'Sort',
        'View actions',
      ]) {
        const box = await toolbar
          .getByRole('button', { name, exact: true })
          .boundingBox();
        if (!box) throw new Error(`${name} has no box.`);
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(width);
        expect(box.height).toBeGreaterThanOrEqual(36);
      }

      // An open search is the widest the first row gets.
      await toolbar.getByRole('button', { name: 'Search', exact: true }).tap();
      const search = await page
        .getByRole('combobox', { name: 'Search every table' })
        .boundingBox();
      const tables = await toolbar
        .getByRole('button', { name: /^Table: / })
        .boundingBox();
      if (!search || !tables) throw new Error('The first row has no boxes.');
      expect(search.x + search.width).toBeLessThanOrEqual(width);
      expect(tables.x).toBeGreaterThanOrEqual(0);
      expect(tables.width).toBeGreaterThanOrEqual(36);
    });

    test('switches tables from the table menu', async ({ page }) => {
      await open(page, '');

      await page.getByRole('button', { name: /^Table: / }).tap();
      await expect(
        page.getByRole('menuitemradio', {
          name: 'Contract renewals for the coming fiscal year',
        })
      ).toHaveAttribute('aria-checked', 'true');
      await page.getByRole('menuitemradio', { name: 'Invoices' }).tap();

      await expect(page.getByRole('menu')).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Table: Invoices' })
      ).toBeFocused();
    });

    test('names and creates a table from the table menu', async ({ page }) => {
      await open(page, '');

      const tables = page.getByRole('button', { name: /^Table: / });
      await tables.tap();
      await page.getByRole('menuitem', { name: 'New table' }).tap();
      const name = page.getByRole('textbox', { name: 'Name' });
      await expect(name).toBeFocused();

      await name.fill('Invoices');
      await page.getByRole('button', { name: 'Create table' }).tap();
      await expect(page.getByRole('alert')).toHaveText(
        'A table with this name already exists. Try another name.'
      );

      // When this fails, closing the dialog dropped focus or left the page
      // ignoring taps.
      await page.getByRole('button', { name: 'Cancel' }).tap();
      await expect(tables).toBeFocused();
      await tables.tap();
      await page.getByRole('menuitem', { name: 'New table' }).tap();
      await name.fill('Risks');
      await page.getByRole('button', { name: 'Create table' }).tap();

      await expect(page.getByRole('dialog')).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Table: Risks' })
      ).toBeFocused();
    });

    // When this fails, retrying a table that was created but not loaded
    // creates it a second time.
    test('opens a table that was created but not loaded, without creating it again', async ({
      page,
    }) => {
      await open(page, 'unready');

      await page.getByRole('button', { name: /^Table: / }).tap();
      await page.getByRole('menuitem', { name: 'New table' }).tap();
      await page.getByRole('textbox', { name: 'Name' }).fill('Risks');
      await page.getByRole('button', { name: 'Create table' }).tap();
      await expect(page.getByRole('alert')).toHaveText(
        'Your table is ready, but could not be loaded.'
      );
      await page.getByRole('button', { name: 'Open table' }).tap();

      await expect(
        page.getByRole('button', { name: 'Table: Risks' })
      ).toBeVisible();
      await expect(page.getByLabel('Tables', { exact: true })).toHaveText('4');
    });

    test('creates the first table of a database without tables', async ({
      page,
    }) => {
      await page.goto('/tests/ui/database/toolbar.html?empty');

      await page.getByRole('button', { name: 'New table' }).tap();
      await page.getByRole('textbox', { name: 'Name' }).fill('Vendors');
      await page.getByRole('button', { name: 'Create table' }).tap();

      // When this fails, the dialog going with the empty state left the page
      // ignoring taps.
      await page.getByRole('button', { name: 'Table: Vendors' }).tap();
      await expect(
        page.getByRole('menuitemradio', { name: 'Vendors' })
      ).toHaveAttribute('aria-checked', 'true');
    });

    // When this fails, the open view's tab is scrolled out of the rail, so the
    // toolbar no longer says which view is on screen.
    test('shows the selected view tab whole', async ({ page }) => {
      // The web font arrives after the toolbar has drawn and revealed its
      // tab, as on a first visit: the wider tabs must be revealed again.
      let releaseFonts = () => {};
      const fontsHeld = new Promise<void>((resolve) => {
        releaseFonts = resolve;
      });
      await page.route('**/*.woff2', async (route) => {
        await fontsHeld;
        await route.continue();
      });
      // The page's load event waits for the font, so only for its document.
      await page.goto('/tests/ui/database/toolbar.html?selected=view-8', {
        waitUntil: 'domcontentloaded',
      });
      await expect(page.getByRole('group', { name: 'Views' })).toBeVisible();
      releaseFonts();
      await page.evaluate(() => document.fonts.ready);
      await expect.poll(() => selectedTabOverflow(page)).toBeLessThan(1);

      await page.getByRole('button', { name: 'All records' }).tap();
      await expect.poll(() => selectedTabOverflow(page)).toBeLessThan(1);
    });

    test('creates a view from the view actions menu with the keyboard', async ({
      page,
    }) => {
      await open(page, '');

      await page.getByRole('button', { name: 'View actions' }).focus();
      await page.keyboard.press('Enter');
      await expect(
        page.getByRole('menuitem', { name: 'Table' })
      ).toHaveAttribute('data-highlighted', '');
      await page.keyboard.press('ArrowDown');
      await expect(
        page.getByRole('menuitem', { name: 'Board' })
      ).toHaveAttribute('data-highlighted', '');
      await page.keyboard.press('Enter');

      await expect(page.getByRole('menu')).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Board view', exact: true })
      ).toHaveAttribute('aria-pressed', 'true');
      await expect.poll(() => selectedTabOverflow(page)).toBeLessThan(1);
    });

    test('renames and deletes the selected view from the view actions menu', async ({
      page,
    }) => {
      await open(page, 'selected=view-4');

      await page.getByRole('button', { name: 'View actions' }).tap();
      await page.getByRole('menuitem', { name: 'Rename view' }).tap();
      const name = page.getByRole('textbox', { name: 'View name' });
      await expect(name).toBeFocused();
      await name.fill('Late');
      await name.press('Enter');
      const renamed = page.getByRole('button', { name: 'Late', exact: true });
      await expect(renamed).toHaveAttribute('aria-pressed', 'true');

      await page.getByRole('button', { name: 'View actions' }).tap();
      await page.getByRole('menuitem', { name: 'Delete view' }).tap();
      await page.getByRole('button', { name: 'Cancel' }).tap();
      await page.getByRole('button', { name: 'View actions' }).tap();
      await page.getByRole('menuitem', { name: 'Delete view' }).tap();
      await page.getByRole('button', { name: 'Delete view' }).tap();
      await expect(renamed).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'All records' })
      ).toHaveAttribute('aria-pressed', 'true');
      await page.getByRole('button', { name: 'Active', exact: true }).tap();
      await expect(
        page.getByRole('button', { name: 'Active', exact: true })
      ).toHaveAttribute('aria-pressed', 'true');
    });
  });
}

test.describe('desktop database page', () => {
  test.use({ viewport: { width: 1400, height: 900 } });

  // When this fails, the desktop toolbar wrapped or lost its New view button.
  test('keeps one row with the New view button and no view actions menu', async ({
    page,
  }) => {
    await open(page, '');

    await expect(page.getByRole('button', { name: 'New view' })).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'View actions' })
    ).toHaveCount(0);
    const views = await page
      .getByRole('group', { name: 'Views' })
      .boundingBox();
    const record = await page
      .getByRole('button', { name: 'New record' })
      .boundingBox();
    if (!views || !record) throw new Error('The toolbar is not laid out.');
    expect(
      Math.abs(views.y + views.height / 2 - (record.y + record.height / 2))
    ).toBeLessThan(2);
  });
});

const embedDatabaseId = '00000000-0000-4000-8000-000000000042';
const embedDetail: DatabaseDetail = {
  database: {
    id: embedDatabaseId,
    name: 'Private database',
    owner_id: 'macro|owner@example.com',
    created_at: '2026-01-01T00:00:00Z',
    project_id: null,
    trashed_at: null,
  },
  grant: 'view',
  tables: [
    {
      table: {
        database_id: embedDatabaseId,
        id: '00000000-0000-4000-8000-000000000043',
        name: 'Private table',
        position: 'a0',
        version: 0,
      },
      columns: [],
      sql_name: '"Private database"."Private table"',
      views: [],
    },
  ],
};

const embedDetailPath = `**/dss/databases/${embedDatabaseId}`;
const embedAccessPath = `**/dss/entities/database/${embedDatabaseId}/access-requests`;
const embedFixturePath = '/tests/ui/database/embed.html';

for (const status of [401, 403]) {
  test(`expanded database behind HTTP ${status} submits and reloads a single View request`, async ({
    page,
  }) => {
    const firstState = Promise.withResolvers<void>();
    const response = Promise.withResolvers<void>();
    let failed = false;
    let failState = false;
    let mine: AccessRequest | null = null;
    const submitted: unknown[] = [];
    await page.route('**/jwt/refresh', (route) =>
      route.fulfill({ status: 204 })
    );
    await page.route(embedDetailPath, (route) =>
      route.fulfill({
        status,
        json: { message: 'Denied' },
      })
    );
    await page.route(`${embedAccessPath}?offset=0`, async (route) => {
      await firstState.promise;
      if (failState) {
        await route.fulfill({
          status: 500,
          json: { message: 'Offline' },
        });
        return;
      }
      await route.fulfill({
        json: {
          canReview: false,
          accessLevel: null,
          supportedLevels: ['view', 'edit'],
          mine,
          requests: [],
          pendingCount: 0,
        },
      });
    });
    await page.route(`${embedAccessPath}/mine`, async (route) => {
      submitted.push(route.request().postDataJSON());
      if (!failed) {
        failed = true;
        await route.fulfill({
          status: 403,
          json: { message: 'Denied' },
        });
        return;
      }
      await response.promise;
      mine = {
        status: 'pending',
        requestedLevel: 'view',
        revision: 1,
        id: 'request-id',
        requesterId: 'macro|reader@example.com',
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
      };
      failState = true;
      await route.fulfill({ json: mine });
    });

    await Promise.all([
      page.waitForRequest(`${embedAccessPath}?offset=0`),
      page.goto(embedFixturePath, { waitUntil: 'domcontentloaded' }),
    ]);
    try {
      await expect(page.getByLabel('Loading access request')).toBeVisible();
      await expect(page.getByText('Private serialized title')).toHaveCount(0);
    } finally {
      firstState.resolve();
    }
    const card = page.getByRole('region', { name: 'Database', exact: true });
    const request = card.getByRole('button', { name: 'Request access' });
    await expect(request).toBeEnabled();
    expect((await card.boundingBox())?.height).toBeLessThan(200);

    // The embed's controls take the pointer only while it is hovered.
    await card.hover();
    await card.getByRole('button', { name: 'Collapse' }).click();
    await expect(request).toHaveCount(0);
    await expect(page.getByText('Private serialized title')).toHaveCount(0);
    await card.getByRole('button', { name: 'Expand' }).click();
    await request.click();
    await expect(card.getByRole('alert')).toContainText(
      'Could not update access'
    );
    await card.getByRole('button', { name: 'Retry' }).click();
    await request.click();
    try {
      await expect(
        card.getByRole('button', { name: 'Requesting access…' })
      ).toBeDisabled();
    } finally {
      response.resolve();
    }
    await expect(card.getByText('Access requested')).toBeVisible();
    await expect(card.getByRole('alert')).toContainText(
      'Could not load access requests'
    );
    await expect(request).toHaveCount(0);
    expect(submitted).toEqual([
      { requestedLevel: 'view' },
      { requestedLevel: 'view' },
    ]);

    failState = false;
    await page.reload();
    await expect(card.getByText('Access requested')).toBeVisible();
    await expect(request).toHaveCount(0);
    expect(submitted).toHaveLength(2);
  });
}

test('expanded database hides cached data on refusal and reloads a newly granted database', async ({
  page,
}) => {
  let allowed = true;
  let granted = false;
  let stateReads = 0;
  await page.route(`${embedDetailPath}/awareness`, (route) =>
    route.fulfill({ status: 204 })
  );
  await page.route(embedDetailPath, (route) => {
    if (!allowed && !granted)
      return route.fulfill({
        status: 403,
        json: { message: 'Denied' },
      });
    return route.fulfill({ json: embedDetail });
  });
  await page.route(`${embedAccessPath}?offset=0`, (route) => {
    stateReads += 1;
    return route.fulfill({
      status: granted ? 200 : 500,
      json: {
        accessLevel: granted ? 'view' : null,
        canReview: false,
        supportedLevels: ['view', 'edit'],
        requests: [],
        pendingCount: 0,
      },
    });
  });
  await page.goto(embedFixturePath);
  const loaded = page.getByRole('region', {
    name: 'Database: Private database',
  });
  await expect(
    loaded.getByRole('button', { name: 'Database table' })
  ).toHaveText('Private table');
  expect(stateReads).toBe(0);

  allowed = false;
  await page.getByRole('button', { name: 'Refresh database' }).click();
  const denied = page.getByRole('region', { name: 'Database', exact: true });
  await expect(denied.getByRole('alert')).toContainText(
    'Could not load access requests'
  );
  await expect(loaded).toHaveCount(0);
  await expect(page.getByText('Private table')).toHaveCount(0);
  await expect(
    denied.getByRole('button', { name: 'Request access' })
  ).toHaveCount(0);

  granted = true;
  await denied.getByRole('button', { name: 'Retry' }).click();
  await expect(
    loaded.getByRole('button', { name: 'Database table' })
  ).toHaveText('Private table');
});
