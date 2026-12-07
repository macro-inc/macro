import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  await page.route('https://**', (route) => route.abort());
  await page.routeWebSocket('**', (socket) => socket.close());
});

test('a person at an archived company describes restricted team access', async ({
  page,
}, info) => {
  test.skip(
    !!info.project.use.isMobile,
    'Touch devices do not show hover tooltips'
  );
  await page.goto('/?companyArchived&legacyParent&companySummary');
  await page
    .locator('h1')
    .locator('..')
    .getByText('Team', { exact: true })
    .hover();
  await expect(
    page.getByText('Team admins and owners can open archived records', {
      exact: true,
    })
  ).toBeVisible();
});

function opened(page: Page) {
  return page.evaluate(() => window.archiveFixture.opened());
}

function button(page: Page, name: string) {
  return page.getByRole('button', { name, exact: true });
}

// The overlay's open transition starts on its first painted frame, and a
// resize reaches the panel through a ResizeObserver on the next frame.
function painted(page: Page) {
  return page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      )
  );
}

test('a company emails its team, adds a task and asks Macro about itself', async ({
  page,
}) => {
  await page.goto('/?kind=company');
  await expect(
    page.locator('h1').locator('..').getByText('Team', { exact: true })
  ).toBeVisible();
  const topBar = page.locator('header');
  for (const name of ['Ask Macro', 'Share', 'Copy company link']) {
    await expect(
      topBar.getByRole('button', { name, exact: true })
    ).toBeVisible();
  }
  await expect(button(page, 'Archive')).toHaveCount(0);

  const heading = page.getByLabel('Company details', { exact: true });
  await heading.getByRole('button', { name: 'Email', exact: true }).click();
  await heading.getByRole('button', { name: 'Task', exact: true }).click();
  await topBar.getByRole('button', { name: 'Ask Macro', exact: true }).click();
  await topBar.getByRole('button', { name: 'Share', exact: true }).click();

  // The archived second person is not on the team the email goes to.
  expect(await opened(page)).toEqual([
    { action: 'email', recipients: ['person1@example.com'] },
    { action: 'task', key: 'crm:company:company-1', references: ['company-1'] },
    {
      action: 'chat',
      type: 'company',
      id: 'company-1',
      name: 'Example company',
    },
    {
      action: 'share',
      type: 'company',
      id: 'company-1',
      name: 'Example company',
    },
  ]);
});

test('a person is emailed, tasked with their company, and asked about', async ({
  page,
}) => {
  await page.goto('/?kind=contact');
  await expect(
    page.locator('h1').locator('..').getByText('Team', { exact: true })
  ).toBeVisible();
  const topBar = page.locator('header');
  for (const name of ['Ask Macro', 'Share', 'Copy contact link']) {
    await expect(
      topBar.getByRole('button', { name, exact: true })
    ).toBeVisible();
  }
  await expect(button(page, 'Archive')).toHaveCount(0);

  const heading = page.getByLabel('Contact details', { exact: true });
  await heading.getByRole('button', { name: 'Email', exact: true }).click();
  await heading.getByRole('button', { name: 'Task', exact: true }).click();
  await topBar.getByRole('button', { name: 'Ask Macro', exact: true }).click();

  expect(await opened(page)).toEqual([
    { action: 'email', recipients: ['person1@example.com'] },
    {
      action: 'task',
      key: 'crm:contact:contact-1',
      references: ['contact-1', 'company-1'],
    },
    {
      action: 'chat',
      type: 'contact',
      id: 'contact-1',
      name: 'Example person',
    },
  ]);
});

test('Email waits for an address and says what is missing', async ({
  page,
  isMobile,
}) => {
  for (const [kind, label, reason] of [
    ['contact', 'Contact details', 'Add an email address first'],
    ['company', 'Company details', 'Add a person to email the team'],
  ]) {
    await page.goto(`/?kind=${kind}&empty`);
    const email = page
      .getByLabel(label, { exact: true })
      .getByRole('button', { name: 'Email', exact: true });
    await expect(email).toBeDisabled();
    if (!isMobile) {
      await email.hover({ force: true });
      await expect(page.getByRole('tooltip')).toContainText(reason);
    }
  }
  expect(await opened(page)).toEqual([]);
});

