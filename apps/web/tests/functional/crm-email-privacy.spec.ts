import { expect, type Page, test } from '@playwright/test';
import { routeFlagPig } from '../flagpig-fake';

const fixture = '/tests/functional/crm-email-privacy/index.html';

test.beforeEach(async ({ page }) => {
  // Selective contribution on, every other flag off.
  await routeFlagPig(
    page,
    { 'enable-crm-selective-email-contribution': true },
    { only: true }
  );
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
});

test('all-mail mode hides Sharing rules on overview and marks All eligible email Current on Change', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all`);

  await expect(
    page.getByText('Primary mailbox · All eligible mail', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Preview counts', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'History', exact: true })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: 'Change email sharing', exact: true })
  ).toBeVisible();
  await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
  await expect(
    page.getByRole('button', { name: 'Review and opt in', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toBeVisible();
});

test('all-mail mode omits History when there is no history', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all&history=0`);

  await expect(
    page.getByText('Primary mailbox · All eligible mail', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'History', exact: true })
  ).toHaveCount(0);
});

test('rules mode shows Sharing rules on overview and marks Selected by rules Current on Change', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules`);

  await expect(
    page.getByText('Primary mailbox · Selected by rules', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Edit JSON', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Preview counts', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'History', exact: true })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Review and opt in', exact: true })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Review and opt in', exact: true })
    .click();
  await expect(
    page.getByRole('heading', { name: 'Share all eligible email', exact: true })
  ).toBeVisible();
});

test('off mode hides Sharing rules on overview and marks Sharing off Current on Change', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=off`);

  await expect(
    page.getByText('Primary mailbox · Sharing off', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toHaveCount(0);

  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Review and opt in', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toBeVisible();
});

test('Blocked domains states the archived-company note once above grouped rows and keeps Open company on each row', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all`);

  const note = page.getByText(
    'Archived companies — restore a company to remove its domain.',
    { exact: true }
  );
  await expect(note).toHaveCount(1);
  await expect(
    page.getByText(
      'Its company is archived. Restore the company first to remove this domain.'
    )
  ).toHaveCount(0);

  const openButtons = page.getByRole('button', {
    name: /^Open the archived company for /,
  });
  await expect(openButtons).toHaveCount(3);
  await expect(
    page.getByRole('button', { name: 'Remove blocked-manual.example.net' })
  ).toBeVisible();

  await page
    .getByRole('button', {
      name: 'Open the archived company for archived-acme.example',
    })
    .click();
  await expect(page.locator('[data-opened-companies]')).toHaveAttribute(
    'data-opened-companies',
    'company-acme:same'
  );
});

test('non-admin members see no archived-company note or Open company actions', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all&admin=0`);

  await expect(
    page.getByText(
      'Archived companies — restore a company to remove its domain.'
    )
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: /^Open the archived company for / })
  ).toHaveCount(0);
  await expect(
    page.getByText('archived-acme.example', { exact: true })
  ).toBeVisible();
});

const measureSettingsPageOverflow = async (page: Page) => {
  const settingsPage = page.locator('[data-settings-page]');
  await expect(settingsPage).toHaveCount(1);
  return settingsPage.evaluate((root) => {
    let maxOverflow = root.scrollWidth - root.clientWidth;
    for (const el of root.querySelectorAll<HTMLElement>('*')) {
      if (el.clientWidth === 0 || el.closest('.sr-only')) continue;
      if (getComputedStyle(el).overflowX === 'visible') continue;
      maxOverflow = Math.max(maxOverflow, el.scrollWidth - el.clientWidth);
    }
    return maxOverflow;
  });
};

