import { expect, type Locator, type Page, test } from '@playwright/test';

/** Archive sits at the foot of Record details, in the details panel. */
function archiveAction(page: Page) {
  return page.getByRole('button', { name: /^Archive (person|company)$/ });
}

async function archive(page: Page) {
  const details = page.getByRole('button', {
    name: 'Show details',
    exact: true,
  });
  if (await details.isVisible()) await details.click();
  await archiveAction(page).click();
  // On phones the details are a sheet too; the confirmation is the other one.
  const dialog = page.getByRole('dialog', {
    name: /^(Archive|Restore) (person|company)\?$/,
  });
  await expect(dialog).not.toHaveAttribute('data-transitioning');
  return dialog;
}

/** Closes the details so the record beneath them takes clicks again. */
async function closeDetails(page: Page, isMobile: boolean) {
  if (isMobile) {
    const sheet = page.getByRole('dialog', { name: 'Item details' });
    // Escape from a control in the sheet collapses its sections, which stay
    // collapsed when it opens again; a tap on the scrim above it doesn't.
    const box = await sheet.boundingBox();
    if (!box) throw new Error('The details sheet has no box.');
    await page.touchscreen.tap(box.x + box.width / 2, box.y / 2);
    await expect(sheet).toHaveCount(0);
  } else
    await page
      .getByRole('button', { name: 'Hide details', exact: true })
      .click();
  await expect(
    page.getByRole('region', { name: 'Record details' })
  ).toHaveCount(0);
}

/** Waits for finite motion; a looping skeleton pulse never finishes. */
function settle(page: Page) {
  return page.evaluate(() =>
    Promise.allSettled(
      document
        .getAnimations()
        .filter(
          (motion) => motion.effect?.getComputedTiming().endTime !== Infinity
        )
        .map((motion) => motion.finished)
    )
  );
}

/** Opens the information panel and waits for it to stop moving. */
async function openDetails(page: Page, kind: string, query = '') {
  await page.goto(`/?kind=${kind}${query}`);
  await page.getByRole('button', { name: 'Show details', exact: true }).click();
  await expect(
    page.getByRole('region', { name: 'Record details' })
  ).toBeVisible();
  await settle(page);
}

/** Where a block's text starts, inside any padding of its own. */
function textStart(locator: Locator) {
  return locator.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    return range.getBoundingClientRect().x;
  });
}
test.beforeEach(async ({ page }) => {
  await page.route('https://**', (route) => route.abort());
  await page.routeWebSocket('**', (socket) => socket.close());
});

test('archive, cancel, rejected save, retry and direct person restore', async ({
  page,
  isMobile,
}, info) => {
  await page.goto('/');
  await expect(page.getByRole('textbox', { name: 'Contact name' })).toHaveValue(
    'Example person'
  );
  await page.screenshot({ path: info.outputPath('visible.png') });
  const dialog = await archive(page);
  await expect(dialog).toContainText('record and its history are kept');
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  expect(await page.evaluate(() => window.archiveFixture.writes())).toBe(0);
  await expect(dialog).toHaveCount(0);
  await expect(archiveAction(page)).toBeFocused();
  await page.evaluate(() => window.archiveFixture.failNext());
  await archive(page);
  await dialog.getByRole('button', { name: 'Archive', exact: true }).click();
  await expect(dialog.getByRole('alert')).toContainText('Could not save');
  expect(
    await page.evaluate(
      () => window.archiveFixture.snapshot().contacts[0].hidden
    )
  ).toBe(false);
  await dialog.getByRole('button', { name: 'Archive', exact: true }).click();
  await expect(
    page.getByRole('button', { name: 'Archived — details' })
  ).toBeVisible();
  await expect(archiveAction(page)).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Restore person', exact: true })
  ).toBeFocused();
  await closeDetails(page, isMobile);
  const restore = page.getByRole('button', { name: 'Restore', exact: true });
  await expect(restore).toBeVisible();
  await page.screenshot({ path: info.outputPath('archived.png') });
  await restore.click();
  await expect(
    page.getByRole('button', { name: 'Archived — details' })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Show details', exact: true }).click();
  await expect(archiveAction(page)).toBeVisible();
  expect(
    await page.evaluate(
      () => window.archiveFixture.snapshot().contacts[0].hidden
    )
  ).toBe(false);
});

