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
const shareTitle = (page: Page) =>
  page.getByRole('heading', { name: 'Share your email with CRM', exact: true });
const shareAllCard = (page: Page) =>
  page.getByRole('radio', { name: /^Share all mail/ });
const chooseCardLabel = (page: Page) =>
  page.locator('label').filter({ hasText: /^Choose what to share/ });
const shareDialog = (page: Page) =>
  page.getByRole('dialog', { name: 'Share your email with CRM' });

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
      await expect(shareDialog(page)).toBeFocused();
      await settled(page);
      await page.keyboard.press('Escape');
      await expect(shareTitle(page)).toHaveCount(0);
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
  await expect(shareTitle(page)).toBeVisible();
  await expect(shareAllCard(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(shareTitle(page)).toHaveCount(0);
  await expect(review).toBeFocused();
});

const fixtureState = (page: Page) => page.locator('[data-fixture-state]');
const savedRules = async (page: Page) =>
  JSON.parse((await fixtureState(page).getAttribute('data-rules')) ?? 'null');
const shareField = (page: Page) =>
  page.getByRole('textbox', {
    name: 'Search or add a company or person',
    exact: true,
  });

async function openPicker(page: Page, query = '') {
  await page.goto(`${fixture}?view=banner&mode=off${query}`);
  await reviewButton(page).click();
  await chooseCardLabel(page).click();
  await page.getByRole('button', { name: 'Next', exact: true }).click();
  const picker = page.getByRole('dialog', { name: 'Choose what to share' });
  await expect(picker).toBeVisible();
  return picker;
}

