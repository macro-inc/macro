import { expect, test } from '@playwright/test';

const fixture = '/tests/functional/crm-record-unavailable/index.html';

test.use({
  viewport: { width: 390, height: 844 },
  hasTouch: true,
});

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/dss/**', (route) => route.abort());
});

for (const {
  record,
  message,
  skeletonLabel,
  coldBackLabel,
  listTab,
  titleLabel,
  loadedName,
} of [
  {
    record: 'company',
    message: 'This company couldn’t be loaded.',
    skeletonLabel: 'Loading company',
    coldBackLabel: 'Back to Companies',
    listTab: 'active',
    titleLabel: 'Company name',
    loadedName: 'Example Co',
  },
  {
    record: 'contact',
    message: 'This contact couldn’t be loaded.',
    skeletonLabel: 'Loading contact',
    coldBackLabel: 'Back to People',
    listTab: 'people',
    titleLabel: 'Contact name',
    loadedName: 'Example Contact',
  },
] as const) {
  test(`phone ${record} page leaves its skeleton on a failed read and offers Try again and a cold-link back action`, async ({
    page,
  }) => {
    await page.goto(`${fixture}?record=${record}&phase=pending&history=0`);
    expect(await page.evaluate(() => window.innerWidth)).toBe(390);

    await expect(
      page.getByRole('status', { name: skeletonLabel, exact: true })
    ).toBeVisible();
    await expect(
      page.getByRole('status', {
        name: `${skeletonLabel} details`,
        exact: true,
      })
    ).toBeVisible();

    await page.getByRole('button', { name: 'Fail read' }).click();

    const alert = page.getByRole('alert');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);
    await expect(
      page.getByRole('status', { name: skeletonLabel, exact: true })
    ).toHaveCount(0);
    await expect(
      page.getByRole('status', {
        name: `${skeletonLabel} details`,
        exact: true,
      })
    ).toHaveCount(0);

    // Switching tabs while unavailable must keep the error state, not a tab skeleton.
    await page.getByRole('button', { name: 'Switch to tasks' }).click();
    await expect(alert).toContainText(message);
    await expect(
      page.getByRole('status', { name: 'Loading tasks' })
    ).toHaveCount(0);
    await page.getByRole('button', { name: 'Switch to overview' }).click();

    await alert.getByRole('button', { name: coldBackLabel }).click();
    await expect(page.getByTestId('back-log')).toHaveText(
      `replace:companies:${listTab}:true`
    );

    const beforeRetry = Number(
      await page.getByTestId('read-count').textContent()
    );
    await page.getByRole('button', { name: 'Allow retry recovery' }).click();
    await alert.getByRole('button', { name: 'Try again' }).click();
    await expect
      .poll(async () =>
        Number(await page.getByTestId('read-count').textContent())
      )
      .toBeGreaterThan(beforeRetry);
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );

    // A transient background refetch error keeps the already-loaded record on
    // screen (FE-48), while a not-found/forbidden refetch switches to the
    // unavailable state.
    await page.getByRole('button', { name: 'Fail transient refetch' }).click();
    await expect(page.getByTestId('refetch-settled')).toHaveText('1');
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );

    await page.getByRole('button', { name: 'Fail not-found refetch' }).click();
    await expect(page.getByTestId('refetch-settled')).toHaveText('2');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);

    // A transient retry failure after NOT_FOUND must not resurrect the old record.
    await page.getByRole('button', { name: 'Fail transient refetch' }).click();
    await expect(page.getByTestId('refetch-settled')).toHaveText('3');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);

    await page.getByRole('button', { name: 'Allow retry recovery' }).click();
    await alert.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );
  });

  test(`phone ${record} unavailable state uses Go back when split history exists`, async ({
    page,
  }) => {
    await page.goto(`${fixture}?record=${record}&phase=error&history=1`);
    expect(await page.evaluate(() => window.innerWidth)).toBe(390);

    const alert = page.getByRole('alert');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);

    await alert.getByRole('button', { name: 'Go back' }).click();
    await expect(page.getByTestId('back-log')).toHaveText('goBack');
  });
}
