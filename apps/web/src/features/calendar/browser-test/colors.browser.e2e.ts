import { expect, type Page, test } from '@playwright/test';
import de from '../../../lib/i18n/locales/de';
import { answerCalendar, organizedEvent } from './calendar-routes';
import { expectNoEnglish, wordsIn } from './language';
import { openFixture } from './serve-from-node';

const CAPABILITIES = {
  autoDecline: true,
  emailReminders: true,
  customRecurrence: true,
  removeConference: true,
  resetRsvp: true,
  guestPolicy: true,
  conferenceProvider: 'google_meet',
};

/** Two Google calendars of one inbox, in their providers' colors. */
const calendars = () => [
  {
    id: 'calendar-1',
    provider: 'google',
    name: 'Work',
    color: '#9fe1e7',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-1',
    isPrimary: true,
    isSubscription: false,
    isWritable: true,
    contributesToAvailability: true,
    defaultReminders: [],
    capabilities: CAPABILITIES,
  },
  {
    id: 'calendar-2',
    provider: 'google',
    name: 'Team',
    color: '#f6bf26',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-1',
    isPrimary: false,
    isSubscription: false,
    isWritable: true,
    contributesToAvailability: true,
    defaultReminders: [],
    capabilities: CAPABILITIES,
  },
];

const planning = () =>
  organizedEvent({
    id: 'event-planning',
    title: 'Planning',
    startsAt: '2030-01-03T15:00:00Z',
    endsAt: '2030-01-03T16:00:00Z',
    calendarIds: ['calendar-1'],
  });

/** Friday to Tuesday, across the weekend, so Month draws it in two weeks. */
const offsite = () =>
  organizedEvent({
    id: 'event-offsite',
    title: 'Offsite',
    startsAt: '2030-01-04T15:00:00Z',
    endsAt: '2030-01-08T16:00:00Z',
    calendarIds: ['calendar-1'],
  });

/** A dark blue no preset or provider offers, typed into the picker as hex. */
const NAVY = { hex: '#1f3a93', rgb: 'rgb(31, 58, 147)' };
/** A dark red, picked as an account's default color. */
const WINE = { hex: '#7a1f2b', rgb: 'rgb(122, 31, 43)' };
/** The text color of an event on a light fill, and on a dark one. */
const DARK_INK = 'oklch(0.2 0 0)';
const LIGHT_INK = 'oklch(1 0 0)';

async function openColors(
  page: Page,
  path = '/colors.html',
  events = [planning()]
) {
  // The calendar only reads ranges near today.
  await page.clock.setFixedTime(new Date('2030-01-02T15:00:00Z'));
  const server = await answerCalendar(page, {
    events,
    calendars: calendars(),
  });
  await openFixture(page, path);
  return server;
}

/** Opens the picker behind the square named `label` and types `hex` in. */
async function typeColor(page: Page, label: string, hex: string) {
  await page.getByRole('button', { name: label, exact: true }).click();
  const close = page.getByRole('button', { name: 'Close color picker' });
  // The popover focuses its first control after mounting. Wait for that
  // before directing keyboard input to the hex field.
  await expect(close).toBeFocused();
  const field = page.getByRole('textbox', { name: 'Hex color' });
  await field.fill(hex);
  await field.press('Enter');
  await close.click();
  await expect(close).toBeHidden();
}

/**
 * Opens a surface's calendar list in a window `height` tall, moved down so
 * the Work calendar's color square sits halfway down: too far from either
 * edge for the whole picker to fit above or below it.
 */
async function openWorkMidWindow(
  page: Page,
  surface: 'sidebar' | 'settings',
  height: number
) {
  await page.setViewportSize({ width: 1280, height });
  await openColors(page, `/colors.html?surface=${surface}`);
  const trigger = page.getByRole('button', {
    name: 'Color for Work (viewer@example.com)',
    exact: true,
  });
  const box = await trigger.boundingBox();
  if (!box) throw new Error('The Work color square is not on the page');
  const top = Math.round(height / 2 - box.y - box.height / 2);
  await openFixture(page, `/colors.html?surface=${surface}&top=${top}`);
  return trigger;
}