test('pending prevents duplicates and company restore confirms the full cascade', async ({
  page,
  isMobile,
}, info) => {
  await page.goto('/?kind=company');
  const dialog = await archive(page);
  await expect(dialog).toContainText('All of its people will also be archived');
  await page.evaluate(() => window.archiveFixture.holdNext());
  await dialog.getByRole('button', { name: 'Archive', exact: true }).click();
  await expect(
    dialog.getByRole('button', { name: 'Archive', exact: true })
  ).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  expect(await page.evaluate(() => window.archiveFixture.writes())).toBe(1);
  await page.evaluate(() => window.archiveFixture.release());
  await expect(dialog).toHaveCount(0);
  await closeDetails(page, isMobile);
  await expect(
    page.getByRole('button', { name: 'Restore', exact: true })
  ).toBeVisible();
  expect(
    await page.evaluate(
      () => window.archiveFixture.snapshot().company.emailSync
    )
  ).toBe(false);
  await page.getByRole('button', { name: 'Restore', exact: true }).click();
  await expect(dialog).toContainText('including people archived individually');
  await expect(dialog).toContainText('Email syncing resumes unless');
  await expect(dialog).not.toHaveAttribute('data-transitioning');
  await expect(
    dialog.getByRole('button', { name: 'Restore', exact: true })
  ).toBeInViewport({ ratio: 1 });
  await page.screenshot({
    path: info.outputPath('company-restore-confirmation.png'),
  });
  await dialog.getByRole('button', { name: 'Restore', exact: true }).click();
  await expect(
    page.getByRole('button', { name: 'Archived — details' })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Show details', exact: true }).click();
  await expect(archiveAction(page)).toBeVisible();
  const saved = await page.evaluate(() => window.archiveFixture.snapshot());
  expect(saved.company.emailSync).toBe(true);
  expect(saved.contacts.map((contact) => contact.hidden)).toEqual([
    false,
    false,
  ]);
});

test('chip explanation has its own keyboard and touch lifecycle with narrow layout', async ({
  page,
  isMobile,
}, info) => {
  await page.goto('/?archived');
  const chip = page.getByRole('button', { name: 'Archived — details' });
  const restore = page.getByRole('button', { name: 'Restore', exact: true });
  if (isMobile) {
    for (const width of [390, 320]) {
      await page.setViewportSize({ width, height: 844 });
      await expect(restore).toBeInViewport({ ratio: 1 });
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth
        )
      ).toBe(true);
      await page.screenshot({ path: info.outputPath(`archived-${width}.png`) });
    }
    await chip.click();
    await expect(page.getByRole('dialog')).toContainText(
      'Excluded from visible People'
    );
    await expect(page.getByRole('dialog')).not.toHaveAttribute(
      'data-transitioning'
    );
  } else {
    await chip.focus();
    await expect(page.getByRole('tooltip')).toContainText(
      'Excluded from visible People'
    );
  }
  await page.keyboard.press('Escape');
  await expect(page.getByRole(isMobile ? 'dialog' : 'tooltip')).toHaveCount(0);
  await restore.focus();
  await expect(page.getByRole('tooltip')).toHaveCount(0);
  await page.evaluate(() => window.archiveFixture.setRole('member'));
  await expect(restore).toBeDisabled();
});