test.describe('share flow', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test('Share all mail turns sharing on from step one', async ({ page }) => {
    await page.goto(`${fixture}?view=banner&mode=off`);
    await reviewButton(page).click();
    await expect(shareAllCard(page)).toBeChecked();
    await page
      .getByRole('button', { name: 'Share all mail', exact: true })
      .click();
    await expect(shareTitle(page)).toHaveCount(0);
    await expect(fixtureState(page)).toHaveAttribute('data-mode', 'all');
  });

  test('choosing what to share ticks companies you write back and forth with and saves them as domain rules', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    await expect(shareField(page)).toBeFocused();
    await expect(
      picker.getByRole('checkbox', { name: 'You write back and forth · 2' })
    ).toBeChecked();
    for (const group of [
      'Only they wrote · 1',
      'Only you wrote · 1',
      'Automated and newsletters · 1',
    ]) {
      await expect(
        picker.getByRole('checkbox', { name: group, exact: true })
      ).not.toBeChecked();
    }
    await expect(picker.getByText('news.example', { exact: true })).toHaveCount(
      0
    );
    await expect(
      picker.getByText('2 companies selected', { exact: true })
    ).toBeVisible();

    await picker.getByText('initech.example', { exact: true }).click();
    await expect(
      picker.getByText('3 companies selected', { exact: true })
    ).toBeVisible();
    await picker.getByRole('button', { name: 'Save and share' }).click();

    await expect(picker).toHaveCount(0);
    expect(await savedRules(page)).toEqual({
      schema_version: 1,
      include: [
        { kind: 'domain', domain: 'acme.example' },
        { kind: 'domain', domain: 'globex.example' },
        { kind: 'domain', domain: 'initech.example' },
      ],
    });
    await expect(fixtureState(page)).toHaveAttribute(
      'data-feedback-success',
      'Sharing started / 3 companies will appear in CRM in a few minutes.'
    );
  });

  test('a ticked company covers its people until it is unticked', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    await picker
      .getByRole('button', { name: 'People at acme.example' })
      .click();
    await expect(
      picker.getByText(
        'Everyone at acme.example is included. Untick the company to pick people.'
      )
    ).toBeVisible();
    const priya = picker.getByRole('checkbox', { name: /^Priya Shah/ });
    await expect(priya).toBeChecked();
    await expect(priya).toBeDisabled();

    await picker.getByText('acme.example', { exact: true }).click();
    await expect(priya).toBeEnabled();
    await picker
      .locator('label')
      .filter({ hasText: /^Priya Shah/ })
      .click();
    await expect(
      picker.getByText('1 company and 1 person selected', { exact: true })
    ).toBeVisible();
  });

  test('the field refuses colleagues at the team’s mailbox domains and keeps Save off', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = shareField(page);
    const save = picker.getByRole('button', { name: 'Save and share' });
    for (const [entry, message] of [
      [
        'eu.branch.example',
        'branch.example is a teammate’s domain. Colleagues stay out of CRM.',
      ],
      [
        'lee@eu.branch.example',
        'branch.example is a teammate’s domain. Colleagues stay out of CRM.',
      ],
      [
        'sam@example.com',
        'example.com is your own company. Colleagues stay out of CRM.',
      ],
    ] as const) {
      await field.fill(entry);
      await field.press('Enter');
      await expect(picker.getByRole('alert')).toHaveText(message);
      await expect(field).toHaveValue(entry);
      await expect(save).toBeDisabled();
    }
  });

  test('the field marks what it cannot add, keeps Save off, and adds a company with no mail yet', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = shareField(page);
    const save = picker.getByRole('button', { name: 'Save and share' });

    await field.fill('ana@');
    await expect(field).not.toHaveAttribute('aria-invalid', 'true');
    await expect(picker.getByRole('alert')).toHaveCount(0);
    await field.press('Enter');
    await expect(field).toHaveAttribute('aria-invalid', 'true');
    await expect(picker.getByRole('alert')).toHaveText(
      'Enter a full address, like name@example.com'
    );
    await expect(save).toBeDisabled();
    await field.press('k');
    await expect(picker.getByRole('alert')).toHaveCount(0);
    await expect(save).toBeEnabled();

    for (const [entry, message] of [
      [
        'https://www.example.com/team',
        'example.com is your own company. Colleagues stay out of CRM.',
      ],
      [
        'private.example',
        'You block private.example, so its threads are never shared.',
      ],
      [
        'gmail.com',
        'gmail.com isn’t a company’s domain. Add a person’s address instead.',
      ],
      ['offline.example', 'Couldn’t check that. Try again.'],
      ['busy.example', 'Couldn’t check that. Try again.'],
    ] as const) {
      await field.fill(entry);
      await field.press('Enter');
      await expect(picker.getByRole('alert')).toHaveText(message);
      await expect(field).toHaveValue(entry);
      await expect(save).toBeDisabled();
    }

    await field.fill('harborline.example');
    await expect(
      picker.getByRole('button', { name: /^Add harborline\.example/ })
    ).toBeVisible();
    await field.press('Enter');
    await expect(field).toHaveValue('');
    await expect(
      picker.getByRole('checkbox', { name: 'Added · 1', exact: true })
    ).toBeChecked();
    await expect(
      picker.getByText('3 companies selected', { exact: true })
    ).toBeVisible();
    await expect(save).toBeEnabled();

    await field.fill('half typed');
    await field.press('Escape');
    await expect(field).toHaveValue('');
    await expect(picker).toBeVisible();
    await field.press('Escape');
    await expect(picker).toHaveCount(0);
  });

  test('a pasted list adds each address and leaves the entry it cannot read', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = shareField(page);
    await field.focus();
    await field.evaluate((input) => {
      const data = new DataTransfer();
      data.setData(
        'text/plain',
        'Dana Diaz <dana@delta.example>, bad@, mailto:lee@harbor.example'
      );
      input.dispatchEvent(
        new ClipboardEvent('paste', {
          clipboardData: data,
          bubbles: true,
          cancelable: true,
        })
      );
    });
    await expect(field).toHaveValue('bad@');
    await expect(picker.getByRole('alert')).toHaveText(
      'Enter a full address, like name@example.com'
    );
    await expect(
      picker.getByRole('button', { name: 'Save and share' })
    ).toBeDisabled();
    await field.fill('');
    await expect(
      picker.getByRole('checkbox', { name: 'Added · 2', exact: true })
    ).toHaveJSProperty('indeterminate', true);
    await expect(
      picker.getByText('2 companies and 2 people selected', { exact: true })
    ).toBeVisible();
  });

  test('a paste keeps a quoted name with a comma and what was already typed', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = shareField(page);
    await field.fill('zed@kestrel.example');
    await field.evaluate((input) => {
      const data = new DataTransfer();
      data.setData(
        'text/plain',
        '"Lee, Ana" <ana@harbor.example>; lee@harbor.example'
      );
      input.dispatchEvent(
        new ClipboardEvent('paste', {
          clipboardData: data,
          bubbles: true,
          cancelable: true,
        })
      );
    });
    await expect(field).toHaveValue('');
    await expect(
      picker.getByText('2 companies and 3 people selected', { exact: true })
    ).toBeVisible();
  });

  test('picking a search result while an address is half typed leaves Save on', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = shareField(page);
    await field.fill('ivy@');
    await picker
      .getByRole('button', { name: 'People at initech.example' })
      .click();
    await picker
      .locator('label')
      .filter({ hasText: /^Ivy Ito/ })
      .click();
    await expect(
      picker.getByRole('checkbox', { name: /^Ivy Ito/ })
    ).toBeChecked();
    await expect(picker.getByRole('alert')).toHaveCount(0);
    await expect(
      picker.getByRole('button', { name: 'Save and share' })
    ).toBeEnabled();
  });

  test('mail search finds people at a listed company beyond the ones it shows', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = shareField(page);
    await field.fill('ivy');
    await expect(picker.getByText('More from your mail')).toBeVisible();
    await picker
      .getByRole('button', { name: 'People at initech.example' })
      .click();
    await picker
      .locator('label')
      .filter({ hasText: /^Ivy Ito/ })
      .click();
    await expect(
      picker.getByRole('checkbox', { name: /^Ivy Ito/ })
    ).toBeChecked();
    await field.fill('');
    await expect(
      picker.getByText('2 companies and 1 person selected', { exact: true })
    ).toBeVisible();
    await picker.getByRole('button', { name: 'Save and share' }).click();
    await expect(picker).toHaveCount(0);
    expect((await savedRules(page)).include).toContainEqual({
      kind: 'address',
      address: 'ivy@initech.example',
    });
  });

  test('mail search leaves out colleagues at the team’s own domains', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    await shareField(page).fill('sam');
    await expect(picker.getByText('More from your mail')).toBeVisible();
    await expect(
      picker.getByText('samco.example', { exact: true })
    ).toBeVisible();
    await expect(picker.getByText('example.com', { exact: true })).toHaveCount(
      0
    );
    await expect(
      picker.getByText('eu.branch.example', { exact: true })
    ).toHaveCount(0);
  });

  test('mail search waits for the read that names the colleagues’ domains', async ({
    page,
  }) => {
    const picker = await openPicker(page, '&holdCorrespondents=1');
    await shareField(page).fill('sam');
    await expect(picker.getByText('More from your mail')).toHaveCount(0);
    await expect(picker.getByText('example.com', { exact: true })).toHaveCount(
      0
    );
    await page.getByTestId('finish-correspondents-read').dispatchEvent('click');
    await expect(
      picker.getByText('samco.example', { exact: true })
    ).toBeVisible();
    await expect(picker.getByText('example.com', { exact: true })).toHaveCount(
      0
    );
  });

  test('a save refused because sharing changed offers Reload, which starts the picker again', async ({
    page,
  }) => {
    const picker = await openPicker(page, '&conflict=1');
    await picker.getByText('initech.example', { exact: true }).click();
    const save = picker.getByRole('button', { name: 'Save and share' });
    await save.click();
    await expect(picker.getByRole('alert')).toContainText(
      'Sharing changed since you opened this'
    );
    await expect(save).toBeDisabled();
    await picker.getByRole('button', { name: 'Reload', exact: true }).click();
    await expect(picker.getByRole('alert')).toHaveCount(0);
    await expect(
      picker.getByText('2 companies selected', { exact: true })
    ).toBeVisible();
    await save.click();
    await expect(picker).toHaveCount(0);
    expect((await savedRules(page)).include).toHaveLength(2);
  });

  test('search lists matches in your list and people from your mail', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = shareField(page);
    await field.fill('priya');
    await expect(picker.getByText('In your list')).toBeVisible();
    await expect(
      picker.getByText('acme.example', { exact: true })
    ).toBeVisible();
    await expect(
      picker.getByText('globex.example', { exact: true })
    ).toHaveCount(0);

    await field.fill('dana');
    await expect(picker.getByText('More from your mail')).toBeVisible();
    await picker.getByText('delta.example', { exact: true }).click();
    await field.fill('');
    await expect(
      picker.getByRole('checkbox', { name: /^delta\.example/ })
    ).toBeChecked();
    await expect(
      picker.getByText('3 companies selected', { exact: true })
    ).toBeVisible();
  });

  test('a failed read offers Try again and a long list shows 30 rows at a time', async ({
    page,
  }) => {
    let picker = await openPicker(page, '&correspondents=error');
    await expect(
      picker.getByText('Couldn’t read your recent mail.')
    ).toBeVisible();
    await expect(
      picker.getByRole('button', { name: 'Save and share' })
    ).toBeDisabled();
    await picker.getByRole('button', { name: 'Try again' }).click();
    await expect(
      picker.getByText('2 companies selected', { exact: true })
    ).toBeVisible();

    picker = await openPicker(page, '&correspondents=many');
    const rows = picker.getByRole('checkbox', { name: /^firm\d+\.example/ });
    await expect(rows).toHaveCount(30);
    await picker.getByRole('button', { name: 'Show 15 more' }).click();
    await expect(rows).toHaveCount(45);
  });

  test('a refused entry is not offered to add, and says why as it is typed', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = picker.getByRole('textbox', {
      name: 'Search or add a company or person',
    });
    await field.fill('sam@example.com');
    await expect(picker.getByRole('alert')).toHaveText(
      'example.com is your own company. Colleagues stay out of CRM.'
    );
    await expect(
      picker.getByRole('button', { name: /^Add sam@example\.com/ })
    ).toHaveCount(0);
    await expect(
      picker.getByRole('button', { name: 'Save and share', exact: true })
    ).toBeDisabled();

    await field.fill('sam@acme-new.example');
    await expect(picker.getByRole('alert')).toHaveCount(0);
    await expect(
      picker.getByRole('button', { name: /^Add sam@acme-new\.example/ })
    ).toBeVisible();

    await field.fill('gmail.com');
    await expect(
      picker.getByRole('button', { name: /^Add gmail\.com/ })
    ).toBeVisible();
    await expect(picker.getByRole('alert')).toHaveCount(0);
  });

  test('typing past a refused domain to a longer one does not flash the refusal', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    const field = picker.getByRole('textbox', {
      name: 'Search or add a company or person',
    });
    await page.evaluate(() => {
      const seen = { alert: false };
      Object.assign(window, { refusalSeen: seen });
      new MutationObserver(() => {
        if (document.querySelector('[role="dialog"] [role="alert"]'))
          seen.alert = true;
      }).observe(document.body, { childList: true, subtree: true });
    });
    await field.pressSequentially('example.com.au', { delay: 20 });
    await expect(
      picker.getByRole('button', { name: /^Add example\.com\.au/ })
    ).toBeVisible();
    await page.waitForTimeout(400);
    expect(
      await page.evaluate(
        () =>
          (window as unknown as { refusalSeen: { alert: boolean } }).refusalSeen
            .alert
      )
    ).toBe(false);
  });

  test('with sharing off, step one starts on Choose what to share and opens the picker on the saved rules', async ({
    page,
  }) => {
    await page.goto(`${fixture}?view=banner&mode=savedOff`);
    await reviewButton(page).click();
    await expect(
      page.getByRole('radio', { name: /^Choose what to share/ })
    ).toBeChecked();
    await expect(shareAllCard(page)).not.toBeChecked();
    await expect(
      page.getByRole('button', { name: 'Share all mail', exact: true })
    ).toHaveCount(0);
    await page.getByRole('button', { name: 'Next', exact: true }).click();
    const picker = page.getByRole('dialog', { name: 'Edit what you share' });
    await expect(
      picker.getByRole('checkbox', { name: /^acme\.example/ })
    ).toBeChecked();
  });

  test('step one waits for the policy, then starts on the saved rules with focus on that option', async ({
    page,
  }) => {
    await page.goto(`${fixture}?view=banner&mode=savedOff&holdPolicy=1`);
    await reviewButton(page).click();
    await expect(shareTitle(page)).toBeVisible();
    await expect(page.getByRole('radio')).toHaveCount(0);
    await page.getByTestId('finish-policy-read').dispatchEvent('click');
    const choose = page.getByRole('radio', { name: /^Choose what to share/ });
    await expect(choose).toBeChecked();
    await expect(choose).toBeFocused();
    await expect(
      page.getByRole('button', { name: 'Next', exact: true })
    ).toBeEnabled();
  });

  test('with sharing off and rules saved, Share all mail turns all mail on', async ({
    page,
  }) => {
    await page.goto(`${fixture}?view=banner&mode=savedOff`);
    await reviewButton(page).click();
    await page
      .locator('label')
      .filter({ hasText: /^Share all mail/ })
      .click();
    await page
      .getByRole('button', { name: 'Share all mail', exact: true })
      .click();
    await expect(shareTitle(page)).toHaveCount(0);
    await expect(fixtureState(page)).toHaveAttribute('data-mode', 'all');
    await expect(fixtureState(page)).toHaveAttribute('data-rules', 'null');
    await expect(fixtureState(page)).toHaveAttribute('data-feedback-error', '');
  });

  test('without rule authoring, the share flow says why rules kept by a stop hold sharing off', async ({
    page,
  }) => {
    await page.goto(`${fixture}?view=banner&mode=savedOff&author=0`);
    await reviewButton(page).click();
    await expect(shareTitle(page)).toBeVisible();
    await expect(
      page.getByText(
        'Your saved rules keep sharing off until rule editing is available.',
        { exact: true }
      )
    ).toBeVisible();
  });

  test('without rule authoring, settings offer no Share on a mailbox whose rules a stop kept', async ({
    page,
  }) => {
    const reason =
      'Saved rules keep sharing off until rule editing is available';
    await page.goto(`${fixture}?mode=savedOff&author=0`);
    await expect(page.getByText(reason, { exact: true })).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Share my emails with CRM' })
    ).toHaveCount(0);

    await page.goto(`${fixture}?mode=all&author=0&mailboxes=keptOff`);
    await expect(
      page.getByRole('button', { name: 'Stop sharing second@example.com' })
    ).toBeVisible();
    await expect(page.getByText(reason, { exact: true })).toHaveCount(1);
    await expect(
      page.getByRole('button', { name: 'Share kept@example.com with CRM' })
    ).toHaveCount(0);
  });

  test('Back from the picker keeps focus in the dialog, on the chosen option', async ({
    page,
  }) => {
    const picker = await openPicker(page);
    await picker.getByRole('button', { name: 'Back', exact: true }).click();
    await expect(shareTitle(page)).toBeVisible();
    await expect(
      page.getByRole('radio', { name: /^Choose what to share/ })
    ).toBeFocused();
  });

  test('a first share leaves colleagues unticked, and ticking one says why without holding Save', async ({
    page,
  }) => {
    const picker = await openPicker(
      page,
      '&internal=eu.acme.example,globex.example'
    );
    const acme = picker.getByRole('checkbox', { name: /^acme\.example/ });
    const globex = picker.getByRole('checkbox', { name: /^globex\.example/ });
    await expect(acme).not.toBeChecked();
    await expect(globex).not.toBeChecked();
    await picker.getByText('acme.example', { exact: true }).click();
    await expect(picker.getByRole('alert')).toHaveText(
      'eu.acme.example is a teammate’s domain. Colleagues stay out of CRM.'
    );
    await expect(acme).not.toBeChecked();

    await picker
      .getByRole('button', { name: 'People at globex.example' })
      .click();
    await picker
      .locator('label')
      .filter({ hasText: /^Ana Ruiz/ })
      .click();
    await expect(picker.getByRole('alert')).toHaveText(
      'globex.example is a teammate’s domain. Colleagues stay out of CRM.'
    );
    await expect(
      picker.getByRole('checkbox', { name: /^Ana Ruiz/ })
    ).not.toBeChecked();

    await picker
      .getByRole('button', { name: 'People at acme.example' })
      .click();
    await picker
      .locator('label')
      .filter({ hasText: /^Priya Shah/ })
      .click();
    await expect(picker.getByRole('alert')).toHaveCount(0);
    await expect(
      picker.getByRole('button', { name: 'Save and share' })
    ).toBeEnabled();
  });

  test('a saved rule naming colleagues starts unticked, so saving removes it', async ({
    page,
  }) => {
    await page.goto(`${fixture}?mode=rules&internal=eu.acme.example`);
    await page.getByRole('button', { name: 'Edit', exact: true }).click();
    const picker = page.getByRole('dialog', { name: 'Edit what you share' });
    await expect(
      picker.getByRole('checkbox', { name: /^acme\.example/ })
    ).not.toBeChecked();
    await expect(
      picker.getByText(
        'Stops sharing your threads with them. The company stays in CRM.'
      )
    ).toBeVisible();
    await picker.getByText('acme.example', { exact: true }).click();
    await expect(picker.getByRole('alert')).toHaveText(
      'eu.acme.example is a teammate’s domain. Colleagues stay out of CRM.'
    );
    await picker.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(picker).toHaveCount(0);
    expect(await savedRules(page)).toEqual({
      schema_version: 1,
      include: [{ kind: 'address', address: 'alex@partner.example' }],
    });
  });

  test('with sharing off, Set up rules starts from the saved rules and Save and share turns them on', async ({
    page,
  }) => {
    await page.goto(`${fixture}?mode=savedOff`);
    await page.getByRole('button', { name: 'Change', exact: true }).click();
    await page
      .getByRole('button', { name: 'Set up rules', exact: true })
      .click();

    const picker = page.getByRole('dialog', { name: 'Edit what you share' });
    const acme = picker.getByRole('checkbox', { name: /^acme\.example/ });
    await expect(acme).toBeChecked();
    await expect(
      picker.getByRole('checkbox', { name: /^partner\.example/ })
    ).toHaveJSProperty('indeterminate', true);
    await expect(
      picker.getByRole('button', { name: 'Save and share', exact: true })
    ).toBeEnabled();
    await picker.getByText('acme.example', { exact: true }).click();
    await expect(acme).not.toBeChecked();
    await expect(
      picker.getByText(
        'Stops sharing your threads with them. The company stays in CRM.'
      )
    ).toHaveCount(0);
    await picker.getByText('acme.example', { exact: true }).click();
    await picker
      .getByRole('button', { name: 'Save and share', exact: true })
      .click();

    await expect(picker).toHaveCount(0);
    expect(await savedRules(page)).toEqual({
      schema_version: 1,
      include: [
        { kind: 'domain', domain: 'acme.example' },
        { kind: 'address', address: 'alex@partner.example' },
      ],
    });
    await expect(fixtureState(page)).toHaveAttribute(
      'data-feedback-success',
      'Sharing started / 1 company and 1 person will appear in CRM in a few minutes.'
    );
  });

  test('Settings opens the picker on the saved rules, and unticking one says what stops', async ({
    page,
  }) => {
    await page.goto(`${fixture}?mode=rules`);
    await expect(
      page.getByText(
        'Only these become companies and people in CRM. Threads with them are shared whole.'
      )
    ).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Edit JSON', exact: true })
    ).toBeVisible();
    await page.getByRole('button', { name: 'Edit', exact: true }).click();

    const picker = page.getByRole('dialog', { name: 'Edit what you share' });
    await expect(
      picker.getByRole('checkbox', { name: /^acme\.example/ })
    ).toBeChecked();
    await expect(
      picker.getByRole('checkbox', { name: /^partner\.example/ })
    ).toHaveJSProperty('indeterminate', true);
    const save = picker.getByRole('button', { name: 'Save', exact: true });
    await expect(save).toBeDisabled();

    await picker.getByText('acme.example', { exact: true }).click();
    await expect(
      picker.getByText(
        'Stops sharing your threads with them. The company stays in CRM.'
      )
    ).toBeVisible();
    await save.click();

    await expect(picker).toHaveCount(0);
    expect(await savedRules(page)).toEqual({
      schema_version: 1,
      include: [{ kind: 'address', address: 'alex@partner.example' }],
    });
    await expect(fixtureState(page)).toHaveAttribute(
      'data-feedback-success',
      'Sharing updated'
    );
  });

  test('a save in the rules editor and then one in the picker is not read as a change made elsewhere', async ({
    page,
  }) => {
    await page.goto(`${fixture}?mode=rules`);
    await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
    await page
      .getByRole('textbox', { name: 'Sharing rules JSON' })
      .fill(
        '{"schema_version": 1, "include": [{"kind": "domain", "domain": "acme.example"}]}'
      );
    await page
      .getByRole('button', { name: 'Save and share', exact: true })
      .click();
    await expect
      .poll(async () => (await savedRules(page)).include)
      .toEqual([{ kind: 'domain', domain: 'acme.example' }]);
    await page.getByRole('button', { name: 'CRM', exact: true }).click();

    await page.getByRole('button', { name: 'Edit', exact: true }).click();
    const picker = page.getByRole('dialog', { name: 'Edit what you share' });
    await picker.getByText('globex.example', { exact: true }).click();
    await picker.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(picker).toHaveCount(0);
    expect((await savedRules(page)).include).toHaveLength(2);
    await expect(
      page.getByText('Sharing changed since you opened this')
    ).toHaveCount(0);
  });

  test('Change in Email contribution settings opens the share flow instead of nested settings pages', async ({
    page,
  }) => {
    await page.goto(`${fixture}?mode=all&section=1`);
    await page
      .getByRole('button', { name: 'Email contribution settings' })
      .click();
    const settingsTitle = page.getByRole('heading', {
      name: 'Contribute your emails to CRM',
    });
    await expect(settingsTitle).toBeVisible();
    await page.getByRole('button', { name: 'Change', exact: true }).click();

    await expect(shareDialog(page)).toBeVisible();
    await expect(
      page.getByRole('heading', { name: 'Change email sharing' })
    ).toHaveCount(0);
    await expect(shareAllCard(page)).toBeChecked();
    await expect(
      page.getByRole('button', { name: 'Share all mail', exact: true })
    ).toBeDisabled();

    await page.getByRole('button', { name: 'Cancel', exact: true }).click();
    await expect(settingsTitle).toBeVisible();
    await expect(shareTitle(page)).toHaveCount(0);
  });
});

