import { expect, type Page, test } from '@playwright/test';

const SIZES = [
  { name: 'desktop', width: 1100, height: 800, touch: false },
  { name: 'phone', width: 390, height: 1500, touch: true },
];

// Fixture handlers and local assets override this; never reach a real backend.
test.beforeEach(async ({ page }) => {
  await page.route('**/*', (route) => route.abort());
});

async function open(page: Page, coldCatalog = false) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    // The dev server proxies this prefix to the hosted dev backend.
    if (
      url.origin !==
        `http://localhost:${process.env.EMAIL_FOCUS_ROWS_TEST_PORT ?? '3049'}` ||
      url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.fallback();
      return;
    }
    await route.continue();
  });
  await page.goto(
    `/src/features/email-view/browser-test/sidebar-labels.html${coldCatalog ? '?cold-catalog' : ''}`
  );
  await expect(
    page.getByTestId('one-inbox').getByText('Customers', { exact: true })
  ).toBeVisible({ timeout: 180_000 });
}

function catalogResponse(labels: Record<string, unknown>[]) {
  return {
    data: {
      user: {
        __typename: 'GraphqlUser',
        id: 'viewer',
        emailLabels: labels.map((label) => ({
          __typename: 'GraphqlSoupEmailLabel',
          createdAt: '2026-01-01T00:00:00Z',
          labelListVisibility: 'label_show',
          messageListVisibility: 'show',
          ...label,
        })),
      },
    },
  };
}

const SCREENSHOT_DIR = process.env.SIDEBAR_LABELS_SCREENSHOT_DIR;

async function shoot(page: Page, name: string) {
  if (!SCREENSHOT_DIR) return;
  // Let a branch finish opening before the picture.
  await page.waitForTimeout(400);
  await page.screenshot({
    path: `${SCREENSHOT_DIR}/${name}.png`,
    fullPage: true,
  });
}

// A route still fetching as a test ends must not fail it.
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

for (const size of SIZES) {
  test.describe(size.name, () => {
    const phone = size.touch && size.width < 640;
    test.use({
      viewport: { width: size.width, height: size.height },
      hasTouch: size.touch,
      isMobile: phone,
    });

    test('groups labels by inbox, nests them, and stops at eight', async ({
      page,
    }) => {
      await open(page);
      const all = page.getByTestId('all-inboxes');
      const text = (name: string) => all.getByText(name, { exact: true });
      await expect(text('sam@acme.test')).toBeVisible();
      await expect(text('rivera@northwind.test')).toBeVisible();
      await expect(text('Board')).toBeVisible();
      await expect(text('Receipts')).toBeVisible();
      // An inbox shows its own account photo, as the account picker does.
      await expect(
        all
          .getByRole('button', { name: 'rivera@northwind.test' })
          .locator('img')
      ).toHaveAttribute('src', /^data:image\/svg\+xml/);
      // Gmail's own labels never show; the ninth and the hidden one wait.
      await expect(text('INBOX')).toHaveCount(0);
      await expect(text('Travel')).toHaveCount(0);
      await expect(text('Archive')).toHaveCount(0);
      await shoot(page, `sidebar-${size.name}`);

      await text('2 more').click();
      await expect(text('Travel')).toBeVisible();
      await expect(text('Archive')).toBeVisible();
      await text('Show less').click();
      await expect(text('Travel')).toHaveCount(0);

      await all.getByRole('button', { name: 'Expand Customers' }).click();
      await text('Larkspur').click();
      await expect(
        all.getByRole('button', { name: 'Larkspur', exact: true })
      ).toHaveAttribute('aria-current', 'page');
      await shoot(page, `sidebar-open-${size.name}`);

      await text('rivera@northwind.test').click();
      await expect(text('Board')).toHaveCount(0);
    });

    test('shows the picked inbox alone, without its account row', async ({
      page,
    }) => {
      await open(page);
      const one = page.getByTestId('one-inbox');
      await expect(one.getByText('Customers', { exact: true })).toBeVisible();
      await expect(one.getByText('sam@acme.test', { exact: true })).toHaveCount(
        0
      );
      await expect(one.getByText('Board', { exact: true })).toHaveCount(0);
    });
  });
}