test('compact record controls keep separate full-height touch targets', async ({
  page,
  isMobile,
}) => {
  for (const width of isMobile ? [390, 320, 820] : [1280]) {
    await page.setViewportSize({ width, height: 844 });
    for (const kind of ['contact', 'company']) {
      const companyName = width === 320 ? 'I' : 'Example company';
      await page.goto(
        `/?kind=${kind}&archived&companyName=${encodeURIComponent(companyName)}${kind === 'company' ? '&companyArchived' : ''}`
      );
      const chip = page.getByRole('button', { name: 'Archived — details' });
      const restore = page.getByRole('button', {
        name: 'Restore',
        exact: true,
      });
      await expect(restore).toBeVisible();
      const controls = [chip, restore];
      // The company pill's name opens the company.
      const companyNavigation = page.getByRole('button', {
        name: `Open ${companyName}`,
        exact: true,
      });
      if (kind === 'contact') controls.push(companyNavigation);

      for (const control of controls) {
        const bounds = (await control.boundingBox())!;
        await expect(control).toHaveCSS('font-size', '12px');
        // The company pill is a button group, whose segments take its own
        // 36px touch height; the other controls keep a 24px face.
        if (isMobile && control === companyNavigation) {
          expect(bounds.height).toBeGreaterThanOrEqual(36);
          expect(bounds.width).toBeGreaterThanOrEqual(44);
          continue;
        }
        expect(bounds.height).toBe(24);
        if (!isMobile) continue;
        expect(bounds.width).toBeGreaterThanOrEqual(44);
        // The visible face is compact; the reserved margin and transparent
        // extension must still deliver taps across a separate 44px target.
        for (const y of [bounds.y - 9.5, bounds.y + bounds.height + 9.5]) {
          expect(
            await control.evaluate(
              (element, point) =>
                document
                  .elementFromPoint(point.x, point.y)
                  ?.closest('button') === element,
              { x: bounds.x + bounds.width / 2, y }
            )
          ).toBe(true);
        }
      }
      const chipBounds = (await chip.boundingBox())!;
      const restoreBounds = (await restore.boundingBox())!;
      expect(chipBounds.y).toBe(restoreBounds.y);
      expect(chipBounds.x + chipBounds.width).toBeLessThan(restoreBounds.x);

      if (isMobile) {
        await page.touchscreen.tap(
          chipBounds.x + chipBounds.width / 2,
          chipBounds.y - 9
        );
        await expect(page.getByRole('dialog')).toContainText('Excluded from');
        expect(await page.evaluate(() => window.archiveFixture.writes())).toBe(
          0
        );
        await page.keyboard.press('Escape');
        await expect(page.getByRole('dialog')).toHaveCount(0);
        await page.touchscreen.tap(
          restoreBounds.x + restoreBounds.width / 2,
          restoreBounds.y + restoreBounds.height + 9
        );
      } else {
        await restore.focus();
        await expect(restore).toBeFocused();
        await page.keyboard.press('Enter');
      }
      if (kind === 'company') {
        const dialog = page.getByRole('dialog');
        await expect(dialog).toContainText(
          'including people archived individually'
        );
        await expect(dialog).not.toHaveAttribute('data-transitioning');
        await dialog
          .getByRole('button', { name: 'Cancel', exact: true })
          .click();
        await expect(dialog).toHaveCount(0);
        await expect(restore).toBeFocused();
      } else {
        await expect(
          page.getByRole('button', { name: 'Archived — details' })
        ).toHaveCount(0);
        const company = companyNavigation;
        const bounds = (await company.boundingBox())!;
        // The company pill's segments take its full 36px touch height, with
        // no extension beyond it.
        if (isMobile)
          await page.touchscreen.tap(
            bounds.x + bounds.width / 2,
            bounds.y + bounds.height / 2
          );
        else await company.click();
        await expect(
          page.getByRole('textbox', { name: 'Company name' })
        ).toBeVisible();
      }
    }
  }
});

test('restoring a person whose company is archived routes to company confirmation', async ({
  page,
}) => {
  await page.goto('/?companyArchived&legacyParent');
  await page.getByRole('button', { name: 'Restore', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Restore the company first');
  expect(await page.evaluate(() => window.archiveFixture.writes())).toBe(0);
  await dialog.getByRole('button', { name: 'Open company' }).click();
  await expect(
    page.getByRole('textbox', { name: 'Company name' })
  ).toBeVisible();
});

test('Team Visible and Archived are exclusive and preserve scoped search', async ({
  page,
}, info) => {
  await page.goto('/?kind=company&team');
  await expect(
    page.getByRole('button', { name: /Example person/ })
  ).toBeVisible();
  await expect(page.getByRole('button', { name: /Second person/ })).toHaveCount(
    0
  );
  const search = page.getByRole('searchbox');
  await search.fill('person');
  const filter = page.getByRole('button', { name: 'Visibility' });
  await filter.click();
  await expect(
    page.getByRole('menuitemradio', { name: 'Visible', exact: true })
  ).toHaveAttribute('aria-checked', 'true');
  await page
    .getByRole('menuitemradio', { name: 'Archived', exact: true })
    .click();
  await page.keyboard.press('Escape');
  await expect(
    page.getByRole('button', { name: /Second person/ })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: /Example person/ })
  ).toHaveCount(0);
  await expect(search).toHaveValue('person');
  await page.screenshot({ path: info.outputPath('team-archived.png') });
  await page.evaluate(() => window.archiveFixture.setRole('member'));
  await expect(filter).toContainText('Visible');
  await page.goto('/?kind=company&team&companyArchived&legacyParent');
  await expect(
    page.getByRole('heading', { name: 'No contacts yet' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', {
      name: 'Add contact',
      exact: true,
      disabled: false,
    })
  ).toHaveCount(0);
  await filter.click();
  await page
    .getByRole('menuitemradio', { name: 'Archived', exact: true })
    .click();
  await page.keyboard.press('Escape');
  await expect(
    page
      .getByRole('button', { name: /Example person/ })
      .getByText('Archived', { exact: true })
  ).toBeVisible();
});