test('rule format shows the kind field and invalid rules without kind show a readable message', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules`);

  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: 'Edit sharing rules', exact: true })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Rule format', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: 'Rule format', exact: true })
  ).toBeVisible();
  for (const example of [
    '{"kind": "thread", "thread_id": "<uuid>"}',
    '{"kind": "address", "address": "person@example.com"}',
    '{"kind": "contact", "contact_id": "<uuid>"}',
    '{"kind": "domain", "domain": "example.com"}',
    '{"kind": "company", "company_id": "<uuid>"}',
  ]) {
    await expect(page.getByText(example, { exact: true })).toBeVisible();
  }

  await page
    .getByRole('button', { name: 'Edit sharing rules', exact: true })
    .click();
  const textarea = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  await textarea.fill(
    '{"schema_version": 1, "include": [{"domain": "example.com"}]}'
  );
  await page
    .getByRole('button', { name: 'Save and share', exact: true })
    .click();

  const alert = page.getByRole('alert');
  await expect(alert).toBeVisible();
  await expect(alert).toContainText('kind');
  await expect(alert).not.toContainText('HTTP error!');
  await expect(alert).not.toContainText('422');
});

test('a remount keeps the open rules editor, Rule format, and the unsaved draft', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules&place=1`);
  const remount = () =>
    page
      .getByRole('button', { name: 'Remount settings', exact: true })
      .dispatchEvent('click');
  const editorHeading = page.getByRole('heading', {
    name: 'Edit sharing rules',
    exact: true,
  });
  const rules = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  const draft =
    '{"schema_version": 1, "include": [{"kind": "domain", "domain": "globex.example"}]}';

  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await rules.fill(draft);
  await remount();
  await expect(editorHeading).toBeVisible();
  await expect(rules).toHaveValue(draft);

  await page.getByRole('button', { name: 'Rule format', exact: true }).click();
  await remount();
  await expect(
    page.getByRole('heading', { name: 'Rule format', exact: true })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Edit sharing rules', exact: true })
    .click();
  await expect(rules).toHaveValue(draft);

  await page.getByRole('button', { name: 'CRM', exact: true }).click();
  await remount();
  await expect(
    page.getByRole('heading', { name: 'CRM', exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await expect(rules).toHaveValue(/acme\.example/);
  await expect(rules).not.toHaveValue(draft);
});

/** Opens the rules editor and Macro's instruction row under it. */
async function openRewrite(page: Page) {
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await page.getByRole('button', { name: 'Rewrite', exact: true }).click();
  const instruction = page.getByRole('textbox', {
    name: 'How should Macro change the rules?',
  });
  await expect(instruction).toBeFocused();
  return instruction;
}

test('Rewrite changes the rules in place on Enter, leaves saving to Save and share, and undo takes it back', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules`);
  const rules = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  const instruction = await openRewrite(page);
  const before = await rules.inputValue();

  await instruction.fill('Also share globex.example');
  await instruction.press('Enter');

  await expect(rules).toHaveValue(/"globex\.example"/);
  await expect(rules).toBeFocused();
  await expect(instruction).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Save and share', exact: true })
  ).toBeEnabled();

  await rules.press('ControlOrMeta+z');
  await expect(rules).toHaveValue(before);
});

test('Shift+Enter adds a line and Escape closes the instruction row without touching the rules', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules`);
  const rules = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  const instruction = await openRewrite(page);
  const before = await rules.inputValue();

  await instruction.fill('Stop sharing');
  await instruction.press('Shift+Enter');
  await instruction.pressSequentially('alex');
  await expect(instruction).toHaveValue('Stop sharing\nalex');
  await instruction.press('Escape');

  await expect(instruction).toHaveCount(0);
  await expect(rules).toBeFocused();
  await expect(rules).toHaveValue(before);
  await expect(
    page.getByRole('heading', { name: 'Edit sharing rules', exact: true })
  ).toBeVisible();
});