for (const size of SIZES) {
  test.describe(`manage labels ${size.name}`, () => {
    test.use({
      viewport: { width: size.width, height: size.height },
      hasTouch: size.touch,
      isMobile: size.touch,
    });
    test('creates, renames and deletes only in the selected inbox; failed saves keep the form', async ({
      page,
    }) => {
      const writes: {
        method: string;
        inbox: string | undefined;
        body: unknown;
      }[] = [];
      let labels: Record<string, unknown>[] = [];
      let fail = true;
      await page.route('**/*', async (route) => {
        const request = route.request();
        const url = new URL(request.url());
        if (
          url.pathname.includes('/items/soup/graphql') &&
          request.postDataJSON().query.includes('query EmailUserLabels')
        )
          return route.fulfill({ json: catalogResponse(labels) });
        if (!url.pathname.includes('/email/labels')) return route.abort();
        const method = request.method();
        const body = request.postDataJSON();
        writes.push({
          method,
          inbox: request.headers()['x-email-link-id'],
          body,
        });
        if (fail)
          return route.fulfill({
            status: 400,
            json: { error: 'Name already exists' },
          });
        if (method === 'POST')
          labels = [
            {
              id: 'new-label',
              linkId: 'work',
              providerLabelId: 'new-label',
              name: body.label_name,
              type: 'User',
            },
          ];
        if (method === 'PATCH')
          labels = labels.map((label) => ({ ...label, name: body.label_name }));
        if (method === 'DELETE') labels = [];
        return route.fulfill({
          json:
            method === 'PATCH'
              ? { synchronized: true }
              : method === 'POST'
                ? { label: labels[0] }
                : {},
        });
      });
      await open(page);
      await page
        .getByTestId('one-inbox')
        .getByRole('button', { name: 'Manage labels' })
        .click();
      const dialog = page.getByRole('dialog');
      await expect(dialog.getByText('Archive', { exact: true })).toBeVisible();
      await expect(dialog.getByText('Board', { exact: true })).toHaveCount(0);
      await dialog
        .getByRole('textbox', { name: 'New label name' })
        .fill('Planning');
      await dialog.getByRole('button', { name: 'Create', exact: true }).click();
      await expect(dialog.getByRole('alert')).toBeVisible();
      await expect(
        dialog.getByRole('textbox', { name: 'New label name' })
      ).toHaveValue('Planning');
      fail = false;
      await dialog.getByRole('button', { name: 'Create', exact: true }).click();
      await expect(dialog.getByText('Planning', { exact: true })).toBeVisible();
      await expect(
        dialog.getByRole('textbox', { name: 'New label name' })
      ).toHaveValue('');
      await dialog
        .getByRole('button', { name: 'Rename label Planning' })
        .click();
      await dialog
        .getByRole('textbox', { name: 'Label name', exact: true })
        .fill('Roadmap');
      await dialog.getByRole('button', { name: 'Rename', exact: true }).click();
      await expect(dialog.getByText('Roadmap', { exact: true })).toBeVisible();
      await dialog
        .getByRole('button', { name: 'Delete label Roadmap' })
        .click();
      await expect(dialog.getByText(/Your emails/)).toBeVisible();
      await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
      await expect(dialog.getByText('Roadmap', { exact: true })).toHaveCount(0);
      expect(writes.map((write) => write.method)).toEqual([
        'POST',
        'POST',
        'PATCH',
        'DELETE',
      ]);
      expect(writes.every((write) => write.inbox === 'work')).toBe(true);
      await shoot(page, `label-manager-${size.name}`);
    });
  });
}

test('thread labels load without a warm cache, apply and remove, and expose retry after failure', async ({
  page,
}) => {
  let assigned = false;
  let fail = false;
  const writes: unknown[] = [];
  const label = {
    __typename: 'GraphqlSoupEmailLabel',
    id: 'customers',
    linkId: 'work',
    name: 'Customers',
    type: 'user',
    messageListVisibility: 'show',
  };
  const thread = () => ({
    __typename: 'GraphqlSoupEmailThread',
    id: 'thread-1',
    labels: assigned ? [label] : [],
  });
  await page.route('**/*', async (route) => {
    if (!route.request().url().includes('/items/soup/graphql'))
      return route.abort();
    const body = route.request().postDataJSON();
    if (body.query.includes('mutation UpdateEmailThreadLabel')) {
      writes.push(body.variables.input);
      if (fail)
        return route.fulfill({
          json: {
            errors: [
              { message: 'Write rejected', extensions: { code: 'FORBIDDEN' } },
            ],
          },
        });
      assigned = body.variables.input.value;
      return route.fulfill({
        json: { data: { updateEmailThreadLabel: thread() } },
      });
    }
    return route.fulfill({
      json: {
        data: {
          user: { __typename: 'User', id: 'viewer', emailThread: thread() },
        },
      },
    });
  });
  await open(page);
  await page.getByRole('button', { name: 'Labels on email' }).click();
  const dialog = page.getByRole('dialog');
  const checkbox = dialog.getByRole('checkbox', {
    name: 'Customers',
    exact: true,
  });
  await expect(checkbox).toBeEnabled();
  await expect(dialog.getByText('Board', { exact: true })).toHaveCount(0);
  await dialog.getByText('Customers', { exact: true }).click();
  await expect(checkbox).toBeChecked();
  fail = true;
  await dialog.getByText('Customers', { exact: true }).click();
  await expect(dialog.getByRole('alert')).toBeVisible();
  await expect(checkbox).toBeChecked();
  fail = false;
  await dialog.getByText('Customers', { exact: true }).click();
  await expect(checkbox).not.toBeChecked();
  expect(writes).toEqual([
    { threadId: 'thread-1', labelId: 'customers', value: true },
    { threadId: 'thread-1', labelId: 'customers', value: false },
    { threadId: 'thread-1', labelId: 'customers', value: false },
  ]);
});