test('Details lists record details, properties, company sections, then references', async ({
  page,
}) => {
  for (const kind of ['contact', 'company']) {
    await openDetails(page, kind);
    const titles = [
      'Record details',
      'Properties',
      ...(kind === 'company' ? ['Email sharing'] : []),
      'References',
    ];
    const tops: number[] = [];
    for (const title of titles) {
      const heading = page.getByRole('button', { name: title, exact: true });
      await expect(heading).toBeVisible();
      tops.push((await heading.boundingBox())!.y);
    }
    expect(tops).toEqual([...tops].sort((a, b) => a - b));
  }
});

test('Details rows and the references empty state use the panel type scale', async ({
  page,
}) => {
  const style = (locator: Locator) =>
    locator.evaluate((element) => {
      const computed = getComputedStyle(element);
      return { fontSize: computed.fontSize, color: computed.color };
    });
  for (const kind of ['contact', 'company']) {
    await openDetails(page, kind);
    const details = page.getByRole('region', { name: 'Record details' });
    const properties = page.getByRole('region', { name: 'Properties' });
    const propertyLabel = properties.getByText('Phone', { exact: true });
    const propertyValue = properties.getByText('+1 555 0100', { exact: true });
    await expect(propertyLabel).toBeVisible();
    const labelStyle = await style(propertyLabel);
    const labelX = (await propertyLabel.boundingBox())!.x;
    expect(labelStyle.fontSize).toBe(
      (
        await style(
          page.getByRole('button', { name: 'Record details', exact: true })
        )
      ).fontSize
    );
    const labels =
      kind === 'company' ? ['Name', 'Website'] : ['Name', 'Email', 'Company'];
    for (const label of labels) {
      const cell = details.getByText(label, { exact: true });
      expect(await style(cell)).toEqual(labelStyle);
      expect(Math.abs((await cell.boundingBox())!.x - labelX)).toBeLessThan(2);
    }
    const name = details.getByText(
      kind === 'company' ? 'Example company' : 'Example person',
      { exact: true }
    );
    expect(await style(name)).toEqual(await style(propertyValue));
    const empty = page.getByText(`Nothing references this ${kind} yet.`, {
      exact: true,
    });
    const references = page.getByRole('button', {
      name: 'References',
      exact: true,
    });
    if ((await references.getAttribute('aria-expanded')) !== 'true')
      await references.click();
    await expect(empty).toBeVisible();
    await settle(page);
    expect(await style(empty)).toEqual(labelStyle);
    expect(
      Math.abs((await textStart(empty)) - (await textStart(propertyLabel)))
    ).toBeLessThan(2);
  }
});