test('a rewrite the server refuses keeps the rules and says why, with Try again', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules`);
  const rules = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  const instruction = await openRewrite(page);
  const before = await rules.inputValue();

  await instruction.fill('Share everyone at gmail');
  await instruction.press('Enter');

  const alert = page.getByRole('alert');
  await expect(alert).toContainText(
    'domain rules require a company domain, not a public suffix or personal provider'
  );
  await expect(rules).toHaveValue(before);
  await expect(instruction).toHaveValue('Share everyone at gmail');

  await instruction.fill('Share nobody');
  await alert.getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(alert).toContainText('No person in CRM matches “Nobody”.');
  await expect(rules).toHaveValue(before);
});

test('stopping shows Stopping sharing until confirmed and recovers when stopping fails', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all&stop=deferred`);

  await page
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();

  // Even though policy refetched enabled: false during the in-flight refresh,
  // the row must read Stopping sharing… and never Sharing off until confirmed.
  await expect(
    page.getByText('Primary mailbox · Stopping sharing…', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('Primary mailbox · Sharing off', { exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Stopping…', exact: true })
  ).toBeDisabled();
  await expect(
    page.getByRole('button', { name: 'Change', exact: true })
  ).toBeDisabled();

  await page
    .getByRole('button', { name: 'Resolve stop', exact: true })
    .dispatchEvent('click');
  await expect(
    page.getByRole('heading', { name: 'Email sharing stopped', exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('Primary mailbox · Sharing off', { exact: true })
  ).toBeVisible();

  // Failure path: restores the active sharing row and re-enables controls.
  await page.goto(`${fixture}?mode=all&stop=deferred-fail`);
  await page
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();
  await expect(
    page.getByText('Primary mailbox · Stopping sharing…', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('Primary mailbox · Sharing off', { exact: true })
  ).toHaveCount(0);

  await page
    .getByRole('button', { name: 'Reject stop', exact: true })
    .dispatchEvent('click');
  await expect(
    page.getByText('Primary mailbox · All eligible mail', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toBeEnabled();
  await expect(
    page.getByRole('button', { name: 'Change', exact: true })
  ).toBeEnabled();
});

test('stopping hides the last save’s status until the stop settles', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules&stop=deferred-fail`);
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await page
    .getByRole('button', { name: 'Save and share', exact: true })
    .click();
  const saved = page.getByText('Rules saved. Matching email is now shared.', {
    exact: true,
  });
  await expect(saved).toBeVisible();
  await page.getByRole('button', { name: 'CRM', exact: true }).click();

  await page
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();
  await expect(
    page.getByText('Primary mailbox · Stopping sharing…', { exact: true })
  ).toBeVisible();
  await expect(saved).toHaveCount(0);

  await page
    .getByRole('button', { name: 'Reject stop', exact: true })
    .dispatchEvent('click');
  await expect(
    page.getByText('Primary mailbox · Selected by rules', { exact: true })
  ).toBeVisible();
  await expect(saved).toBeVisible();
});

test.describe('phone sheet', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 844 },
  });

  test('phone sheet at 390x844 fits all modes, rule format, stopping state, and blocked domains without horizontal overflow', async ({
    page,
  }) => {
    for (const mode of ['all', 'rules', 'off'] as const) {
      await page.goto(`${fixture}?mode=${mode}&sheet=1`);
      expect(await page.evaluate(() => window.innerWidth)).toBe(390);
      await expect(page.locator('html')).toHaveAttribute(
        'data-touch-device',
        'true'
      );
      await expect(
        page.getByRole('button', { name: 'Change', exact: true })
      ).toBeVisible();
      expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);

      await page.getByRole('button', { name: 'Change', exact: true }).click();
      await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
      expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);
    }

    await page.goto(`${fixture}?mode=rules&sheet=1`);
    await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
    await page
      .getByRole('button', { name: 'Rule format', exact: true })
      .click();
    await expect(
      page.getByText('{"kind": "domain", "domain": "example.com"}', {
        exact: true,
      })
    ).toBeVisible();
    expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);

    await page.goto(`${fixture}?mode=rules&sheet=1`);
    const instruction = await openRewrite(page);
    expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);
    await instruction.fill('Share everyone at gmail');
    await page.getByRole('button', { name: 'Rewrite', exact: true }).click();
    await expect(page.getByRole('alert')).toBeVisible();
    expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);

    await page.goto(`${fixture}?mode=all&sheet=1&stop=deferred`);
    await page
      .getByRole('button', { name: 'Stop sharing my emails', exact: true })
      .click();
    await expect(
      page.getByText('Primary mailbox · Stopping sharing…', { exact: true })
    ).toBeVisible();
    await expect(
      page.getByText('Primary mailbox · Sharing off', { exact: true })
    ).toHaveCount(0);
    expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);
  });
});

/** Waits for every sheet to finish sliding, as a person would. */
const settled = (page: Page) =>
  expect(page.locator('[data-transitioning]')).toHaveCount(0);

for (const [device, viewport] of [
  ['phone', { width: 390, height: 844 }],
  ['tablet', { width: 820, height: 1180 }],
] as const) {
  test.describe(`${device} Show details`, () => {
    test.use({ viewport, hasTouch: true, isMobile: true });

    test(`${device} Escape in Email contribution settings from Show details closes only that dialog`, async ({
      page,
    }) => {
      await page.goto(`${fixture}?mode=all&details=1`);
      await page.getByRole('button', { name: 'Show details' }).tap();
      const details = page.getByRole('dialog', { name: 'Item details' });
      await expect(details).toBeFocused();
      await settled(page);
      const trigger = details.getByRole('button', {
        name: 'Email contribution settings',
      });
      const dialog = page.getByRole('dialog', {
        name: 'Contribute your emails to CRM',
      });
      const title = dialog.getByRole('heading', {
        name: 'Contribute your emails to CRM',
      });

      for (const inField of [false, true]) {
        await trigger.focus();
        await page.keyboard.press('Enter');
        await expect(title).toBeFocused();
        await settled(page);
        if (inField) {
          const field = dialog
            .getByRole('textbox', { name: /^Domain to block for / })
            .first();
          await field.tap();
          await expect(field).toBeFocused();
        }
        await page.keyboard.press('Escape');
        await expect(dialog).toHaveCount(0);
        await expect(trigger).toBeFocused();
        await expect(details).toBeVisible();
      }
    });
  });
}

test('Escape in the removal prompt over Email contribution settings closes only the prompt', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all&section=1&removal=1`);
  const trigger = page.getByRole('button', {
    name: 'Email contribution settings',
  });
  await trigger.click();
  const dialog = page.getByRole('dialog', {
    name: 'Contribute your emails to CRM',
  });
  await dialog
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();
  const prompt = page.getByRole('dialog', { name: /^Also remove the / });
  await expect(prompt).toBeVisible();

  await page.keyboard.press('Escape');
  await expect(prompt).toHaveCount(0);
  await expect(dialog).toBeVisible();

  await dialog
    .getByRole('heading', { name: 'Contribute your emails to CRM' })
    .focus();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(trigger).toBeFocused();
});

const box = async (locator: ReturnType<Page['locator']>) => {
  const rect = await locator.boundingBox();
  expect(rect).not.toBeNull();
  return rect!;
};

const bannerText = (page: Page) =>
  page.getByText('Your emails aren’t contributing to CRM.', { exact: true });
const reviewButton = (page: Page) =>
  page.getByRole('button', { name: 'Review and opt in', exact: true });
const reviewTitle = (page: Page) =>
  page.getByRole('heading', {
    name: 'Contribute your emails to CRM',
    exact: true,
  });

test.describe('opt-in banner on a phone', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 844 },
  });

  for (const [device, statusBar] of [
    ['iPhone with Dynamic Island', 59],
    ['iPhone with a notch', 47],
    ['Android', 24],
    ['mobile web', 0],
  ] as const) {
    test(`${device}: the banner shows in full below the status bar and opens the review`, async ({
      page,
    }) => {
      await page.goto(
        `${fixture}?view=banner&mode=off&touch=1&safeTop=${statusBar}`
      );
      const review = reviewButton(page);
      await expect(review).toBeVisible();

      const text = await box(bannerText(page));
      const button = await box(review);
      expect(text.y).toBeGreaterThanOrEqual(statusBar);
      expect(button.y).toBeGreaterThanOrEqual(statusBar);

      const banner = await box(bannerText(page).locator('..'));
      const bannerBottom = banner.y + banner.height;
      const tabs = await box(page.locator('[data-crm-mobile-tabs]'));
      expect(tabs.y).toBeGreaterThanOrEqual(bannerBottom);
      expect(tabs.y - bannerBottom).toBeLessThanOrEqual(16);
      const row = await box(page.locator('[data-crm-company-row]'));
      expect(row.y).toBeGreaterThanOrEqual(tabs.y + tabs.height);

      await review.tap();
      await expect(reviewTitle(page)).toBeFocused();
      await settled(page);
      await page.keyboard.press('Escape');
      await expect(reviewTitle(page)).toHaveCount(0);
      await expect(review).toBeFocused();
    });
  }

  test('the banner adds no status-bar gap when the app status banner already took it', async ({
    page,
  }) => {
    await page.goto(
      `${fixture}?view=banner&mode=off&touch=1&safeTop=59&statusBanner=1`
    );
    await expect(reviewButton(page)).toBeVisible();
    expect((await box(bannerText(page))).y).toBeLessThan(16);
  });

  test('without the banner the list tabs still clear the status bar', async ({
    page,
  }) => {
    await page.goto(`${fixture}?view=banner&mode=all&touch=1&safeTop=59`);
    await expect(page.locator('[data-crm-mobile-tabs]')).toBeVisible();
    await expect(reviewButton(page)).toHaveCount(0);
    expect(
      (await box(page.locator('[data-crm-mobile-tabs]'))).y
    ).toBeGreaterThanOrEqual(59);
  });
});

