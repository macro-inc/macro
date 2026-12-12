import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-record-unavailable/index.html';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/dss/**', (route) => route.abort());
});

type Options = {
  record?: 'company' | 'contact';
  privacy?: 'on' | 'off';
  touch?: boolean;
  extra?: Record<string, string>;
};

async function openRecord(page: Page, options: Options = {}) {
  const params = new URLSearchParams({
    record: options.record ?? 'company',
    phase: 'loaded',
    privacy: options.privacy ?? 'on',
    ...options.extra,
  });
  if (!options.touch) params.set('touch', '0');
  await page.goto(`${fixture}?${params}`);
  await expect(page.getByRole('heading').first()).toBeVisible();
}

const control = (page: Page) =>
  page.getByRole('button', { name: 'Who can see this' });

const badge = (page: Page, label: 'Team' | 'Just me') =>
  page.locator('main, body').getByText(label, { exact: true }).first();

const output = (page: Page, id: string) => page.getByTestId(id);

for (const record of ['company', 'contact'] as const) {
  test(`with private records off the ${record} says Team and offers no control`, async ({
    page,
  }) => {
    await openRecord(page, { record, privacy: 'off' });
    await expect(badge(page, 'Team')).toBeVisible();
    await expect(control(page)).toHaveCount(0);
    await expect(output(page, 'privacy-reads')).toHaveText('0');
  });

  test(`a private ${record} says Just me`, async ({ page }) => {
    await openRecord(page, { record, extra: { visibility: 'private' } });
    await expect(badge(page, 'Just me')).toBeVisible();
  });

  test(`keyboard: the ${record}'s menu reads who sees it only when opened, makes it private and returns focus`, async ({
    page,
  }) => {
    await openRecord(page, { record });
    await expect(badge(page, 'Team')).toBeVisible();
    await expect(control(page)).toBeVisible();
    await expect(output(page, 'privacy-reads')).toHaveText('0');

    await control(page).focus();
    await page.keyboard.press('Enter');
    const menu = page.getByRole('menu', { name: 'Who can see this' });
    const team = menu.getByRole('menuitemradio', { name: 'Team' });
    const justMe = menu.getByRole('menuitemradio', { name: 'Just me' });
    await expect(team).toHaveAttribute('aria-checked', 'true');
    await expect(justMe).toHaveAttribute('aria-checked', 'false');
    await expect(justMe).not.toHaveAttribute('aria-disabled', 'true');
    await expect(output(page, 'privacy-reads')).toHaveText('1');

    await page.keyboard.press('End');
    await expect(justMe).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(menu).toBeHidden();
    await expect(badge(page, 'Just me')).toBeVisible();
    await expect(output(page, 'privacy-writes')).toHaveText('1');
    await expect(control(page)).toBeFocused();

    await page.keyboard.press('Enter');
    await expect(justMe).toHaveAttribute('aria-checked', 'true');
    await expect(output(page, 'privacy-reads')).toHaveText('2');
    await page.keyboard.press('Escape');
    await expect(menu).toBeHidden();
    await expect(control(page)).toBeFocused();
  });
}

test('keyboard: the first arrow key moves through the choices even when they arrive after the menu opened', async ({
  page,
}) => {
  await openRecord(page, { extra: { privacyRead: 'held' } });
  await control(page).focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menu', { name: 'Who can see this' });
  await expect(menu.getByLabel('Loading who can see this')).toBeVisible();

  await page.evaluate(() => Reflect.get(window, 'finishPrivacyRead')());
  const team = menu.getByRole('menuitemradio', { name: 'Team' });
  const justMe = menu.getByRole('menuitemradio', { name: 'Just me' });
  await expect(team).toBeFocused();

  await page.keyboard.press('ArrowDown');
  await expect(justMe).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  await expect(badge(page, 'Just me')).toBeVisible();
  await expect(control(page)).toBeFocused();
});