test('References rows use the panel type scale, text edge and row height', async ({
  page,
}) => {
  const style = (locator: Locator) =>
    locator.evaluate((element) => {
      const computed = getComputedStyle(element);
      return { fontSize: computed.fontSize, fontWeight: computed.fontWeight };
    });
  for (const kind of ['contact', 'company']) {
    await openDetails(page, kind, '&refs');
    const references = page.getByRole('button', {
      name: 'References',
      exact: true,
    });
    if ((await references.getAttribute('aria-expanded')) !== 'true')
      await references.click();
    const region = page.getByRole('region', { name: 'References' });
    const row = region.getByRole('button', { name: 'Kickoff notes' });
    await expect(row).toBeVisible();
    await settle(page);
    const propertyLabel = page
      .getByRole('region', { name: 'Properties' })
      .getByText('Phone', { exact: true });
    const title = row.getByText('Kickoff notes', { exact: true });
    expect(await style(title)).toEqual(await style(propertyLabel));
    expect(
      Math.abs((await textStart(row)) - (await textStart(propertyLabel)))
    ).toBeLessThan(2);
    const height = (await row.boundingBox())!.height;
    expect(height).toBeGreaterThanOrEqual(28);
    expect(height).toBeLessThanOrEqual(32);
  }
});

/** Picks a record tab by its label, from the section drawer on phones. */
async function showSection(page: Page, name: string) {
  const drawer = page.getByRole('button', { name: /^View: / });
  if (await drawer.isVisible()) {
    await drawer.click();
    await page.getByRole('radio', { name, exact: true }).click();
    return;
  }
  await page
    .getByRole('radiogroup', { name: 'Switch view' })
    .getByText(name, { exact: true })
    .click();
}

test('an archived person says why their emails are hidden', async ({
  page,
}, info) => {
  await page.goto('/?archived');
  const recent = page.getByRole('region', { name: 'Recent emails' });
  await expect(recent).toContainText('Hidden while this person is archived.');
  await expect(recent).not.toContainText("Couldn't load this list.");
  await page.screenshot({ path: info.outputPath('archived-emails.png') });
  await showSection(page, 'Emails');
  await expect(
    page.getByText('Emails are hidden while this person is archived.')
  ).toBeVisible();
  expect(await page.evaluate(() => window.archiveFixture.emailReads())).toBe(0);
});

test('a restored person shows their emails without a reload', async ({
  page,
}, info) => {
  await page.goto('/?archived');
  const recent = page.getByRole('region', { name: 'Recent emails' });
  await expect(
    page.getByRole('button', { name: 'Archived — details' })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Restore', exact: true }).click();
  await expect(
    recent.getByRole('button', { name: /Thread with person1@example\.com/ })
  ).toBeVisible();
  await expect(recent).not.toContainText('Hidden while');
  await page.screenshot({ path: info.outputPath('restored-emails.png') });
  await showSection(page, 'Emails');
  await expect(
    page.getByRole('button', { name: /Thread with person1@example\.com/ })
  ).toBeVisible();
});

test('an archived company says why its emails are hidden', async ({ page }) => {
  await page.goto('/?kind=company&companyArchived');
  await expect(
    page.getByRole('region', { name: 'Recent emails' })
  ).toContainText('Hidden while this company is archived.');
  await showSection(page, 'Emails');
  await expect(
    page.getByText('Emails are hidden while this company is archived.')
  ).toBeVisible();
  expect(await page.evaluate(() => window.archiveFixture.emailReads())).toBe(0);
});

test('a person whose company has email sync off says so instead of an error', async ({
  page,
}) => {
  await page.goto('/?syncOff');
  await expect(
    page.getByRole('button', { name: 'Show details', exact: true })
  ).toBeVisible();
  await expect(page.getByText("Couldn't load this list.")).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Recent emails' })).toHaveCount(
    0
  );
  await showSection(page, 'Emails');
  await expect(
    page.getByText("Email sync is disabled for this person's company.")
  ).toBeVisible();
  await expect(page.getByText("Couldn't load this list.")).toHaveCount(0);
  expect(await page.evaluate(() => window.archiveFixture.emailReads())).toBe(0);
});

test('a person read without its company summary follows the company read', async ({
  page,
}) => {
  await page.goto('/?companyArchived&legacyParent');
  await expect(
    page.getByRole('region', { name: 'Recent emails' })
  ).toContainText('Hidden while this person is archived.');
  expect(await page.evaluate(() => window.archiveFixture.emailReads())).toBe(0);
});

