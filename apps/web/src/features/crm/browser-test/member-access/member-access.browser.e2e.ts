import { expect, type Locator, type Page, test } from '@playwright/test';

test.beforeEach(async ({ context }) => {
  await context.route('https://**', (route) => route.abort());
  await context.routeWebSocket('**/*', (socket) => socket.close());
});

async function openFixture(page: Page, path: string) {
  await page.goto(path);
  await expect(page.getByTestId('record-mounts')).toBeAttached({
    timeout: 30_000,
  });
}

test('a failed first proof shows the existing retry state and recovers locally', async ({
  page,
}, info) => {
  let available = false;
  await page.route('**/fixture-authority', (route) =>
    route.fulfill({
      status: available ? 200 : 503,
      headers: available
        ? {
            'x-macro-crm-access':
              '00000000-0000-7000-8000-000000000001:allowed',
          }
        : {},
      body: '{}',
    })
  );
  await openFixture(page, '/');
  await expect(
    page.getByRole('button', { name: 'Try again', exact: true })
  ).toBeVisible();
  await expect(page.getByRole('status', { name: 'Loading…' })).toHaveCount(0);
  await expect(page.getByText("You don't have access to CRM")).toHaveCount(0);
  const navigation =
    info.project.name === 'phone'
      ? page.getByRole('navigation', { name: 'CRM views' })
      : page.locator('aside[data-view-sidebar]');
  await expect(
    navigation.getByRole('button', { name: 'People', exact: true })
  ).toBeVisible();
  available = true;
  await page.getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(page.getByText('Private record content')).toBeVisible();
});

test('revokes real workspace records, retains a shared pipeline, and restores access', async ({
  context,
  page,
}, info) => {
  let allowed = true;
  await context.route('**/fixture-authority', (route) =>
    route.fulfill({
      status: 200,
      headers: {
        'x-macro-crm-access': `00000000-0000-7000-8000-000000000001:${allowed ? 'allowed' : 'denied'}`,
      },
      body: '{}',
    })
  );
  await openFixture(page, '/');
  await expect(page.getByText('Private record content')).toBeVisible();
  const pipeline = await context.newPage();
  await openFixture(pipeline, '/?view=pipeline');
  await expect(pipeline.getByTestId('shared-pipeline')).toBeVisible();
  await pipeline
    .getByRole('button', { name: 'Open referenced record' })
    .click();
  await expect(pipeline.getByText('Private record detail')).toBeVisible();
  await expect(pipeline.getByTestId('record-mounts')).toHaveText('1');

  allowed = false;
  for (const current of [page, pipeline]) {
    await current
      .getByRole('button', { name: 'Check access', exact: true })
      .click();
  }
  // Customers' default tab opens the shared pipeline instead of the denied screen.
  await expect(page.getByTestId('shared-pipeline')).toBeVisible();
  await expect(
    pipeline.getByText("You don't have access to CRM").first()
  ).toBeVisible();
  await expect(page.getByText('Private record content')).toHaveCount(0);
  await expect(pipeline.getByText('Private record detail')).toHaveCount(0);
  await expect(pipeline.getByTestId('record-disposals')).toHaveText('1');
  const directory = process.env.CRM_ACCESS_SCREENSHOTS;
  if (directory)
    await pipeline.screenshot({
      path: `${directory}/record-denied-${info.project.name}.png`,
      fullPage: true,
    });

  for (const current of [page, pipeline]) {
    const navigation =
      info.project.name === 'phone'
        ? current.getByRole('navigation', { name: 'CRM views' })
        : current.locator('aside[data-view-sidebar]');
    await expect(
      navigation.getByRole('button', { name: 'Companies', exact: true })
    ).toHaveCount(0);
    await expect(
      navigation.getByRole('button', { name: /Private collection/ })
    ).toHaveCount(0);
    await navigation.getByRole('button', { name: /Shared pipeline/ }).click();
    await expect(current.getByTestId('shared-pipeline')).toBeVisible();
  }
  await page.getByRole('button', { name: 'Open records route' }).click();
  await expect(page.getByTestId('shared-pipeline')).toBeVisible();
  await expect(page.getByText("You don't have access to CRM")).toHaveCount(0);
  // The pipeline editor's record action opens the record's own access-denied state.
  await pipeline
    .getByRole('button', { name: 'Open referenced record' })
    .click();
  await expect(
    pipeline.getByText("You don't have access to CRM").first()
  ).toBeVisible();
  await expect(pipeline.getByTestId('record-mounts')).toHaveText('1');
  await pipeline.getByRole('button', { name: 'Open shared pipeline' }).click();
  await expect(pipeline.getByTestId('shared-pipeline')).toBeVisible();

  allowed = true;
  for (const current of [page, pipeline]) {
    await current
      .getByRole('button', { name: 'Check access', exact: true })
      .click();
  }
  await page.getByRole('button', { name: 'Open records route' }).click();
  await expect(page.getByText('Private record content')).toBeVisible();
  await pipeline
    .getByRole('button', { name: 'Open referenced record' })
    .click();
  await expect(pipeline.getByText('Private record detail')).toBeVisible();
  for (const current of [page, pipeline]) {
    expect(
      await current.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth
      )
    ).toBe(true);
  }
});

