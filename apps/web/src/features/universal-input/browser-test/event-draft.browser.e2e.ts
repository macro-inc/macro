import { expect, type Page, test } from '@playwright/test';
import {
  durationIn,
  expectNoEnglish,
  wordsIn,
} from '../../../lib/i18n/browser-test/language';
import de from '../../../lib/i18n/locales/de';

const german = wordsIn(de).calendar;

async function draftEvent(page: Page, query: string, text: string) {
  await page.goto(`/${query}`);
  await page
    .getByRole('textbox', { name: 'Your input', exact: true })
    .fill(text);
}

function zoneName(page: Page, zone: string) {
  return page.evaluate(
    (timeZone) =>
      new Intl.DateTimeFormat('en-US', { timeZone, timeZoneName: 'short' })
        .formatToParts(new Date())
        .find((part) => part.type === 'timeZoneName')?.value,
    zone
  );
}

test.describe('an account in New York on a device far east of it', () => {
  // Kiritimati is 18 hours ahead of New York: 3pm there is the day before in
  // New York, so a draft read in the device's zone names another weekday.
  test.use({ timezoneId: 'Pacific/Kiritimati' });

  // Class web-cal-draft-zone: when this fails, Command K drafts the event in
  // the device's zone (or UTC), not the account's calendar zone, so a weekly
  // series repeats at another hour once daylight saving changes.
  test('drafts the event and its repeats in the account’s zone', async ({
    page,
  }) => {
    await draftEvent(
      page,
      '?zone=America/New_York',
      'Call John at 3pm tomorrow'
    );
    const create = page.getByRole('button', {
      name: 'Create event',
      exact: true,
    });
    await expect(create).toBeEnabled();
    await expect(page.getByLabel('Time zone', { exact: true })).toHaveText(
      (await zoneName(page, 'America/New_York')) ?? ''
    );
    await page.getByRole('button', { name: /^Repeats/ }).click();
    await expect(
      page.getByRole('option', { name: 'Weekly on Saturday', exact: true })
    ).toBeVisible();
  });
});

test.describe('the event draft in German', () => {
  test.use({ locale: 'de-DE' });

  // Class web-cal-interface-language: when this fails, Command K's event
  // draft shows English labels, choices, dates or messages beside German ones.
  test('speaks the interface language whole', async ({ page }) => {
    await draftEvent(page, '?recurrence', 'Call John tomorrow at 7');
    const create = page.getByRole('button', {
      name: german.createEvent,
      exact: true,
    });
    await expect(create).toBeEnabled();
    const fields = page.getByRole('region', { name: 'Suggested fields' });
    await expect(
      fields.getByRole('textbox', { name: german.composerTitle, exact: true })
    ).toHaveValue('Call John');
    await expectNoEnglish(fields, de);

    // The fixture's weekly rule on Mondays, for a Saturday, is a custom one.
    await fields
      .getByRole('button', {
        name: `${german.composerRepeats} ${german.repeatCustom}`,
        exact: true,
      })
      .click();
    const repeats = page.getByRole('listbox');
    await expect(repeats).toBeVisible();
    await expectNoEnglish(repeats, de);
    await page.keyboard.press('Escape');
    await fields
      .getByRole('button', { name: german.repeatUnit, exact: true })
      .click();
    const units = page.getByRole('menu');
    await expect(units).toBeVisible();
    await expectNoEnglish(units, de);
    await page.keyboard.press('Escape');

    await fields
      .getByRole('button', { name: german.composerEditStartDate, exact: true })
      .click();
    const calendar = page.getByRole('dialog');
    await expect(calendar).toBeVisible();
    await expectNoEnglish(calendar, de);
    await page.keyboard.press('Escape');

    // Each end time says how long it makes the event: "1 Std.", not "1h".
    await fields
      .getByRole('combobox', { name: german.endTime, exact: true })
      .click();
    const ends = page.getByRole('listbox', { name: german.endTime });
    await expect(
      ends.getByText(durationIn(german, 60), { exact: true })
    ).toHaveCount(1);
    await expect(
      ends.getByText(durationIn(german, 75), { exact: true })
    ).toHaveCount(1);
    await expectNoEnglish(ends, de);
    await page.keyboard.press('Escape');

    await fields
      .getByRole('button', { name: german.location, exact: true })
      .click();
    const location = page.getByRole('dialog');
    await expect(
      location.getByPlaceholder(german.addLocation, { exact: true })
    ).toBeVisible();
    await expectNoEnglish(location, de);
    await page.keyboard.press('Escape');

    await fields
      .getByRole('textbox', { name: german.composerTitle, exact: true })
      .fill('');
    await expect(create).toBeDisabled();
    await expect(
      page.getByText(german.draftAddTitle, { exact: true })
    ).toBeVisible();
  });
});

test.describe('Ctrl or Cmd+Enter', () => {
  const fields: [string, (page: Page) => Promise<void>][] = [
    [
      'the title',
      (page) =>
        page.getByRole('textbox', { name: 'Title', exact: true }).focus(),
    ],
    [
      'the description',
      (page) =>
        page.getByRole('textbox', { name: 'Description', exact: true }).click(),
    ],
    [
      'the start time',
      (page) =>
        page
          .getByRole('combobox', { name: 'event start time', exact: true })
          .click(),
    ],
    [
      'the location',
      async (page) => {
        await page
          .getByRole('button', { name: 'Location', exact: true })
          .click();
        await page
          .getByPlaceholder('Add location', { exact: true })
          .fill('Lab');
      },
    ],
  ];
  for (const [name, focus] of fields) {
    // Class web-cal-draft-submit-key: when this fails, Ctrl/Cmd+Enter in a
    // field of Command K's event draft does nothing (or adds a line) instead
    // of creating the event, as it does from the task draft.
    test(`creates the event from ${name}`, async ({ page }) => {
      await draftEvent(page, '', 'Call John at 3pm tomorrow');
      const create = page.getByRole('button', {
        name: 'Create event',
        exact: true,
      });
      await expect(create).toBeEnabled();
      await focus(page);
      // An edit reads the draft again; the key, like the button, waits for it.
      await expect(create).toBeEnabled();
      await page.keyboard.press('ControlOrMeta+Enter');
      await expect(page.getByTestId('submission-count')).toHaveText('1');
    });
  }
});

// Class web-cal-draft-submit-key: when this fails, the description's
// Ctrl/Cmd+Enter handling turns Shift+Enter into a new paragraph, where the
// other Command K editors add a line.
test('keeps Shift+Enter a line in the event’s description', async ({
  page,
}) => {
  await draftEvent(page, '', 'Call John at 3pm tomorrow');
  await expect(
    page.getByRole('button', { name: 'Create event', exact: true })
  ).toBeEnabled();
  const description = page.getByRole('textbox', {
    name: 'Description',
    exact: true,
  });
  await description.click();
  await page.keyboard.press('ControlOrMeta+A');
  await page.keyboard.type('Agenda');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('Budget');
  await expect(description.locator('p')).toHaveCount(1);
  await expect(description.locator('br')).toHaveCount(1);
  await expect(page.getByTestId('submission-count')).toHaveText('0');
});