const settingsTitle = (page: Page) =>
  page.getByText('Settings', { exact: true });
const closeSettings = (page: Page) =>
  page.getByRole('button', { name: 'Close settings', exact: true });

test.describe('CRM settings header on a phone', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 844 },
  });

  for (const [device, statusBar] of [
    ['iPhone with Dynamic Island', 59],
    ['iPhone with a notch', 47],
    ['Android', 24],
    ['mobile web', 0],
  ] as const) {
    test(`${device}: the header clears the status bar for someone already contributing`, async ({
      page,
    }) => {
      await page.goto(
        `${fixture}?view=settings&mode=all&touch=1&safeTop=${statusBar}`
      );
      await expect(closeSettings(page)).toBeVisible();
      await expect(reviewButton(page)).toHaveCount(0);
      expect((await box(settingsTitle(page))).y).toBeGreaterThanOrEqual(
        statusBar
      );
      const close = await box(closeSettings(page));
      expect(close.y).toBeGreaterThanOrEqual(statusBar);
      expect(close.y - statusBar).toBeLessThanOrEqual(16);
    });

    test(`${device}: under the opt-in banner the header adds no second status-bar gap`, async ({
      page,
    }) => {
      await page.goto(
        `${fixture}?view=settings&mode=off&touch=1&safeTop=${statusBar}`
      );
      await expect(reviewButton(page)).toBeVisible();
      expect((await box(bannerText(page))).y).toBeGreaterThanOrEqual(statusBar);
      const banner = await box(bannerText(page).locator('..'));
      const bannerBottom = banner.y + banner.height;
      const close = await box(closeSettings(page));
      expect(close.y).toBeGreaterThanOrEqual(bannerBottom);
      expect(close.y - bannerBottom).toBeLessThanOrEqual(16);
    });
  }
});

test('desktop opt-in banner stays one compact row and opens the review from the keyboard', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`${fixture}?view=banner&mode=off`);
  const review = reviewButton(page);
  await expect(review).toBeVisible();
  expect((await box(bannerText(page).locator('..'))).height).toBeLessThan(40);

  await review.focus();
  await page.keyboard.press('Enter');
  await expect(reviewTitle(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(reviewTitle(page)).toHaveCount(0);
  await expect(review).toBeFocused();
});