test.describe("a calendar's color in the sidebar", () => {
  // Class web-cal-calendar-color: when this fails, clicking a calendar's
  // square in the sidebar opens nothing, its events keep the provider's
  // color, or the choice is kept only until the page reloads.
  test('picks a color for the calendar and every one of its events, kept for the account', async ({
    page,
  }) => {
    const server = await openColors(page);
    const event = page.locator('.fc-event', { hasText: 'Planning' });
    await expect(event).toHaveCSS('--event-calendar-color', '#9fe1e7');

    await page
      .getByRole('button', { name: 'Color for Work (viewer@example.com)' })
      .click();
    const saved = page.waitForResponse('**/calendar/calendars/*/color');
    await page.getByRole('button', { name: 'Iris' }).click();

    await expect(event).toHaveCSS('--event-calendar-color', '#9382e8');
    // The grid recolors before the save reaches the server.
    await saved;
    expect(server.colorWrites).toEqual([
      { calendarId: 'calendar-1', color: '#9382e8' },
    ]);
    await expect(page.getByRole('checkbox', { name: 'Work' })).toBeChecked();

    // A fresh load reads the color from the account, not this page.
    await openFixture(page, '/colors.html');
    await expect(event).toHaveCSS('--event-calendar-color', '#9382e8');
  });

  // Class web-cal-calendar-color: when this fails, a calendar that was
  // given its own color cannot go back to the provider's.
  test("resets the calendar to the provider's color", async ({ page }) => {
    const server = await openColors(page);
    const event = page.locator('.fc-event', { hasText: 'Planning' });
    const picker = page.getByRole('button', {
      name: 'Color for Work (viewer@example.com)',
    });
    await picker.click();
    await page.getByRole('button', { name: 'Sage' }).click();
    await expect(event).toHaveCSS('--event-calendar-color', '#8bbf96');
    await expect(event).toHaveCSS('background-color', 'rgb(139, 191, 150)');

    const reset = page.waitForResponse(
      (response) =>
        response.url().endsWith('/color') &&
        response.request().postDataJSON()?.color === null
    );
    await page
      .getByRole('button', {
        name: 'Reset Color for Work (viewer@example.com)',
      })
      .click();

    await expect(event).toHaveCSS('--event-calendar-color', '#9fe1e7');
    await expect(event).not.toHaveCSS('background-color', 'rgb(139, 191, 150)');
    await reset;
    expect(server.colorWrites.at(-1)).toEqual({
      calendarId: 'calendar-1',
      color: null,
    });
  });

  // Class web-cal-calendar-color: when this fails, a color picked for a
  // calendar shows on its square while its events show a lighter, brighter
  // color near one of the suggested ones, or their text can't be read on it.
  test('fills its events with the color picked, as picked, with text that reads on it', async ({
    page,
  }) => {
    await openColors(page);
    const event = page.locator('.fc-event', { hasText: 'Planning' });
    // A provider's color is evened out for dark text.
    await expect(event).not.toHaveCSS('background-color', 'rgb(159, 225, 231)');
    await expect(event).toHaveCSS('color', DARK_INK);

    await typeColor(page, 'Color for Work (viewer@example.com)', NAVY.hex);
    await expect(event).toHaveCSS('background-color', NAVY.rgb);
    await expect(event).toHaveCSS('color', LIGHT_INK);

    // Light by its lightness, but dark by luminance: white reads better.
    await typeColor(page, 'Color for Work (viewer@example.com)', '#e02020');
    await expect(event).toHaveCSS('background-color', 'rgb(224, 32, 32)');
    await expect(event).toHaveCSS('color', LIGHT_INK);

    await page
      .getByRole('button', { name: 'Color for Work (viewer@example.com)' })
      .click();
    await page.getByRole('button', { name: 'Honey' }).click();
    await expect(event).toHaveCSS('background-color', 'rgb(237, 195, 90)');
    await expect(event).toHaveCSS('color', DARK_INK);
  });

  // Class web-cal-calendar-color: when this fails, an event that spans weeks
  // in Month takes a newly picked color in one week and keeps the old color
  // in the other.
  test('recolors every week of an event that spans weeks in Month', async ({
    page,
  }) => {
    await openColors(page, '/colors.html?view=month', [offsite()]);
    const pieces = page.locator('.fc-event', { hasText: 'Offsite' });
    await expect(pieces).toHaveCount(2);

    await typeColor(page, 'Color for Work (viewer@example.com)', NAVY.hex);
    await expect(pieces.first()).toHaveCSS('background-color', NAVY.rgb);
    await expect(pieces.last()).toHaveCSS('background-color', NAVY.rgb);
  });

  // Class web-cal-calendar-color: when this fails, the checkbox or the name
  // beside a calendar's square stops showing and hiding the calendar.
  test('leaves showing and hiding the calendar to its checkbox and name', async ({
    page,
  }) => {
    await openColors(page);
    const event = page.locator('.fc-event', { hasText: 'Planning' });
    await expect(event).toHaveCount(1);

    await page.getByText('Work', { exact: true }).click();

    await expect(event).toHaveCount(0);
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });
});