test('keyboard: focus stays on who can see this while the change saves', async ({
  page,
}) => {
  await openRecord(page, { extra: { hold: 'privacy' } });
  await control(page).focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menu', { name: 'Who can see this' });
  const justMe = menu.getByRole('menuitemradio', { name: 'Just me' });
  await expect(justMe).not.toHaveAttribute('aria-disabled', 'true');
  await expect(menu.getByRole('menuitemradio', { name: 'Team' })).toBeFocused();
  await page.keyboard.press('End');
  await expect(justMe).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  await expect(output(page, 'privacy-writes')).toHaveText('1');
  await expect(control(page)).toHaveAttribute('aria-busy', 'true');
  await expect(control(page)).toBeFocused();
  await expect(control(page)).toHaveAttribute('aria-disabled', 'true');
  await expect(control(page)).toHaveAttribute('data-disabled', '');

  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  await expect(output(page, 'privacy-reads')).toHaveText('1');

  await page
    .getByRole('button', { name: 'Answer write' })
    .dispatchEvent('click');
  await expect(badge(page, 'Just me')).toBeVisible();
  await expect(control(page)).not.toHaveAttribute('aria-busy', 'true');
  await expect(control(page)).toBeFocused();

  await page.keyboard.press('Enter');
  await expect(justMe).toHaveAttribute('aria-checked', 'true');
});

test('a private company can be shared with the team again', async ({
  page,
}) => {
  await openRecord(page, { extra: { visibility: 'private' } });
  await control(page).click();
  await page
    .getByRole('menu', { name: 'Who can see this' })
    .getByRole('menuitemradio', { name: 'Team' })
    .click();
  await expect(badge(page, 'Team')).toBeVisible();
  await expect(output(page, 'privacy-writes')).toHaveText('1');
});

for (const { eligibility, reason } of [
  {
    eligibility: 'sharedWithOthers',
    reason: 'Teammates’ email or private people are part of this record',
  },
  {
    eligibility: 'noOwnershipEvidence',
    reason:
      'Only whoever added this record, or whose email it came from, can make it private',
  },
] as const) {
  for (const touch of [false, true]) {
    test(`${touch ? 'touch' : 'mouse'}: Just me refused for ${eligibility} is disabled with its reason and sends nothing`, async ({
      page,
    }) => {
      if (touch) await page.setViewportSize({ width: 390, height: 844 });
      await openRecord(page, { touch, extra: { eligibility } });
      await control(page).click();
      const justMe = page
        .getByRole('menu', { name: 'Who can see this' })
        .getByRole('menuitemradio', { name: 'Just me' });
      await expect(justMe).toHaveAttribute('aria-disabled', 'true');
      await expect(justMe).toHaveAccessibleDescription(reason);
      if (touch) await expect(justMe.getByText(reason)).toBeVisible();
      else {
        await justMe.hover();
        // The open menu hides the rest of the page from the accessibility
        // tree, the portalled tooltip included.
        await expect(page.locator('[role="tooltip"]')).toHaveText(reason);
      }
      // A disabled row takes the press without sending anything.
      await justMe.click({ force: true });
      await expect(output(page, 'privacy-writes')).toHaveText('0');
      await expect(badge(page, 'Team')).toBeVisible();
    });
  }
}

test('keyboard: Escape on a refused choice closes the menu and returns focus', async ({
  page,
}) => {
  await openRecord(page, { extra: { eligibility: 'noOwnershipEvidence' } });
  await control(page).focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menu', { name: 'Who can see this' });
  const justMe = menu.getByRole('menuitemradio', { name: 'Just me' });
  await expect(justMe).toHaveAttribute('aria-disabled', 'true');
  await expect(menu.getByRole('menuitemradio', { name: 'Team' })).toBeFocused();
  const reason = page.locator('[role="tooltip"]', {
    hasText: 'Only whoever added this record',
  });
  await page.keyboard.press('End');
  await expect(justMe).toBeFocused();
  await expect(reason).toBeVisible();

  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(reason).toHaveCount(0);
  await expect(control(page)).toBeFocused();
  await expect(output(page, 'privacy-writes')).toHaveText('0');
});

test('Just me refused on one open is offered on the next once the server allows it', async ({
  page,
}) => {
  await openRecord(page, {
    extra: { eligibility: 'sharedWithOthers', privacyRead: 'held' },
  });
  const menu = page.getByRole('menu', { name: 'Who can see this' });
  const justMe = menu.getByRole('menuitemradio', { name: 'Just me' });
  await control(page).click();
  await page.evaluate(() => Reflect.get(window, 'finishPrivacyRead')());
  await expect(justMe).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();

  await page.evaluate(() =>
    Reflect.get(window, 'answerPrivacyReads')({ eligibility: 'eligible' })
  );
  await control(page).click();
  await expect(menu.getByLabel('Loading who can see this')).toBeVisible();
  await expect(justMe).toHaveCount(0);
  await page.evaluate(() => Reflect.get(window, 'finishPrivacyRead')());
  await expect(justMe).not.toHaveAttribute('aria-disabled', 'true');
  await expect(output(page, 'privacy-reads')).toHaveText('2');
});