test('details open beside the record only in a pane at least 960px wide', async ({
  page,
  isMobile,
}) => {
  test.skip(isMobile, 'Touch keeps the details in a closed drawer.');
  const details = page.getByRole('complementary', { name: 'Block details' });
  const record = page.getByLabel('Contact details', { exact: true });

  await page.setViewportSize({ width: 960, height: 800 });
  await page.goto('/?kind=contact&beside');
  await expect(details).toBeVisible();
  await expect(page.locator('[data-side-panel-beside]')).toHaveCount(1);
  const detailsLeft = (await details.boundingBox())!.x;
  const recordRight = await record.evaluate(
    (element) => element.getBoundingClientRect().right
  );
  expect(recordRight).toBeLessThanOrEqual(detailsLeft);
  // A click on the record leaves the panel beside it open.
  await page.mouse.click(20, 400);
  await expect(details).toBeVisible();
  await expect(
    details.getByRole('button', { name: 'Archive person', exact: true })
  ).toBeVisible();

  await page.setViewportSize({ width: 959, height: 800 });
  await page.goto('/?kind=contact&beside');
  await expect(record).toBeVisible();
  await expect(details).toHaveCount(0);
  await button(page, 'Show details').click();
  await expect(details).toBeVisible();
  await expect(page.locator('[data-side-panel-beside]')).toHaveCount(0);
  await painted(page);
  await page.mouse.click(20, 400);
  await expect(details).toHaveCount(0);
});

test('details beside the record step away while the pane is too narrow', async ({
  page,
  isMobile,
}) => {
  test.skip(isMobile, 'Touch keeps the details in a closed drawer.');
  const details = page.getByRole('complementary', { name: 'Block details' });

  await page.setViewportSize({ width: 1200, height: 800 });
  await page.goto('/?kind=contact&beside');
  await expect(details).toBeVisible();

  await page.setViewportSize({ width: 900, height: 800 });
  await expect(details).toHaveCount(0);
  await expect(button(page, 'Show details')).toBeVisible();

  await page.setViewportSize({ width: 1200, height: 800 });
  await expect(details).toBeVisible();
  await expect(page.locator('[data-side-panel-beside]')).toHaveCount(1);

  // A toggle while the pane is narrow leaves the wide layout as it was.
  await page.setViewportSize({ width: 900, height: 800 });
  await expect(details).toHaveCount(0);
  await button(page, 'Show details').click();
  await expect(details).toBeVisible();
  await painted(page);
  await page.mouse.click(20, 400);
  await expect(details).toHaveCount(0);
  await page.setViewportSize({ width: 1200, height: 800 });
  await expect(page.locator('[data-side-panel-beside]')).toHaveCount(1);
  await expect(details).toBeVisible();

  // Closed by the reader beside the record, they stay closed.
  await button(page, 'Hide details').click();
  await expect(details).toHaveCount(0);
  await page.setViewportSize({ width: 900, height: 800 });
  await painted(page);
  await page.setViewportSize({ width: 1200, height: 800 });
  await painted(page);
  await expect(details).toHaveCount(0);
  await expect(button(page, 'Show details')).toBeVisible();
});

test('on a phone the top bar keeps every action and the details sheet holds Archive', async ({
  page,
  isMobile,
}) => {
  test.skip(!isMobile, 'Phone layout only.');
  for (const [kind, label, archive] of [
    ['contact', 'Contact details', 'Archive person'],
    ['company', 'Company details', 'Archive company'],
  ]) {
    await page.goto(`/?kind=${kind}`);
    const heading = page.getByLabel(label, { exact: true });
    for (const control of [
      button(page, 'Ask Macro'),
      button(page, 'Share'),
      button(page, `Copy ${kind} link`),
      heading.getByRole('button', { name: 'Email', exact: true }),
      heading.getByRole('button', { name: 'Task', exact: true }),
    ]) {
      await expect(control).toBeInViewport({ ratio: 1 });
    }
    await button(page, 'Show details').click();
    const sheet = page.getByRole('dialog', { name: 'Item details' });
    await expect(sheet.getByRole('button', { name: archive })).toBeVisible();
  }
});