test('switching inboxes resets editing and Outlook offers no rename', async ({
  page,
}) => {
  await open(page);
  await page
    .getByTestId('all-inboxes')
    .getByRole('button', { name: 'Manage labels' })
    .click();
  const dialog = page.getByRole('dialog');
  await dialog
    .getByRole('textbox', { name: 'New label name' })
    .fill('Unfinished');
  await dialog.getByRole('button', { name: 'sam@acme.test' }).click();
  await page.getByRole('menuitem', { name: 'rivera@northwind.test' }).click();
  await expect(dialog.getByText('Board', { exact: true })).toBeVisible();
  await expect(dialog.getByText('Customers', { exact: true })).toHaveCount(0);
  await expect(
    dialog.getByRole('textbox', { name: 'New label name' })
  ).toHaveValue('');
  await expect(
    dialog.getByRole('button', { name: /^Rename label/ })
  ).toHaveCount(0);
});

test('sidebar Retry recovers the catalog without requesting a thread', async ({
  page,
}) => {
  let fail = true;
  const threadRequests: string[] = [];
  await page.route('**/*', async (route) => {
    const url = route.request().url();
    if (!url.includes('/items/soup/graphql')) return route.abort();
    if (
      !route.request().postDataJSON().query.includes('query EmailUserLabels')
    ) {
      threadRequests.push(url);
      return route.abort();
    }
    return route.fulfill(
      fail
        ? { status: 400, json: { error: 'Catalog unavailable' } }
        : { json: catalogResponse([]) }
    );
  });
  await open(page, true);
  await page
    .getByTestId('one-inbox')
    .getByRole('button', { name: 'Manage labels' })
    .click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('alert')).toBeVisible({ timeout: 20_000 });
  fail = false;
  await dialog.getByRole('button', { name: 'Retry' }).click();
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  await expect(dialog.getByText('No labels found')).toBeVisible();
  expect(threadRequests).toEqual([]);
});

test('an accepted rename can refresh its catalog without repeating the write', async ({
  page,
}) => {
  let ready = false;
  let writes = 0;
  await page.route('**/*', async (route) => {
    const request = route.request();
    if (
      !request.url().includes('/email/labels') &&
      !request.url().includes('/items/soup/graphql')
    )
      return route.abort();
    if (request.method() === 'PATCH') {
      writes += 1;
      return route.fulfill({ json: { synchronized: false } });
    }
    return route.fulfill({
      json: catalogResponse([
        {
          id: 'customers',
          linkId: 'work',
          providerLabelId: 'customers',
          name: ready ? 'Roadmap' : 'Customers',
          type: 'user',
        },
      ]),
    });
  });
  await open(page);
  await page
    .getByTestId('one-inbox')
    .getByRole('button', { name: 'Manage labels' })
    .click();
  const dialog = page.getByRole('dialog');
  await dialog
    .getByRole('button', { name: 'Rename label Customers', exact: true })
    .click();
  await dialog
    .getByRole('textbox', { name: 'Label name', exact: true })
    .fill('Roadmap');
  await dialog.getByRole('button', { name: 'Rename', exact: true }).click();
  await expect(
    dialog.getByRole('button', { name: 'Refresh labels' })
  ).toBeVisible();
  ready = true;
  await dialog.getByRole('button', { name: 'Refresh labels' }).click();
  await expect(dialog.getByText('Roadmap', { exact: true })).toBeVisible();
  expect(writes).toBe(1);
});