test('a read that fails on a later open asks to try again instead of showing the last answer', async ({
  page,
}) => {
  await openRecord(page, {
    extra: { eligibility: 'sharedWithOthers', privacyRead: 'held' },
  });
  const menu = page.getByRole('menu', { name: 'Who can see this' });
  const justMe = menu.getByRole('menuitemradio', { name: 'Just me' });
  const loading = menu.getByLabel('Loading who can see this');
  const retry = menu.getByRole('menuitem', {
    name: 'Couldn’t load. Try again',
  });
  const finishRead = () =>
    page.evaluate(() => Reflect.get(window, 'finishPrivacyRead')());
  await control(page).click();
  await finishRead();
  await expect(justMe).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();

  await page.evaluate(() =>
    Reflect.get(window, 'answerPrivacyReads')({ fail: true })
  );
  await control(page).click();
  await expect(loading).toBeVisible();
  await finishRead();
  await expect(retry).toBeVisible();
  await expect(justMe).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();

  await control(page).click();
  await expect(loading).toBeVisible();
  await expect(retry).toHaveCount(0);
  await finishRead();
  await expect(retry).toBeVisible();

  await page.evaluate(() =>
    Reflect.get(window, 'answerPrivacyReads')({ eligibility: 'eligible' })
  );
  await retry.click();
  await expect(loading).toBeVisible();
  await expect(retry).toHaveCount(0);
  await finishRead();
  await expect(justMe).not.toHaveAttribute('aria-disabled', 'true');
});