test.describe('share flow on a phone', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 844 },
  });

  test('the picker fits the screen with its buttons in reach', async ({
    page,
  }) => {
    await page.goto(`${fixture}?view=banner&mode=off&touch=1`);
    await reviewButton(page).tap();
    await chooseCardLabel(page).tap();
    await page.getByRole('button', { name: 'Next', exact: true }).tap();
    const picker = page.getByRole('dialog', { name: 'Choose what to share' });
    await expect(picker).toBeVisible();
    await settled(page);

    const save = picker.getByRole('button', { name: 'Save and share' });
    const saveBox = await box(save);
    expect(saveBox.y + saveBox.height).toBeLessThanOrEqual(844);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth)
    ).toBeLessThanOrEqual(390);

    await picker.getByText('initech.example', { exact: true }).tap();
    await expect(
      picker.getByText('3 companies selected', { exact: true })
    ).toBeVisible();
    await save.tap();
    await expect(picker).toHaveCount(0);
    await expect(fixtureState(page)).toHaveAttribute('data-mode', 'selected');
  });

  test('Back leaves focus alone, so no keyboard opens', async ({ page }) => {
    await page.goto(`${fixture}?view=banner&mode=off&touch=1`);
    await reviewButton(page).tap();
    await chooseCardLabel(page).tap();
    await page.getByRole('button', { name: 'Next', exact: true }).tap();
    await page.getByRole('button', { name: 'Back', exact: true }).tap();
    await expect(shareTitle(page)).toBeVisible();
    await settled(page);
    await expect(
      page.getByRole('radio', { name: /^Choose what to share/ })
    ).not.toBeFocused();
  });
});
