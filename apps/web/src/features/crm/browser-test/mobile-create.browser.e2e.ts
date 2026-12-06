import { expect, type Page, test } from '@playwright/test';

async function openFixture(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto('/src/features/crm/browser-test/mobile-create.html', {
    waitUntil: 'domcontentloaded',
  });
  await expect(page.getByTestId('triggered')).toBeAttached({ timeout: 30_000 });
}

async function selectTab(page: Page, name: string) {
  const pill = page
    .locator('button[aria-pressed]')
    .filter({ hasText: new RegExp(`^${name}$`) })
    .first();
  await pill.scrollIntoViewIfNeeded();
  await pill.click();
}

async function expectAccessoryEmpty(page: Page) {
  const accessory = page.locator('[data-float-region="accessory"]');
  await expect(accessory.getByRole('button')).toHaveCount(0);
  await expect(accessory).toBeHidden();
}

test.describe('phone (390x844 touch)', () => {
  test.setTimeout(180_000);
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test.beforeEach(async ({ page }) => {
    await openFixture(page);
    expect(await page.evaluate(() => window.innerWidth)).toBe(390);
  });

  test('matches the floating create pill to every CRM tab and suppresses it when unavailable', async ({
    page,
  }) => {
    const accessory = page.locator('[data-float-region="accessory"]');

    // Companies (default) -> + Company
    const companyPill = accessory.getByRole('button', {
      name: 'New company',
      exact: true,
    });
    await expect(companyPill).toHaveText('Company');
    await companyPill.click();

    // People -> + Contact
    await selectTab(page, 'People');
    const contactPill = accessory.getByRole('button', {
      name: 'New contact',
      exact: true,
    });
    await expect(contactPill).toHaveText('Contact');
    await expect(companyPill).toHaveCount(0);
    await contactPill.click();

    // Pending and error access states must suppress the optimistic app-wide + Company fallback
    await page.getByRole('button', { name: 'Access pending' }).click();
    await expectAccessoryEmpty(page);
    await page.getByRole('button', { name: 'Access error' }).click();
    await expectAccessoryEmpty(page);
    await page.getByRole('button', { name: 'Access allowed' }).click();
    await expect(contactPill).toHaveText('Contact');

    // Company pipeline -> + Company
    await selectTab(page, 'Deals');
    await expect(companyPill).toHaveText('Company');
    await companyPill.click();

    // Contact pipeline -> + Contact
    await selectTab(page, 'Hiring');
    await expect(contactPill).toHaveText('Contact');
    await contactPill.click();

    // Generic pipeline (editable) -> + Entry, no toolbar duplicate
    await selectTab(page, 'Custom');
    const entryPill = accessory.getByRole('button', {
      name: 'Add entry',
      exact: true,
    });
    await expect(entryPill).toHaveCount(1);
    await expect(entryPill).toHaveText('Entry');
    await expect(
      page.getByTestId('pipeline-toolbar').getByRole('button')
    ).toHaveCount(0);
    // Pending/error access states suppress the floating Entry pill too.
    await page.getByRole('button', { name: 'Access pending' }).click();
    await expectAccessoryEmpty(page);
    await page.getByRole('button', { name: 'Access error' }).click();
    await expectAccessoryEmpty(page);
    await page.getByRole('button', { name: 'Access allowed' }).click();
    await expect(entryPill).toHaveText('Entry');
    await entryPill.click();

    // Generic pipeline (read-only) -> accessory empty and collapsed; + Company does not bleed through
    await selectTab(page, 'Custom RO');
    await expectAccessoryEmpty(page);

    // Sales activity tabs -> floating Task, Email, Note, Call with no duplicate inline header buttons
    for (const [tabName, ariaLabel, visibleText] of [
      ['Sales Tasks', 'New task', 'Task'],
      ['Sales Email', 'New email', 'Email'],
      ['Sales Notes', 'New note', 'Note'],
      ['Sales Calls', 'New call', 'Call'],
    ] as const) {
      await selectTab(page, tabName);
      const pill = accessory.getByRole('button', {
        name: ariaLabel,
        exact: true,
      });
      await expect(pill).toHaveText(visibleText);
      // Only the floating pill carries this create action (no duplicate header button in ActivitySection).
      await expect(
        page.getByRole('button', { name: ariaLabel, exact: true })
      ).toHaveCount(1);
      await pill.click();
    }

    // Narrow detail views inside CollectionPanes unmount the list pane:
    // - Overview without its own accessory is suppressed (-0.8) so + Company cannot bleed through.
    await page.getByRole('button', { name: 'Detail overview' }).click();
    await expectAccessoryEmpty(page);

    // - Settings (-0.6) suppresses the floating pill.
    await page.getByRole('button', { name: 'Detail settings' }).click();
    await expectAccessoryEmpty(page);

    // - RecordSection (-0.5) shows its own floating pill.
    await page.getByRole('button', { name: 'Detail section' }).click();
    const sectionPill = accessory.getByRole('button', {
      name: 'Add contact',
      exact: true,
    });
    await expect(sectionPill).toBeVisible();
    await sectionPill.click();
    await page.getByRole('button', { name: 'Detail none' }).click();

    // Focusing an editable input hides the floating pill; blurring restores it
    await selectTab(page, 'People');
    await expect(contactPill).toBeVisible();
    const search = page.getByRole('searchbox', { name: 'Search input' });
    await search.focus();
    await expectAccessoryEmpty(page);
    await search.blur();
    await expect(contactPill).toBeVisible();

    // Denied member on a shared generic pipeline gets app-wide + New and keeps toolbar Add entry
    await selectTab(page, 'Custom');
    await page.getByRole('button', { name: 'Access denied' }).click();
    const appNewPill = accessory.getByRole('button', {
      name: 'New',
      exact: true,
    });
    await expect(appNewPill).toHaveText('New');
    await expect(
      page
        .getByTestId('pipeline-toolbar')
        .getByRole('button', { name: 'Add entry', exact: true })
    ).toBeVisible();
    await appNewPill.click();

    expect(
      JSON.parse((await page.getByTestId('triggered').textContent()) ?? '[]')
    ).toEqual([
      'company',
      'contact',
      'company',
      'contact',
      'entry:custom-edit',
      'activity:tasks',
      'activity:email',
      'activity:notes',
      'activity:calls',
      'record-section-contact',
      'app-new',
    ]);
  });
});