test('keyboard: Try again keeps focus in the menu while it reads again', async ({
  page,
}) => {
  await openRecord(page, { extra: { privacyRead: 'held' } });
  await page.evaluate(() =>
    Reflect.get(window, 'answerPrivacyReads')({ fail: true })
  );
  const menu = page.getByRole('menu', { name: 'Who can see this' });
  const retry = menu.getByRole('menuitem', {
    name: 'Couldn’t load. Try again',
  });
  const loading = menu.getByLabel('Loading who can see this');
  const finishRead = () =>
    page.evaluate(() => Reflect.get(window, 'finishPrivacyRead')());
  await control(page).focus();
  await page.keyboard.press('Enter');
  await expect(loading).toBeVisible();
  await finishRead();
  await expect(retry).toBeFocused();

  await page.evaluate(() =>
    Reflect.get(window, 'answerPrivacyReads')({ eligibility: 'eligible' })
  );
  await page.keyboard.press('Enter');
  await expect(loading).toBeVisible();
  await expect(menu).toBeFocused();
  await finishRead();
  await expect(menu.getByRole('menuitemradio', { name: 'Team' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(
    menu.getByRole('menuitemradio', { name: 'Just me' })
  ).toBeFocused();
});

test('a person under a private company says Just me, and their company decides', async ({
  page,
}) => {
  await openRecord(page, {
    record: 'contact',
    extra: { companyPrivate: '1' },
  });
  await expect(badge(page, 'Just me')).toBeVisible();
  await control(page).click();
  const menu = page.getByRole('menu', { name: 'Who can see this' });
  const team = menu.getByRole('menuitemradio', { name: 'Team' });
  await expect(team).toHaveAttribute('aria-disabled', 'true');
  await expect(team).toHaveAccessibleDescription(
    'This person’s company decides who sees them'
  );
  await expect(
    menu.getByRole('menuitemradio', { name: 'Just me' })
  ).toHaveAttribute('aria-checked', 'true');
  await team.click({ force: true });
  await expect(output(page, 'privacy-writes')).toHaveText('0');
});

for (const { put, message } of [
  {
    put: 'shared_with_others',
    message: 'Teammates’ email or private people are part of this record',
  },
  {
    put: 'no_ownership_evidence',
    message:
      'Only whoever added this record, or whose email it came from, can make it private',
  },
  { put: 'record_busy', message: 'Another change is in progress. Try again.' },
  {
    put: 'private_records_availability_unknown',
    message: 'Couldn’t check whether private records are available. Try again.',
  },
] as const) {
  test(`a change refused with ${put} says why and keeps Team`, async ({
    page,
  }) => {
    await openRecord(page, { extra: { put } });
    await control(page).click();
    await page
      .getByRole('menu', { name: 'Who can see this' })
      .getByRole('menuitemradio', { name: 'Just me' })
      .click();
    await expect(output(page, 'feedback-log')).toHaveText(message);
    await expect(output(page, 'privacy-writes')).toHaveText('1');
    await expect(badge(page, 'Team')).toBeVisible();
    await expect(control(page)).toBeVisible();
  });
}

for (const authoring of ['1', '0'] as const) {
  test(`a change refused because private records are off for the viewer says so and keeps the control (read authoring=${authoring})`, async ({
    page,
  }) => {
    await openRecord(page, {
      extra: { put: 'private_records_unavailable', authoring },
    });
    await control(page).click();
    await page
      .getByRole('menu', { name: 'Who can see this' })
      .getByRole('menuitemradio', { name: 'Just me' })
      .click();
    await expect(output(page, 'feedback-log')).toHaveText(
      'Private records aren’t available to you'
    );
    await expect(control(page)).toBeVisible();
    await expect(badge(page, 'Team')).toBeVisible();
    await control(page).click();
    await expect(
      page
        .getByRole('menu', { name: 'Who can see this' })
        .getByRole('menuitemradio', { name: 'Just me' })
    ).toBeVisible();
  });
}

function companySaves(page: Page) {
  return page.evaluate(
    () => (window as Window & { companySaves?: number }).companySaves ?? 0
  );
}

async function openCompanyPicker(page: Page, extra: Record<string, string>) {
  await openRecord(page, {
    record: 'contact',
    extra: { pick: 'private', ...extra },
  });
  await page
    .getByRole('button', { name: 'Add company' })
    .filter({ hasText: 'No company' })
    .click();
  return page.getByRole('menu');
}

test('moving a person under a private company marks it and asks first', async ({
  page,
}) => {
  const picker = await openCompanyPicker(page, {});
  await expect(picker.getByRole('img', { name: 'Private' })).toBeVisible();
  await picker.getByText('Example Co', { exact: true }).click();
  const dialog = page.getByRole('dialog', {
    name: 'Make this person private?',
  });
  await expect(dialog).toBeVisible();
  expect(await companySaves(page)).toBe(0);

  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  expect(await companySaves(page)).toBe(0);

  await page
    .getByRole('button', { name: 'Add company' })
    .filter({ hasText: 'No company' })
    .click();
  await page.getByRole('menu').getByText('Example Co', { exact: true }).click();
  await dialog.getByRole('button', { name: 'Move' }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(() => companySaves(page)).toBe(1);
});

async function emptyCacheAfterCompanyPicker(page: Page, touch: boolean) {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await openRecord(page, {
    record: 'contact',
    touch,
    extra: { pick: 'private' },
  });
  const company = page.getByRole('button', { name: 'Add company' });
  await (touch ? company : company.filter({ hasText: 'No company' })).click();
  const picker = page.getByRole(touch ? 'dialog' : 'menu');
  await expect(picker).toBeVisible();
  if (touch) await picker.getByRole('button', { name: 'Cancel' }).click();
  else await page.keyboard.press('Escape');
  await expect(picker).toBeHidden();

  const settled = Number(await output(page, 'refetch-settled').textContent());
  await page.getByRole('button', { name: 'Retire cache' }).click();
  await expect(output(page, 'refetch-settled')).toHaveText(`${settled + 1}`);
  await expect(control(page)).toBeVisible();
  await control(page).click();
  await expect(
    page.getByRole('menu', { name: 'Who can see this' })
  ).toBeVisible();
  expect(errors).toEqual([]);
}

test('mouse: who can see a person still opens after the cache is emptied', async ({
  page,
}) => {
  await emptyCacheAfterCompanyPicker(page, false);
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('who can see a person still opens after the cache is emptied', async ({
    page,
  }) => {
    await emptyCacheAfterCompanyPicker(page, true);
  });
});

test('a person who can’t be private is told why before the move is sent', async ({
  page,
}) => {
  const picker = await openCompanyPicker(page, {
    eligibility: 'sharedWithOthers',
  });
  await picker.getByText('Example Co', { exact: true }).click();
  await expect(picker.getByRole('alert')).toHaveText(
    'Teammates’ email or private people are part of this record'
  );
  expect(await companySaves(page)).toBe(0);
});

test('a move whose visibility can’t be checked asks to try again before it is sent', async ({
  page,
}) => {
  const picker = await openCompanyPicker(page, {
    read: 'private_records_availability_unknown',
  });
  await picker.getByText('Example Co', { exact: true }).click();
  await expect(picker.getByRole('alert')).toHaveText(
    'Couldn’t check whether private records are available. Try again.'
  );
  expect(await companySaves(page)).toBe(0);
});

test('with private records off the picker leaves a private company out', async ({
  page,
}) => {
  const picker = await openCompanyPicker(page, { privacy: 'off' });
  await expect(picker.getByRole('combobox')).toBeFocused();
  await expect(picker.getByText('Example Co', { exact: true })).toHaveCount(0);
});

async function openLeavePicker(page: Page, extra: Record<string, string>) {
  await openRecord(page, {
    record: 'contact',
    extra: { leave: '1', companyPrivate: '1', ...extra },
  });
  await page
    .getByRole('region', { name: 'Record details' })
    .getByRole('button', { name: 'Change contact company' })
    .click();
  return page.getByRole('menu');
}

test('moving a person out of the private company that hides them asks first', async ({
  page,
}) => {
  const picker = await openLeavePicker(page, {});
  await picker.getByText('Other Co', { exact: true }).click();
  const dialog = page.getByRole('dialog', {
    name: 'Share this person with your team?',
  });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(
    'Your team will see this person after the move.'
  );
  expect(await companySaves(page)).toBe(0);

  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  expect(await companySaves(page)).toBe(0);

  await page
    .getByRole('region', { name: 'Record details' })
    .getByRole('button', { name: 'Change contact company' })
    .click();
  await page.getByRole('menu').getByText('Other Co', { exact: true }).click();
  await dialog.getByRole('button', { name: 'Move' }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(() => companySaves(page)).toBe(1);
});

test('a person private on their own moves out of a private company without asking', async ({
  page,
}) => {
  const picker = await openLeavePicker(page, { ownPrivate: '1' });
  await picker.getByText('Other Co', { exact: true }).click();
  await expect.poll(() => companySaves(page)).toBe(1);
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('removing the private company that hides a person says the team will see them', async ({
  page,
}) => {
  const picker = await openLeavePicker(page, {});
  await picker.getByRole('button', { name: 'Remove company' }).click();
  const dialog = page.getByRole('dialog', {
    name: 'Remove company from this contact?',
  });
  await expect(dialog).toContainText(
    'Your team will see this person once it’s removed.'
  );
});

test('removing a company from a person private on their own adds no warning', async ({
  page,
}) => {
  const picker = await openLeavePicker(page, { ownPrivate: '1' });
  await picker.getByRole('button', { name: 'Remove company' }).click();
  const dialog = page.getByRole('dialog', {
    name: 'Remove company from this contact?',
  });
  await expect(dialog).toBeVisible();
  await expect(dialog).not.toContainText('Your team will see');
});

test('a program’s read refuses moving a person out of the private company that hides them', async ({
  page,
}) => {
  const picker = await openLeavePicker(page, { authoring: '0' });
  await picker.getByText('Other Co', { exact: true }).click();
  await expect(picker.getByRole('alert')).toHaveText(
    'Private records aren’t available to you'
  );
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(await companySaves(page)).toBe(0);
});

test('with private records off a person private on their own can still change company', async ({
  page,
}) => {
  const picker = await openLeavePicker(page, {
    privacy: 'off',
    ownPrivate: '1',
  });
  await picker.getByText('Other Co', { exact: true }).click();
  await expect.poll(() => companySaves(page)).toBe(1);
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('with private records off the company that hides a person is locked', async ({
  page,
}) => {
  await openRecord(page, {
    record: 'contact',
    privacy: 'off',
    extra: { leave: '1', companyPrivate: '1' },
  });
  await expect(
    page
      .getByRole('region', { name: 'Record details' })
      .getByRole('button', { name: 'Open Example Co' })
  ).toBeVisible();
  await expect(
    page
      .getByRole('region', { name: 'Record details' })
      .getByRole('button', { name: 'Change contact company' })
  ).toHaveCount(0);
});