test.describe('calendar colors in Settings → Calendar', () => {
  // Class web-cal-calendar-color: when this fails, a color picked for an
  // account or one of its calendars in Settings shows on its square while
  // the calendar's events show a color near one of the suggested ones.
  test("fill the calendar's events as picked, the calendar's own over the account's", async ({
    page,
  }) => {
    const server = await openColors(page, '/colors.html?surface=settings');
    const event = page.locator('.fc-event', { hasText: 'Planning' });
    await expect(event).toHaveCSS('color', DARK_INK);

    await typeColor(page, 'Default color for viewer@example.com', WINE.hex);
    await expect(event).toHaveCSS('background-color', WINE.rgb);
    await expect(event).toHaveCSS('color', LIGHT_INK);

    await typeColor(page, 'Color for Work (viewer@example.com)', NAVY.hex);
    await expect
      .poll(() => server.colorWrites)
      .toEqual([{ calendarId: 'calendar-1', color: NAVY.hex }]);
    await expect(event).toHaveCSS('background-color', NAVY.rgb);

    await page
      .getByRole('button', { name: 'Color for Work (viewer@example.com)' })
      .click();
    await page
      .getByRole('button', {
        name: 'Reset Color for Work (viewer@example.com)',
      })
      .click();
    await expect(event).toHaveCSS('background-color', WINE.rgb);
  });
});

test.describe('calendar colors in Settings → Calendar in German', () => {
  test.use({ locale: 'de-DE' });
  const words = wordsIn(de).calendar;

  // Class web-cal-interface-language: when this fails, the picker Settings →
  // Calendar opens shows English beside the page's German.
  test('the picker speaks German, as the rest of the page does', async ({
    page,
  }) => {
    await openColors(page, '/colors.html?surface=settings');
    const name = words.calendarColorFor
      .replace('{{calendar}}', 'Work')
      .replace('{{email}}', 'viewer@example.com');
    await page.getByRole('button', { name, exact: true }).click();
    const picker = page.getByRole('dialog', {
      name: words.color,
      exact: true,
    });
    await expect(
      picker.getByRole('textbox', { name: words.colorPickerHex, exact: true })
    ).toBeVisible();
    await expect(
      picker.getByRole('button', { name: words.swatchRose, exact: true })
    ).toBeVisible();
    await expect(
      picker.getByRole('button', {
        name: words.colorPickerResetLabel.replace('{{label}}', name),
        exact: true,
      })
    ).toHaveText(words.colorPickerReset);
    await expectNoEnglish(picker, de, ['Work', 'viewer@example.com']);
  });
});

test.describe('the calendar color picker', () => {
  for (const surface of ['sidebar', 'settings'] as const) {
    for (const height of [900, 640]) {
      // Class web-cal-calendar-color: when this fails, the picker for a
      // calendar in the middle of the list runs off the top or bottom of the
      // window, hiding its heading and Close button or Reset to default.
      test(`stays in a ${height}px window from the middle of the ${surface} list`, async ({
        page,
      }) => {
        const trigger = await openWorkMidWindow(page, surface, height);
        await trigger.click();

        const picker = page.getByRole('dialog', { name: 'Calendar color' });
        await expect(picker).toBeInViewport({ ratio: 1 });
        await expect(
          page.getByRole('button', {
            name: 'Reset Color for Work (viewer@example.com)',
          })
        ).toBeInViewport({ ratio: 1 });
        await page.getByRole('button', { name: 'Close color picker' }).click();
        await expect(picker).toHaveCount(0);
      });
    }
  }

  // Class web-cal-calendar-color: when this fails, the picker opened from
  // the keyboard leaves focus behind, or Escape doesn't close it and hand
  // focus back to the calendar's square.
  test('opens and closes from the keyboard where it stays in the window', async ({
    page,
  }) => {
    const trigger = await openWorkMidWindow(page, 'sidebar', 640);
    await trigger.focus();
    await page.keyboard.press('Enter');

    const picker = page.getByRole('dialog', { name: 'Calendar color' });
    await expect(picker).toBeInViewport({ ratio: 1 });
    await expect
      .poll(() =>
        picker.evaluate((element) => element.contains(document.activeElement))
      )
      .toBe(true);
    await page.keyboard.press('Escape');
    await expect(picker).toHaveCount(0);
    await expect(trigger).toBeFocused();
  });
});