test('archiving a person in place stops showing the emails Recent emails held', async ({
  page,
}) => {
  await page.goto('/');
  const recent = page.getByRole('region', { name: 'Recent emails' });
  await expect(
    recent.getByRole('button', { name: /Thread with person1@example\.com/ })
  ).toBeVisible();
  await expect(recent.getByRole('button', { name: 'View all' })).toBeVisible();
  const dialog = await archive(page);
  await dialog.getByRole('button', { name: 'Archive', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await expect(recent).toContainText('Hidden while this person is archived.');
  await expect(recent.getByRole('button', { name: /Thread with/ })).toHaveCount(
    0
  );
  await expect(recent.getByRole('button', { name: 'View all' })).toHaveCount(0);
});

test('archiving a person with Emails open says the emails are hidden', async ({
  page,
}) => {
  await page.goto('/');
  await showSection(page, 'Emails');
  await expect(
    page.getByRole('button', { name: /Thread with person1@example\.com/ })
  ).toBeVisible();
  const dialog = await archive(page);
  await dialog.getByRole('button', { name: 'Archive', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await expect(
    page.getByText('Emails are hidden while this person is archived.')
  ).toBeVisible();
  await expect(page.getByRole('button', { name: /Thread with/ })).toHaveCount(
    0
  );
});

test('archiving a person while searching their emails says the emails are hidden', async ({
  page,
}) => {
  await page.goto('/');
  await showSection(page, 'Emails');
  await page.getByRole('searchbox', { name: 'Search emails' }).fill('person1');
  await expect(
    page.getByRole('button', { name: /Thread with person1@example\.com/ })
  ).toBeVisible();
  const dialog = await archive(page);
  await dialog.getByRole('button', { name: 'Archive', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await expect(
    page.getByText('Emails are hidden while this person is archived.')
  ).toBeVisible();
  await expect(page.getByText('No matching items')).toHaveCount(0);
});

/** The open section's control: its tab, or on a phone the section picker. */
function openSection(page: Page, name: string, isMobile: boolean) {
  return isMobile
    ? page.getByRole('button', { name: `View: ${name}`, exact: true })
    : page
        .getByRole('radiogroup', { name: 'Switch view' })
        .getByRole('radio', { name, exact: true });
}

test('restoring a person by keyboard with the details closed keeps focus on the record', async ({
  page,
  isMobile,
}) => {
  await page.goto('/?archived');
  await page
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  await expect(
    page.getByRole('button', { name: 'Archived — details' })
  ).toHaveCount(0);
  await expect(openSection(page, 'Overview', isMobile)).toBeFocused();
});

test('restoring a company by keyboard with the details closed keeps focus on the record', async ({
  page,
  isMobile,
}) => {
  await page.goto('/?kind=company&companyArchived');
  await page
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Restore company?' });
  await expect(dialog).not.toHaveAttribute('data-transitioning');
  await dialog
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Archived — details' })
  ).toHaveCount(0);
  await expect(openSection(page, 'Overview', isMobile)).toBeFocused();
});

for (const kind of ['contact', 'company'] as const) {
  test(`archiving a ${kind} by keyboard with Emails open keeps focus on the record`, async ({
    page,
    isMobile,
  }) => {
    const noun = kind === 'company' ? 'company' : 'person';
    await page.goto(kind === 'company' ? '/?kind=company' : '/');
    await showSection(page, 'Emails');
    const dialog = await archive(page);
    await page.evaluate(() => window.archiveFixture.holdRefresh());
    await dialog
      .getByRole('button', { name: 'Archive', exact: true })
      .press('Enter');
    await expect(dialog).toHaveCount(0);
    await expect(
      page.getByText(`Emails are hidden while this ${noun} is archived.`)
    ).toBeVisible();
    // Archive turns into Restore in place, desktop panel or phone sheet, and
    // can be pressed while the lists refresh.
    const restore = page.getByRole('button', {
      name: `Restore ${noun}`,
      exact: true,
    });
    await expect(restore).toBeEnabled();
    await expect(restore).toBeFocused();
    await page.evaluate(() => window.archiveFixture.release());
    await expect(restore).toBeFocused();
    if (isMobile)
      await expect(
        page.getByRole('dialog', { name: 'Item details' })
      ).toBeVisible();
  });

  test(`an archived ${kind} restores from Record details on Emails`, async ({
    page,
  }) => {
    const noun = kind === 'company' ? 'company' : 'person';
    await page.goto(
      kind === 'company' ? '/?kind=company&companyArchived' : '/?archived'
    );
    await showSection(page, 'Emails');
    await expect(
      page.getByText(`Emails are hidden while this ${noun} is archived.`)
    ).toBeVisible();
    await page
      .getByRole('button', { name: 'Show details', exact: true })
      .click();
    await page.evaluate(() => window.archiveFixture.holdRefresh());
    await page
      .getByRole('button', { name: `Restore ${noun}`, exact: true })
      .press('Enter');
    if (kind === 'company') {
      const dialog = page.getByRole('dialog', { name: 'Restore company?' });
      await expect(dialog).not.toHaveAttribute('data-transitioning');
      await dialog
        .getByRole('button', { name: 'Restore', exact: true })
        .press('Enter');
      await expect(dialog).toHaveCount(0);
    }
    await expect(
      page.getByText(`Emails are hidden while this ${noun} is archived.`)
    ).toHaveCount(0);
    const archived = page.getByRole('button', {
      name: `Archive ${noun}`,
      exact: true,
    });
    await expect(archived).toBeEnabled();
    await expect(archived).toBeFocused();
    await page.evaluate(() => window.archiveFixture.release());
    await expect(archived).toBeFocused();
    const saved = await page.evaluate(() => window.archiveFixture.snapshot());
    expect(
      kind === 'company' ? saved.company.hidden : saved.contacts[0].hidden
    ).toBe(false);
  });
}

test('a person archived from Record details can be restored while the lists refresh', async ({
  page,
}) => {
  await page.goto('/');
  await showSection(page, 'Emails');
  const dialog = await archive(page);
  await page.evaluate(() => window.archiveFixture.holdRefresh());
  await dialog
    .getByRole('button', { name: 'Archive', exact: true })
    .press('Enter');
  await expect(dialog).toHaveCount(0);
  const restore = page.getByRole('button', {
    name: 'Restore person',
    exact: true,
  });
  await expect(restore).toBeFocused();
  await restore.press('Enter');
  const archived = page.getByRole('button', {
    name: 'Archive person',
    exact: true,
  });
  await expect(archived).toBeFocused();
  await page.evaluate(() => window.archiveFixture.release());
  await expect(archived).toBeEnabled();
  const saved = await page.evaluate(() => window.archiveFixture.snapshot());
  expect(saved.contacts[0].hidden).toBe(false);
  await expect(archived).toBeFocused();
  // The control confirms both presses; neither raised a notice.
  expect(await page.evaluate(() => window.archiveFixture.said())).toEqual([]);
});

test('a person archived with their company sends Restore in Record details to the company', async ({
  page,
}) => {
  await page.goto('/?companyArchived');
  await page.getByRole('button', { name: 'Show details', exact: true }).click();
  await page
    .getByRole('button', { name: 'Restore person', exact: true })
    .click();
  const dialog = page.getByRole('dialog', {
    name: 'Restore the company first',
  });
  await expect(dialog).toBeVisible();
  await expect(
    dialog.getByRole('button', { name: 'Open company', exact: true })
  ).toBeVisible();
  expect(await page.evaluate(() => window.archiveFixture.writes())).toBe(0);
});

test('the phone section picker moves with the arrow keys and has one Tab stop', async ({
  page,
  isMobile,
}) => {
  test.skip(!isMobile, 'Desktop shows the sections as tabs.');
  await page.goto('/');
  const drawer = page.getByRole('dialog', { name: 'Switch view' });
  const sections = drawer.getByRole('radiogroup', { name: 'Switch view' });
  const open = async (picker: Locator) => {
    await picker.press('Enter');
    await expect(drawer).not.toHaveAttribute('data-transitioning');
    await expect(drawer).toBeFocused();
  };
  await open(page.getByRole('button', { name: 'View: Overview' }));
  const radio = (name: string) =>
    sections.getByRole('radio', { name, exact: true });
  await page.keyboard.press('Tab');
  await expect(radio('Overview')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(radio('Emails')).toBeFocused();
  await expect(radio('Overview')).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('End');
  await expect(radio('Calls')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(radio('Overview')).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(radio('Calls')).toBeFocused();
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowRight');
  await expect(radio('Emails')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(drawer).toHaveCount(0);
  const emails = page.getByRole('button', { name: 'View: Emails' });
  await expect(emails).toBeFocused();
  await open(emails);
  await page.keyboard.press('Tab');
  await expect(radio('Emails')).toBeFocused();
  // The drawer keeps focus, and the group is its only stop.
  await page.keyboard.press('Tab');
  await expect(radio('Emails')).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(radio('Emails')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(radio('Files')).toBeFocused();
  // Tab stays on a section the arrows reached, without choosing it, rather
  // than leaving the drawer.
  await page.keyboard.press('Tab');
  await expect(radio('Files')).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(radio('Files')).toBeFocused();
  await expect(radio('Emails')).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Space');
  await expect(drawer).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'View: Files' })).toBeFocused();
});

test('restoring a person by keyboard with the details open focuses Archive', async ({
  page,
  isMobile,
}) => {
  test.skip(isMobile, 'On a phone the details are a sheet over Restore.');
  await page.goto('/?archived');
  await page.getByRole('button', { name: 'Show details', exact: true }).click();
  await expect(
    page.getByRole('region', { name: 'Record details' })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  await expect(archiveAction(page)).toBeFocused();
});

test('restoring a person by keyboard keeps focus in its own split', async ({
  page,
  isMobile,
}) => {
  await page.goto('/?archived&otherSplit');
  const other = page.getByRole('region', { name: 'Other split' });
  await page
    .locator('[data-split-id="fixture"]')
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  await expect(
    other.getByRole('button', { name: 'Archive person' })
  ).toBeVisible();
  await expect(openSection(page, 'Overview', isMobile)).toBeFocused();
});

test('archiving a person from Record details keeps focus in its own split', async ({
  page,
  isMobile,
}) => {
  await page.goto('/?otherSplit');
  const split = page.locator('[data-split-id="fixture"]');
  const other = page.getByRole('region', { name: 'Other split' });
  await split
    .getByRole('button', { name: 'Show details', exact: true })
    .click();
  const details = isMobile
    ? page.getByRole('dialog', { name: 'Item details' })
    : split;
  await details
    .getByRole('button', { name: 'Archive person', exact: true })
    .press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Archive person?' });
  await expect(dialog).not.toHaveAttribute('data-transitioning');
  await dialog
    .getByRole('button', { name: 'Archive', exact: true })
    .press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(
    other.getByRole('button', { name: 'Restore person', exact: true })
  ).toBeVisible();
  await expect(
    details.getByRole('button', { name: 'Restore person', exact: true })
  ).toBeFocused();
});

test('moving on while a person restore saves keeps focus where it went', async ({
  page,
}) => {
  await page.goto('/?archived');
  await page.evaluate(() => window.archiveFixture.holdNext());
  await page
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  const share = page.getByRole('button', { name: 'Share', exact: true });
  await share.focus();
  await page.evaluate(() => window.archiveFixture.release());
  await expect(
    page.getByRole('button', { name: 'Archived — details' })
  ).toHaveCount(0);
  await expect(share).toBeFocused();
});

test('a failed person restore puts focus back on Restore', async ({ page }) => {
  await page.goto('/?archived');
  await page.evaluate(() => window.archiveFixture.failNext());
  const restore = page.getByRole('button', { name: 'Restore', exact: true });
  await restore.press('Enter');
  await expect(page.getByText('Could not restore. Try again.')).toBeVisible();
  await expect(restore).toBeFocused();
});

test('company restore by keyboard reloads email eligibility without a page reload', async ({
  page,
}, info) => {
  await page.goto('/?kind=company&companyArchived');
  await page
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Restore company?' });
  await expect(dialog).not.toHaveAttribute('data-transitioning');
  await dialog
    .getByRole('button', { name: 'Restore', exact: true })
    .press('Enter');
  await expect(dialog).toHaveCount(0);
  const recent = page.getByRole('region', { name: 'Recent emails' });
  await expect(
    recent.getByRole('button', { name: /Thread with/ }).first()
  ).toBeVisible();
  await page.screenshot({
    path: info.outputPath('restored-company-recent-emails.png'),
  });
  await showSection(page, 'Emails');
  await expect(
    page.getByRole('button', { name: /Thread with/ }).first()
  ).toBeVisible();
  await page.screenshot({
    path: info.outputPath('restored-company-emails.png'),
  });
});