test.describe('wide touch tablet (1024x768 touch)', () => {
  test.setTimeout(180_000);
  test.use({ viewport: { width: 1024, height: 768 }, hasTouch: true });

  test.beforeEach(async ({ page }) => {
    await openFixture(page);
    expect(await page.evaluate(() => window.innerWidth)).toBe(1024);
  });

  test('keeps the list pill beside Overview while Settings and RecordSection override it', async ({
    page,
  }) => {
    const accessory = page.locator('[data-float-region="accessory"]');

    await selectTab(page, 'People');
    const contactPill = accessory.getByRole('button', {
      name: 'New contact',
      exact: true,
    });
    await expect(contactPill).toHaveText('Contact');

    // Both list and detail panes are active side-by-side: list (-0.75) beats detail fallback (-0.8).
    await page.getByRole('button', { name: 'Detail overview' }).click();
    await expect(contactPill).toBeVisible();

    // Settings (-0.6) beats the visible list pill (-0.75).
    await page.getByRole('button', { name: 'Detail settings' }).click();
    await expectAccessoryEmpty(page);

    // RecordSection (-0.5) beats the visible list pill (-0.75).
    await page.getByRole('button', { name: 'Detail section' }).click();
    await expect(
      accessory.getByRole('button', { name: 'Add contact', exact: true })
    ).toBeVisible();
  });
});

test.describe('desktop (1280x800)', () => {
  test.setTimeout(180_000);
  test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });

  test('keeps desktop toolbar buttons in generic pipelines and Sales activity without floating pills', async ({
    page,
  }) => {
    await openFixture(page);

    await selectTab(page, 'Custom');
    const toolbarAdd = page
      .getByTestId('pipeline-toolbar')
      .getByRole('button', { name: 'Add entry', exact: true });
    await expect(toolbarAdd).toBeVisible();
    await expectAccessoryEmpty(page);
    await toolbarAdd.click();

    await selectTab(page, 'Sales Email');
    const headerCreate = page.getByRole('button', {
      name: 'New email',
      exact: true,
    });
    await expect(headerCreate).toBeVisible();
    await expectAccessoryEmpty(page);
    await headerCreate.click();

    expect(
      JSON.parse((await page.getByTestId('triggered').textContent()) ?? '[]')
    ).toEqual(['entry:custom-edit', 'activity:email']);
  });
});