for (const shared of [true, false]) {
  test(`Customers opens for a denied member ${shared ? 'on their shared pipeline' : 'on the denied screen without one'}`, async ({
    page,
  }, info) => {
    await page.route('**/fixture-authority', (route) =>
      route.fulfill({
        status: 200,
        headers: {
          'x-macro-crm-access': '00000000-0000-7000-8000-000000000001:denied',
        },
        body: '{}',
      })
    );
    await openFixture(page, shared ? '/' : '/?no-pipelines');
    if (shared) {
      await expect(page.getByTestId('shared-pipeline')).toBeVisible();
      await expect(page.getByText("You don't have access to CRM")).toHaveCount(
        0
      );
    } else {
      await expect(
        page.getByText("You don't have access to CRM").first()
      ).toBeVisible();
    }
    await expect(page.getByText('Private record content')).toHaveCount(0);
    const directory = process.env.CRM_ACCESS_SCREENSHOTS;
    if (directory)
      await page.screenshot({
        path: `${directory}/${shared ? 'landing-pipeline' : 'no-shared-pipeline'}-${info.project.name}.png`,
        fullPage: true,
      });
  });
}

test('losing access with Customers open lands on a pipeline still shared, not a cached team pipeline', async ({
  page,
}) => {
  let allowed = true;
  await page.route('**/fixture-authority', (route) =>
    route.fulfill({
      status: 200,
      headers: {
        'x-macro-crm-access': `00000000-0000-7000-8000-000000000001:${allowed ? 'allowed' : 'denied'}`,
      },
      body: '{}',
    })
  );
  await page.route('**/fixture-pipelines', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(allowed ? ['team', 'shared'] : ['shared']),
    })
  );
  await openFixture(page, '/?team-pipeline');
  await expect(page.getByText('Private record content')).toBeVisible();

  allowed = false;
  await page.getByRole('button', { name: 'Check access', exact: true }).click();
  await expect(page.getByTestId('shared-pipeline')).toBeVisible();
  await expect(page.getByTestId('team-pipeline')).toHaveCount(0);
  await expect(
    page.getByText('This pipeline is unavailable or you no longer have access.')
  ).toHaveCount(0);
});

test('the denied real workspace can reopen collapsed navigation and return to a shared pipeline', async ({
  page,
}, info) => {
  let allowed = true;
  await page.route('**/fixture-authority', (route) =>
    route.fulfill({
      status: 200,
      headers: {
        'x-macro-crm-access': `00000000-0000-7000-8000-000000000001:${allowed ? 'allowed' : 'denied'}`,
      },
      body: '{}',
    })
  );
  await openFixture(page, '/?view=pipeline&collapsed');
  await page.getByRole('button', { name: 'Open referenced record' }).click();
  await expect(page.getByText('Private record detail')).toBeVisible();
  allowed = false;
  await page.getByRole('button', { name: 'Check access', exact: true }).click();
  await expect(
    page.getByText("You don't have access to CRM").first()
  ).toBeVisible();
  await page
    .getByRole('button', {
      name: info.project.name === 'phone' ? 'Show sidebar' : 'Show navigation',
      exact: true,
    })
    .click();
  const sidebar = page.locator('aside[data-view-sidebar]');
  await sidebar.getByRole('button', { name: /Shared pipeline/ }).click();
  await expect(page.getByTestId('shared-pipeline')).toBeVisible();
  await expect(page.getByText('Private record detail')).toHaveCount(0);
});

test('a team-less proof preserves Customers navigation and the existing join-team empty state', async ({
  page,
}, info) => {
  await page.route('**/fixture-authority', (route) =>
    route.fulfill({
      status: 200,
      headers: { 'x-macro-crm-access': 'none' },
      body: '{}',
    })
  );
  await openFixture(page, '/?no-team');
  await expect(page.getByText('Join a team to enable CRM')).toBeVisible();
  await expect(page.getByText("You don't have access to CRM")).toHaveCount(0);
  const navigation =
    info.project.name === 'phone'
      ? page.getByRole('navigation', { name: 'CRM views' })
      : page.locator('aside[data-view-sidebar]');
  await expect(
    navigation.getByRole('button', { name: 'People', exact: true })
  ).toBeVisible();
});

test('a cold deep link waits for proof and an allowed view survives a transient outage', async ({
  page,
}, info) => {
  let release!: () => void;
  const ready = new Promise<void>((resolve) => {
    release = resolve;
  });
  let offline = false;
  let proofs = 0;
  await page.route('**/fixture-authority', async (route) => {
    proofs++;
    await ready;
    if (offline) return route.abort();
    await route.fulfill({
      status: 200,
      headers: {
        'x-macro-crm-access': '00000000-0000-7000-8000-000000000001:allowed',
      },
      body: '{}',
    });
  });
  await openFixture(page, '/');
  await expect(page.getByRole('status', { name: 'Loading…' })).toBeVisible();
  const navigation =
    info.project.name === 'phone'
      ? page.getByRole('navigation', { name: 'CRM views' })
      : page.locator('aside[data-view-sidebar]');
  await expect(
    navigation.getByRole('button', { name: 'People', exact: true })
  ).toBeVisible();
  await expect(page.getByText("You don't have access to CRM")).toHaveCount(0);
  release();
  await expect(page.getByText('Private record content')).toBeVisible();
  offline = true;
  await page.getByRole('button', { name: 'Check access', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText(
    'Access could not be refreshed'
  );
  await expect(page.getByText('Private record content')).toBeVisible();
  await expect(page.getByText("You don't have access to CRM")).toHaveCount(0);
  expect(proofs).toBe(3); // Boot plus one bounded retry of the explicit refresh.
});

test('another list clears the selection made in the one left', async ({
  context,
  page,
}, info) => {
  await context.route('**/fixture-authority', (route) =>
    route.fulfill({
      status: 200,
      headers: {
        'x-macro-crm-access': '00000000-0000-7000-8000-000000000001:allowed',
      },
      body: '{}',
    })
  );
  await openFixture(page, '/');
  await expect(page.getByText('Private record content')).toBeVisible();
  const navigation =
    info.project.name === 'phone'
      ? page.getByRole('navigation', { name: 'CRM views' })
      : page.locator('aside[data-view-sidebar]');
  const select = page.getByRole('button', { name: 'Select two companies' });
  await select.click();
  await expect(page.getByText('2 selected')).toBeVisible();
  await navigation
    .getByRole('button', { name: 'Companies', exact: true })
    .click();
  await expect(page.getByText('2 selected')).toBeVisible();
  await navigation.getByRole('button', { name: 'People', exact: true }).click();
  await expect(page.getByText('2 selected')).toHaveCount(0);
  await select.click();
  await navigation
    .getByRole('button', { name: 'Companies', exact: true })
    .click();
  await expect(page.getByText('2 selected')).toHaveCount(0);
});

test('Enter on a Customers control does what a click does, not open the highlighted row', async ({
  context,
  page,
}, info) => {
  // A touch device runs no list keys.
  test.skip(info.project.name === 'phone');
  await context.route('**/fixture-authority', (route) =>
    route.fulfill({
      status: 200,
      headers: {
        'x-macro-crm-access': '00000000-0000-7000-8000-000000000001:allowed',
      },
      body: '{}',
    })
  );
  await openFixture(page, '/?keys&admin');
  await expect(page.getByText('Private record content')).toBeVisible();
  const opened = page.getByTestId('opened-row');
  const sidebar = page.locator('aside[data-view-sidebar]');
  const press = async (control: Locator) => {
    await control.focus();
    await page.keyboard.press('Enter');
  };

  const records = sidebar.getByRole('button', { name: 'Records', exact: true });
  await press(records);
  await expect(records).toHaveAttribute('aria-expanded', 'false');
  await press(records);
  await expect(records).toHaveAttribute('aria-expanded', 'true');

  const people = sidebar.getByRole('button', { name: 'People', exact: true });
  await press(people);
  await expect(people).toHaveAttribute('aria-current', 'page');

  for (const name of ['Create CRM record', 'Visibility']) {
    await press(page.getByRole('button', { name, exact: true }).last());
    await expect(page.getByRole('menu')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
  }

  await press(sidebar.getByRole('button', { name: 'CRM settings' }));
  await expect(page.getByText('In-workspace CRM settings')).toBeVisible();
  await press(page.getByRole('button', { name: 'Close settings' }));
  await expect(page.getByText('In-workspace CRM settings')).toHaveCount(0);
  await expect(opened).toBeEmpty();

  // A view picked with the mouse gives Enter back to the highlighted row.
  await page.getByRole('button', { name: 'Open records route' }).click();
  await sidebar.getByRole('button', { name: 'Companies', exact: true }).click();
  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('company-a');

  await page.getByRole('button', { name: 'Select two companies' }).click();
  await press(page.getByRole('button', { name: 'Merge', exact: true }));
  await expect(page.getByTestId('merge-open')).toHaveText('true');
});

test('phone People view swaps the floating pill to Contact without duplicating an inline New contact button', async ({
  page,
}, info) => {
  test.skip(info.project.name !== 'phone', 'Phone-only floating create bar');
  let status = 503;
  await page.route('**/fixture-authority', (route) =>
    route.fulfill({
      status,
      headers:
        status === 200
          ? {
              'x-macro-crm-access':
                '00000000-0000-7000-8000-000000000001:allowed',
            }
          : {},
      body: '{}',
    })
  );
  await openFixture(page, '/');
  const accessory = page.locator('[data-float-region="accessory"]');

  // Errored access suppresses the floating slot so no + Company bleeds over the retry view.
  await expect(
    page.getByRole('button', { name: 'Try again', exact: true })
  ).toBeVisible();
  await expect(accessory.getByRole('button')).toHaveCount(0);
  await expect(accessory).toBeHidden();

  status = 200;
  await page.getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(
    accessory.getByRole('button', { name: 'New company', exact: true })
  ).toHaveText('Company');

  const nav = page.getByRole('navigation', { name: 'CRM views' });
  await nav.getByRole('button', { name: 'People', exact: true }).click();
  const contactPill = accessory.getByRole('button', {
    name: 'New contact',
    exact: true,
  });
  await expect(contactPill).toHaveText('Contact');
  await expect(
    accessory.getByRole('button', { name: 'New company', exact: true })
  ).toHaveCount(0);
  // Only the floating pill carries "New contact" — no duplicate inline header button.
  await expect(
    page.getByRole('button', { name: 'New contact', exact: true })
  ).toHaveCount(1);
  await contactPill.click();
  await expect(page.getByTestId('created-records')).toHaveText('["contact"]');

  // Opening a record detail on narrow phone suppresses the fallback slot when the record adds no accessory.
  await page.getByRole('button', { name: 'Open record route' }).click();
  await expect(accessory.getByRole('button')).toHaveCount(0);
  await expect(accessory).toBeHidden();
});
