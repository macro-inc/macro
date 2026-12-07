import {
  expect,
  type Locator,
  type Page,
  type Request,
  test,
} from '@playwright/test';
import {
  answerCalendar,
  designReview,
  organizedEvent,
  outlookCalendar,
  planning,
  weeklyReview,
} from './calendar-routes';
import {
  calendarOccurrencesAnswer,
  isCalendarOccurrencesRead,
} from './graphql-occurrences';
import { durationIn, expectNoEnglish, LANGUAGES, wordsIn } from './language';
import { openFixture } from './serve-from-node';
import { VIEWER_ID } from './stubs/user-context';

// A test can end while the description editor's lazy chunks are still being
// relayed; closing the context disposes those responses mid-relay.
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

/** Opens the weekly review, noon to one on a Wednesday, in the composer. */
async function editWeeklyReview(page: Page) {
  await openFixture(page, '/composer.html');
  await page.getByRole('button', { name: 'Weekly review' }).click();
  const composer = page.getByRole('region', { name: 'Event composer' });
  await expect(composer.getByLabel('Title')).toHaveValue('Weekly review');
  return composer;
}

const saves = (page: Page) => page.getByRole('status', { name: 'Saves' });

/** Opens the summary the desktop composer folds the dates, times and repeat into. */
async function openWhen(composer: Locator) {
  await composer.getByRole('button', { name: /^Wed, Jan 2, / }).click();
}

/** Saves an edit of the weekly series, which asks which events it applies to. */
async function saveSeries(composer: Locator) {
  await composer.getByRole('button', { name: 'Save' }).click();
  await composer.getByRole('menuitem', { name: 'Apply to all events' }).click();
}

test.describe('editing an event in the composer', () => {
  // Class web-cal-composer-logic: when this fails, a weekly series with no
  // weekday in its rule shows as plain "Weekly" instead of naming the day it
  // falls on, or moving the start leaves the end behind, so a one-hour
  // meeting is saved half an hour long.
  test('a weekly series names its weekday, and the end moves with the start', async ({
    page,
  }) => {
    const calendar = await answerCalendar(page, { events: [weeklyReview()] });
    const composer = await editWeeklyReview(page);
    await openWhen(composer);

    await expect(composer.getByRole('button', { name: 'Repeats' })).toHaveText(
      'Weekly on Wednesday'
    );

    // The field holds the clock time; its am or pm is a separate label.
    const start = composer.getByRole('combobox', { name: 'event start time' });
    await start.click();
    await page.getByRole('option', { name: '12:30 pm', exact: true }).click();
    await expect(start).toHaveValue('12:30');
    await expect(
      composer.getByRole('combobox', { name: 'event end time' })
    ).toHaveValue('1:30');

    await saveSeries(composer);
    await expect(saves(page)).toHaveText('Saved 1');
    expect(calendar.patches).toHaveLength(1);
    const time = calendar.patches[0].body.time as {
      startsAt: string;
      endsAt: string;
    };
    expect(new Date(time.startsAt).toISOString()).toBe(
      '2030-01-02T17:30:00.000Z'
    );
    expect(new Date(time.endsAt).toISOString()).toBe(
      '2030-01-02T18:30:00.000Z'
    );
  });

  // Class web-cal-mutation-completion: when this fails, a save the provider
  // has already answered stays pending until the calendar has been read
  // again, so the composer sits on a disabled Save for as long as that read
  // takes.
  test('a save is done when the provider answers, not when the calendar has reloaded', async ({
    page,
  }) => {
    const calendar = await answerCalendar(page, { events: [weeklyReview()] });
    const composer = await editWeeklyReview(page);
    await composer.getByLabel('Title').fill('Weekly sync');

    const reload = calendar.holdReads();
    await saveSeries(composer);

    await expect(saves(page)).toHaveText('Saved 1');
    await expect(composer).toBeHidden();
    expect(calendar.patches).toHaveLength(1);
    // The reload the save started is still unanswered here.
    await reload.held;
    await reload.release();
    await expect(
      page.getByRole('button', { name: 'Weekly sync' })
    ).toBeVisible();
  });

  // Class cal-unreachable-behind-gateway: when this fails, the app asks for
  // the calendar list and sends event changes to a path the gateway does not
  // route to the calendar service, so the calendar cannot be read or changed.
  test("the calendar list and an event change go to the gateway's /calendar route", async ({
    page,
  }) => {
    const calendar = await answerCalendar(page, { events: [weeklyReview()] });
    const composer = await editWeeklyReview(page);
    await composer.getByLabel('Title').fill('Weekly sync');
    await saveSeries(composer);
    await expect(saves(page)).toHaveText('Saved 1');

    expect(calendar.patches.map((patch) => patch.path)).toEqual([
      '/calendar/events/event-weekly',
    ]);
    expect(new Set(calendar.calendarListReads)).toEqual(
      new Set(['/calendar/calendars'])
    );
  });
});

const TEAMS_REMOVAL_NOTICE =
  'Outlook can’t remove Teams from an existing event. To drop it, replace the event: guests get a new invitation with your changes and respond again.';

/** Saves a screenshot for wording review when CALENDAR_SCREENSHOT_DIR is set. */
async function capture(page: Page, name: string) {
  const directory = process.env.CALENDAR_SCREENSHOT_DIR;
  if (directory) await page.screenshot({ path: `${directory}/${name}.png` });
}

/** Opens the Teams design review in the composer and turns Teams off. */
async function turnOffTeams(page: Page, device: 'desktop' | 'phone') {
  await openFixture(page, '/composer.html');
  await page.getByRole('button', { name: 'Design review' }).click();
  const composer = page.getByRole('region', { name: 'Event composer' });
  await expect(composer.getByLabel('Title')).toHaveValue('Design review');
  const meeting = composer.getByRole('button', { name: 'Video conferencing' });
  await expect(meeting).toHaveAccessibleName(
    'Video conferencing: Microsoft Teams'
  );
  await meeting.click();
  // Outlook keeps the meeting or drops it with a replacement; no other link.
  // The desktop lists the choices in a menu, the phone as buttons in its sheet.
  if (device === 'desktop') {
    // A call shows its link under its name; "No meeting link" is one line.
    await expect(page.getByRole('menuitemradio')).toHaveText([
      /^Microsoft Teams/,
      'No meeting link',
    ]);
    await page.getByRole('menuitemradio', { name: 'No meeting link' }).click();
  } else {
    await expect(
      composer.getByRole('button', { name: 'Microsoft Teams', pressed: true })
    ).toBeVisible();
    await expect(
      composer.getByRole('button', { name: 'Macro call' })
    ).toHaveCount(0);
    await composer.getByRole('button', { name: 'No meeting link' }).click();
  }
  // With no call and Teams the calendar's only one, the row adds it directly.
  await expect(meeting).toHaveAccessibleName(
    'Video conferencing: Add Microsoft Teams'
  );
  return composer;
}

test.describe('removing Teams from an Outlook meeting', () => {
  // Class web-cal-replacement-edits: when this fails, turning Teams off
  // either saves a change Outlook refuses, or the replacement is prepared
  // from the saved event and drops the edits the organizer just made.
  test('Save waits for a replacement that carries the edits, and Undo keeps the meeting', async ({
    page,
  }) => {
    const calendar = await answerCalendar(page, {
      events: [designReview()],
      calendars: [outlookCalendar()],
    });
    const composer = await turnOffTeams(page, 'desktop');
    const save = composer.getByRole('button', { name: 'Save' });
    const notice = composer.getByText(TEAMS_REMOVAL_NOTICE);

    await expect(notice).toBeVisible();
    await expect(save).toBeDisabled();
    await capture(page, 'desktop-notice');
    await composer.getByRole('button', { name: 'Undo' }).click();
    await expect(notice).toHaveCount(0);
    await expect(
      composer.getByRole('button', { name: 'Video conferencing' })
    ).toHaveAccessibleName('Video conferencing: Microsoft Teams');
    await expect(save).toBeEnabled();

    await composer.getByLabel('Title').fill('Design review, moved');
    await composer.getByRole('button', { name: 'Video conferencing' }).click();
    await page.getByRole('menuitemradio', { name: 'No meeting link' }).click();
    await expect(notice).toBeVisible();
    await composer
      .getByRole('button', { name: 'Replace without meeting' })
      .click();

    const dialog = page.getByRole('dialog');
    await expect(
      dialog.getByText('Design review, moved', { exact: true })
    ).toBeVisible();
    // The time reads as the event card writes it.
    await expect(
      dialog.getByText('Fri, Jan 4 @ 10 – 11am', { exact: true })
    ).toBeVisible();
    await capture(page, 'desktop-dialog');
    expect(calendar.replacements).toEqual([
      {
        action: 'prepare',
        body: {
          calendarId: 'calendar-1',
          removeConference: true,
          changes: { title: 'Design review, moved' },
        },
      },
    ]);
    await dialog
      .getByRole('checkbox', {
        name: 'I understand this cancels the old invitation and sends a new one.',
      })
      .check();
    await dialog
      .getByRole('button', { name: 'Replace event', exact: true })
      .click();
    await expect(
      dialog.getByRole('status').filter({ hasText: 'Replacement complete' })
    ).toBeVisible();
    await dialog.getByRole('button', { name: 'Done', exact: true }).click();
    await expect(composer).toHaveCount(0);
    expect(calendar.replacements.map(({ action }) => action)).toEqual([
      'prepare',
      'confirm',
    ]);
    expect(calendar.patches).toEqual([]);
  });

  test.describe('on a phone', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    test('the notice stacks under the fields with its actions in reach', async ({
      page,
    }) => {
      await answerCalendar(page, {
        events: [designReview()],
        calendars: [outlookCalendar()],
      });
      const composer = await turnOffTeams(page, 'phone');
      const notice = composer.getByRole('status').filter({
        hasText: TEAMS_REMOVAL_NOTICE,
      });

      await notice.scrollIntoViewIfNeeded();
      const box = await notice.boundingBox();
      expect(box && box.x >= 0 && box.x + box.width <= 390).toBe(true);
      for (const action of [
        notice.getByRole('button', { name: 'Undo' }),
        composer.getByRole('button', { name: 'Replace without meeting' }),
      ]) {
        await action.scrollIntoViewIfNeeded();
        await expect(action).toBeVisible();
        const actionBox = await action.boundingBox();
        expect(actionBox && actionBox.x + actionBox.width <= 390).toBe(true);
      }
      await expect(page.getByRole('button', { name: 'Save' })).toBeDisabled();
      await capture(page, 'phone-notice');
    });
  });
});

test.describe('a calendar set to the 24-hour clock', () => {
  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() =>
      localStorage.setItem(
        'macro:pref:calendar:settings',
        JSON.stringify({ timeFormat: '24-hour' })
      )
    );
  });

  // Class web-cal-composer-logic: when this fails, the editor's start and end
  // read 12:00 PM on a calendar set to 24-hour, while the grid and the event
  // card read 12:00.
  test('the editor shows and lists its times on that clock', async ({
    page,
  }) => {
    await answerCalendar(page, { events: [weeklyReview()] });
    const composer = await editWeeklyReview(page);
    await openWhen(composer);
    const start = composer.getByRole('combobox', { name: 'event start time' });
    const end = composer.getByRole('combobox', { name: 'event end time' });
    await expect(start).toHaveValue('12:00');
    await expect(end).toHaveValue('13:00');

    await start.click();
    await page.getByRole('option', { name: '12:30', exact: true }).click();
    await expect(start).toHaveValue('12:30');
    await expect(end).toHaveValue('13:30');
    await end.click();
    await expect(page.getByRole('option', { name: /^14:30/ })).toBeVisible();
    await expect(page.getByRole('option', { name: /[ap]m/i })).toHaveCount(0);
    await expect(composer.getByText(/^[ap]m$/i)).toHaveCount(0);
    await capture(page, 'desktop-24-hour');
  });

  test.describe('on a phone', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    test('the editor shows its times on that clock', async ({ page }) => {
      await answerCalendar(page, { events: [weeklyReview()] });
      const composer = await editWeeklyReview(page);
      // The phone composer's times are buttons that open a wheel.
      await expect(
        composer.getByRole('button', { name: 'event start time' })
      ).toHaveText('12:00');
      await expect(
        composer.getByRole('button', { name: 'event end time' })
      ).toHaveText('13:00');
      await capture(page, 'phone-24-hour');
    });
  });
});

/** A point on empty Saturday time that no popover covers. */
async function emptyTime(page: Page) {
  const point = await page.evaluate(() => {
    const column = document
      .querySelector('.fc-timegrid-col[data-date="2030-01-05"]')
      ?.getBoundingClientRect();
    if (!column) return null;
    const x = column.x + column.width / 2;
    for (const lane of document.querySelectorAll('.fc-timegrid-slot-lane')) {
      const rect = lane.getBoundingClientRect();
      const y = rect.y + rect.height / 2;
      if (y < innerHeight * 0.4 || y > innerHeight * 0.9) continue;
      const hit = document.elementFromPoint(x, y);
      if (hit?.closest('.fc') && !hit.closest('[role="dialog"]'))
        return { x, y };
    }
    return null;
  });
  if (!point) throw new Error('Expected empty grid time beside the composer');
  return point;
}

/** The draft's dates and times as the composer's open date fields show them. */
const whenOf = (composer: Locator) =>
  composer.evaluate((root) =>
    [
      ...root.querySelectorAll<HTMLElement>(
        '[data-composer-date], [aria-label="event start time"], [aria-label="event end time"]'
      ),
    ].map((field) =>
      field instanceof HTMLInputElement ? field.value : field.textContent
    )
  );

for (const { locale, messages } of LANGUAGES) {
  const words = wordsIn(messages).calendar;
  test.describe(`a new event's composer in ${locale}`, () => {
    test.use({ locale });

    // Class web-cal-interface-language: when this fails, the composer names
    // a new event in English beside the grid's block, which names it in the
    // interface language.
    test('names the new event as the grid does', async ({ page }) => {
      await answerCalendar(page, { events: [] });
      await openFixture(page, '/composer.html?grid');
      const start = await emptyTime(page);
      await page.mouse.move(start.x, start.y);
      await page.mouse.down();
      await page.mouse.move(start.x, start.y + 40, { steps: 8 });
      await expect(
        page.locator('.calendar-event-selection-preview span').first()
      ).toHaveText(words.newEvent);
      await page.mouse.up();
      const composer = page.getByRole('region', { name: 'Event composer' });
      await expect(
        composer.getByLabel(words.composerTitle, { exact: true })
      ).toHaveAttribute('placeholder', words.newEvent);
    });
  });
}

test.describe('a click on empty grid time with a composer menu open', () => {
  const MENUS = [
    {
      name: 'the date picker',
      popup: (page: Page) =>
        page.getByRole('dialog', { name: 'Choose date range' }),
      open: (composer: Locator) =>
        composer.getByRole('button', { name: 'Edit event start date' }).click(),
    },
    {
      name: 'the start time list',
      popup: (page: Page) => page.getByRole('listbox'),
      open: (composer: Locator) =>
        composer.getByRole('combobox', { name: 'event start time' }).click(),
    },
    {
      name: 'the time zone list',
      popup: (page: Page) => page.getByRole('listbox'),
      open: (composer: Locator) =>
        composer.getByRole('button', { name: 'Time zone' }).click(),
    },
    {
      name: 'the guest picker',
      popup: (page: Page) => page.getByRole('dialog', { name: 'Guests' }),
      open: async (composer: Locator) => {
        await composer.getByRole('button', { name: /Add guests/ }).click();
        await composer
          .getByRole('button', { name: 'Guests', exact: true })
          .click();
      },
    },
  ];

  for (const menu of MENUS) {
    test(`closes ${menu.name} and leaves the draft's dates alone`, async ({
      page,
    }) => {
      await answerCalendar(page, { events: [planning()] });
      await openFixture(page, '/composer.html?grid');
      await page.getByRole('button', { name: 'Planning' }).click();
      const composer = page.getByRole('region', { name: 'Event composer' });
      await expect(composer.getByLabel('Title')).toHaveValue('Planning');
      await composer.getByRole('button', { name: /^Thu, Jan 3, / }).click();
      const when = await whenOf(composer);
      expect(when.length).toBeGreaterThan(0);
      await menu.open(composer);
      const popup = menu.popup(page);
      await expect(popup).toBeVisible();
      const created = page
        .getByRole('list', { name: 'New events' })
        .getByRole('listitem');
      const slot = await emptyTime(page);

      await page.mouse.click(slot.x, slot.y);
      await expect(popup).toBeHidden();
      await expect(composer.getByLabel('Title')).toHaveValue('Planning');
      expect(await whenOf(composer)).toEqual(when);
      await expect(created).toHaveCount(0);

      await page.mouse.click(slot.x, slot.y);
      await expect(created).toHaveCount(1);
    });
  }
});

/** The viewer's only inbox, connected moments ago, with calendar access. */
const newInbox = () => ({
  id: 'link-1',
  macro_id: VIEWER_ID,
  fusionauth_user_id: 'fixture-viewer',
  email_address: 'viewer@example.com',
  provider: 'OUTLOOK',
  is_primary: true,
  is_sync_active: true,
  needs_reauth: false,
  needs_calendar_permission: false,
  calendar_disabled: false,
  has_calendar_data: false,
  sync_status: 'SYNCING',
  settings: {},
  created_at: '2030-01-01T00:00:00Z',
  updated_at: '2030-01-01T00:00:00Z',
});

/** The one-occurrence read the app samples a calendar's import state with. */
const isImportSample = (request: Request) =>
  isCalendarOccurrencesRead(request) &&
  (request.postDataJSON() as { variables?: { input?: { first?: number } } })
    .variables?.input?.first === 1;

/**
 * Starts a new event on empty grid time while the viewer's only inbox is
 * still importing and lists no calendar. `arrive` lists its calendar and
 * hands the app the `refresh_calendar` frame its socket sends; the import
 * sample keeps answering that it is syncing, so only the calendar's arrival
 * can end the wait.
 */
async function startBeforeFirstCalendar(page: Page) {
  const calendar = await answerCalendar(page, { events: [] });
  await page.route('**/email/links', (route) =>
    route.fulfill({ json: { links: [newInbox()] } })
  );
  await page.route('**/dss/items/soup/graphql', (route) => {
    if (!isImportSample(route.request())) return route.fallback();
    const answer = calendarOccurrencesAnswer([]);
    answer.data.user.calendarOccurrences.syncStatus = 'SYNCING';
    return route.fulfill({ json: answer });
  });
  const creates: Record<string, unknown>[] = [];
  await page.route('**/calendar/events', (route) => {
    if (route.request().method() !== 'POST') return route.fallback();
    const body = route.request().postDataJSON() as Record<string, unknown>;
    creates.push(body);
    const { event } = organizedEvent({
      id: 'event-offsite',
      title: String(body.title),
      startsAt: '2030-01-05T15:00:00Z',
      endsAt: '2030-01-05T16:00:00Z',
      calendarIds: ['calendar-1'],
    });
    return route.fulfill({
      status: 201,
      json: { ...event, time: body.time ?? event.time },
    });
  });

  await openFixture(page, '/composer.html?grid');
  await expect(
    page.locator('.fc-timegrid-col[data-date="2030-01-05"]')
  ).toBeVisible();
  const slot = await emptyTime(page);
  await page.mouse.click(slot.x, slot.y);
  const composer = page.getByRole('region', { name: 'Event composer' });
  const syncing = composer
    .getByRole('status')
    .filter({ hasText: 'Syncing your calendar…' });
  await expect(syncing).toBeVisible();
  return {
    composer,
    syncing,
    creates,
    arrive: async () => {
      calendar.calendars.push(outlookCalendar());
      await page.evaluate(() =>
        window.calendarFixture.refreshCalendar({
          event: 'synced',
          link_id: 'link-1',
        })
      );
    },
  };
}

test.describe('a new event started before the first calendar arrives', () => {
  // Class web-cal-first-sync: when this fails, a new event started right
  // after an inbox connects, before its first writable calendar is
  // imported, offers Choose calendar over an empty list and a Create event
  // button that cannot save, instead of waiting for the calendar with the
  // draft kept.
  test('waits for the calendar, then creates the draft on it', async ({
    page,
  }) => {
    const { composer, syncing, creates, arrive } =
      await startBeforeFirstCalendar(page);
    const title = composer.getByLabel('Title');
    await title.fill('Offsite');
    const create = composer.getByRole('button', { name: 'Create event' });
    await expect(create).toHaveCount(0);
    await expect(composer.getByText('Choose calendar')).toHaveCount(0);
    await title.press('Enter');
    const summary = composer.getByRole('button', { name: /Add reminder/ });
    await summary.focus();

    await arrive();
    await expect(create).toBeEnabled();
    await expect(syncing).toHaveCount(0);
    await expect(summary).toBeFocused();
    await expect(summary).toContainText('viewer@example.com');
    await expect(composer.getByText('Choose calendar')).toHaveCount(0);
    await expect(title).toHaveValue('Offsite');
    expect(creates).toEqual([]);

    await create.click();
    await expect(saves(page)).toHaveText('Saved 1');
    expect(creates).toMatchObject([
      { title: 'Offsite', calendarId: 'calendar-1' },
    ]);
  });

  test('opens the calendar group with no calendar row until one arrives', async ({
    page,
  }) => {
    const { composer, arrive } = await startBeforeFirstCalendar(page);
    await composer.getByRole('button', { name: /Add reminder/ }).click();
    const calendarRow = composer.getByRole('button', {
      name: 'Calendar',
      exact: true,
    });
    await expect(
      composer.getByRole('button', { name: 'Reminder', exact: true })
    ).toBeVisible();
    await expect(calendarRow).toHaveCount(0);

    await arrive();
    await expect(calendarRow).toBeVisible();
    await expect(calendarRow).toHaveText('viewer@example.com');
  });
});

/** Opens the planning meeting, Thursday 10 to 11, in the composer. */
async function editPlanning(page: Page) {
  await answerCalendar(page, { events: [planning()] });
  await openFixture(page, '/composer.html');
  await page.getByRole('button', { name: 'Planning' }).click();
  const composer = page.getByRole('region', { name: 'Event composer' });
  await expect(composer.getByLabel('Title')).toHaveValue('Planning');
  return composer;
}

test.describe('the keyboard in the composer', () => {
  // Class web-cal-composer-focus: when this fails, Tab and Shift+Tab indent
  // inside an event's description instead of moving between fields, Escape
  // drops the keyboard on the page while the composer stays open, opening a
  // folded group leaves the keyboard nowhere, a popover composer starts
  // on its dialog instead of its title, or a title takes a line break (Shift+
  // Enter, a paste, or Return on a phone) and saves it.
  let pageErrors: string[] = [];
  test.beforeEach(({ page }) => {
    pageErrors = [];
    page.on('pageerror', (error) => pageErrors.push(error.message));
  });
  test.afterEach(() => {
    expect(pageErrors).toEqual([]);
  });

  test('Tab, Shift+Tab and Escape leave the description for the fields beside it', async ({
    page,
  }) => {
    const composer = await editPlanning(page);
    const description = composer.getByRole('textbox', { name: 'Description' });
    const guests = composer.getByRole('button', { name: /^Add guests/ });
    const when = composer.getByRole('button', { name: /^Thu, Jan 3, / });
    await description.click();
    await page.keyboard.type('Agenda');

    await page.keyboard.press('Tab');
    await expect(guests).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(description).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(when).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(description).toBeFocused();
    await expect(description).toHaveText('Agenda');

    await page.keyboard.press('Escape');
    await expect(guests).toBeFocused();
    await expect(description).toHaveText('Agenda');

    // An Escape that closes the mention search is the search's alone.
    await description.click();
    await page.keyboard.type(' @');
    await page.keyboard.press('Escape');
    await expect(description).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(guests).toBeFocused();
    await expect(composer.getByLabel('Title')).toHaveValue('Planning');
  });

  test('a folded summary hands the keyboard to the first field it opens', async ({
    page,
  }) => {
    const composer = await editPlanning(page);

    await composer.getByRole('button', { name: /^Thu, Jan 3, / }).focus();
    await page.keyboard.press('Enter');
    await expect(
      composer.getByRole('button', { name: 'Edit event start date' })
    ).toBeFocused();

    await composer.getByRole('button', { name: /^Add guests/ }).focus();
    await page.keyboard.press('Enter');
    await expect(
      composer.getByRole('button', { name: 'Guests', exact: true })
    ).toBeFocused();

    await composer.getByRole('button', { name: /Add reminder/ }).click();
    await expect(
      composer.getByRole('button', { name: 'Reminder', exact: true })
    ).toBeFocused();
  });

  test('a popover composer that loads after its dialog opens starts on the title', async ({
    page,
  }) => {
    await answerCalendar(page, { events: [] });
    await openFixture(page, '/composer.html?popover');
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeFocused();

    await page.evaluate(() => window.composerFixture.loadComposer());
    const title = dialog.getByLabel('Title');
    await expect(title).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(title).not.toBeFocused();
    expect(
      await title.evaluate(
        (field) =>
          !!document.activeElement &&
          !!(
            field.compareDocumentPosition(document.activeElement) &
            Node.DOCUMENT_POSITION_FOLLOWING
          )
      )
    ).toBe(true);
  });

  test('a title stays on one line, typed or pasted, and Enter saves it', async ({
    page,
  }) => {
    const calendar = await answerCalendar(page, { events: [planning()] });
    await openFixture(page, '/composer.html');
    await page.getByRole('button', { name: 'Planning' }).click();
    const composer = page.getByRole('region', { name: 'Event composer' });
    const title = composer.getByLabel('Title');
    await title.click();
    await page.keyboard.press('End');

    await page.keyboard.press('Shift+Enter');
    await expect(title).toHaveValue('Planning');
    await page.keyboard.insertText('\nwith\r\nthe team');
    await expect(title).toHaveValue('Planning with the team');
    // Text with a line break goes in where the caret is, and the caret stays
    // after it.
    await page.keyboard.press('Home');
    await page.keyboard.insertText('Team\n');
    await page.keyboard.type('Q1 ');
    await expect(title).toHaveValue('Team Q1 Planning with the team');

    await page.keyboard.press('Enter');
    await expect(saves(page)).toHaveText('Saved 1');
    expect(calendar.patches.map(({ body }) => body.title)).toEqual([
      'Team Q1 Planning with the team',
    ]);
  });

  test("a title imported with a line break keeps it until it's edited, then saves on one line", async ({
    page,
  }) => {
    const calendar = await answerCalendar(page, {
      events: [
        organizedEvent({
          id: 'event-board',
          title: 'Board\nmeeting',
          startsAt: '2030-01-03T15:00:00Z',
          endsAt: '2030-01-03T16:00:00Z',
        }),
      ],
    });
    await openFixture(page, '/composer.html');
    await page.getByRole('button', { name: 'Board meeting' }).click();
    const composer = page.getByRole('region', { name: 'Event composer' });
    const title = composer.getByLabel('Title');
    await expect(title).toHaveValue('Board\nmeeting');

    await title.focus();
    await title.evaluate((field: HTMLTextAreaElement) =>
      field.setSelectionRange(2, 2)
    );
    await page.keyboard.type('xy');
    await expect(title).toHaveValue('Boxyard\nmeeting');

    await page.keyboard.press('Enter');
    await expect(saves(page)).toHaveText('Saved 1');
    expect(calendar.patches.map(({ body }) => body.title)).toEqual([
      'Boxyard meeting',
    ]);
  });

  test.describe('on a phone', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    test('Return in the title puts the keyboard away and adds no line', async ({
      page,
    }) => {
      const composer = await editPlanning(page);
      const title = composer.getByLabel('Title');
      await expect(title).toHaveAttribute('enterkeyhint', 'done');
      await title.tap();
      await page.keyboard.press('End');
      await page.keyboard.type(' review');

      await page.keyboard.press('Enter');
      await expect(title).not.toBeFocused();
      await expect(title).toHaveValue('Planning review');
    });
  });
});

/** Escapes `text` for use inside a regular expression. */
const literal = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// The fixture's own words that match a message: its calendar is named
// "Calendar".
const FIXTURE_WORDS = ['Calendar'];

for (const { locale, messages } of LANGUAGES) {
  const { calendar: words, common } = wordsIn(messages);
  // Wednesday, January 2, 2030, the weekly review's day.
  const day = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(locale, options).format(new Date(2030, 0, 2));

  /** Opens the weekly review once the language's messages have loaded. */
  async function editInLanguage(page: Page) {
    await answerCalendar(page, { events: [weeklyReview()] });
    await openFixture(page, '/composer.html');
    await page.getByRole('button', { name: 'Weekly review' }).click();
    const composer = page.getByRole('region', { name: 'Event composer' });
    await expect(
      composer.getByLabel(words.composerTitle, { exact: true })
    ).toHaveValue('Weekly review');
    return composer;
  }

  test.describe(`the composer in ${locale}`, () => {
    test.use({ locale });

    // Class web-cal-interface-language: when this fails, the composer shows
    // English labels, choices or dates (Does not repeat, Add description,
    // Wed, Jan 2) beside the calendar in the interface language.
    test('edits an event in the interface language', async ({ page }) => {
      const composer = await editInLanguage(page);
      const when = composer.getByRole('button', {
        name: new RegExp(
          `^${literal(day({ weekday: 'short', month: 'short', day: 'numeric' }))}`
        ),
      });
      // The summary says how the series repeats as the language writes
      // it: German keeps the weekday's capital.
      await expect(when).toContainText(day({ weekday: 'long' }));
      await when.click();
      await expect(composer.locator('[data-composer-date="start"]')).toHaveText(
        day({ month: 'short', day: 'numeric' })
      );
      await composer
        .getByRole('button', {
          name: new RegExp(`^${literal(words.guestSummaryEmpty)}`),
        })
        .click();
      await composer
        .getByRole('button', {
          name: new RegExp(literal(words.visibilityDefaultSummary)),
        })
        .click();
      await expect(
        composer.getByRole('button', { name: words.visibility, exact: true })
      ).toBeVisible();
      await expectNoEnglish(composer, messages, FIXTURE_WORDS);

      await composer
        .getByRole('button', { name: words.composerRepeats, exact: true })
        .click();
      await expect(
        composer.getByRole('menuitemradio', { name: words.repeatNone })
      ).toBeVisible();
      await expectNoEnglish(composer, messages, FIXTURE_WORDS);
      await composer
        .getByRole('menuitem', { name: words.customRepeat, exact: true })
        .click();
      const custom = page.getByRole('dialog', { name: words.customRepeat });
      await expect(
        custom.getByRole('button', { name: words.done, exact: true })
      ).toBeVisible();
      await expect(
        custom.getByRole('button', { name: day({ weekday: 'long' }) })
      ).toBeVisible();
      await expectNoEnglish(custom, messages);
      await custom.getByLabel(words.repeatInterval, { exact: true }).fill('2');
      await expect(
        custom.getByRole('button', { name: words.repeatUnit, exact: true })
      ).toHaveText(words.recurrenceWeek.other);
      await custom
        .getByRole('button', { name: common.cancel, exact: true })
        .click();
      await capture(page, `language-${locale}`);
    });

    // Class web-cal-interface-language: when this fails, the end times read
    // how long each makes the event in English (15min, 1h, 1h 15min).
    test('lists the end times with their lengths in the interface language', async ({
      page,
    }) => {
      const composer = await editInLanguage(page);
      await composer
        .getByRole('button', {
          name: new RegExp(
            `^${literal(day({ weekday: 'short', month: 'short', day: 'numeric' }))}`
          ),
        })
        .click();
      await composer
        .getByRole('combobox', { name: words.endTime, exact: true })
        .click();
      const ends = page.getByRole('listbox', { name: words.endTime });
      for (const minutes of [15, 60, 75]) {
        await expect(
          ends.getByText(durationIn(words, minutes), { exact: true })
        ).toHaveCount(1);
      }
      await expectNoEnglish(ends, messages);
    });

    // Class web-cal-interface-language: when this fails, an out-of-office
    // event's decline settings and notice stay in English.
    test('sets up time off in the interface language', async ({ page }) => {
      await answerCalendar(page, { events: [] });
      await openFixture(page, '/composer.html?grid');
      // The grid's hidden all-day label is translated: once it is, the
      // interface language has loaded.
      await expect(page.locator('.fc-timegrid-axis-cushion').last()).toHaveText(
        words.allDay
      );
      const slot = await emptyTime(page);
      await page.mouse.click(slot.x, slot.y);
      const composer = page.getByRole('region', { name: 'Event composer' });
      await composer
        .getByRole('radiogroup', { name: words.eventKind })
        .getByText(words.eventKindOutOfOffice, { exact: true })
        .click();
      await expect(
        composer.getByText(words.outOfOfficeDeclinesNone, { exact: true })
      ).toBeVisible();
      await composer
        .getByRole('button', { name: words.declineMode, exact: true })
        .click();
      const declineNew = composer.getByRole('menuitemradio', {
        name: words.declineNew,
        exact: true,
      });
      await expect(declineNew).toBeVisible();
      await expectNoEnglish(composer, messages, FIXTURE_WORDS);
      await declineNew.click();
      await expect(
        composer.getByText(words.outOfOfficeDeclinesNew, { exact: true })
      ).toBeVisible();
      await expectNoEnglish(composer, messages, FIXTURE_WORDS);
    });

    test.describe('on a phone', () => {
      test.use({
        viewport: { width: 390, height: 844 },
        hasTouch: true,
        isMobile: true,
      });

      // Class web-cal-interface-language: when this fails, the phone
      // composer, its repeat pages or its time wheel keep English labels.
      test('edits an event in the interface language', async ({ page }) => {
        const composer = await editInLanguage(page);
        await expectNoEnglish(composer, messages, FIXTURE_WORDS);

        await composer
          .getByRole('button', { name: words.startTime, exact: true })
          .click();
        await expect(
          composer.getByLabel(words.wheelHour, { exact: true })
        ).toBeVisible();
        await expectNoEnglish(composer, messages, FIXTURE_WORDS);
        await composer
          .getByRole('button', { name: words.startTime, exact: true })
          .click();

        await composer
          .getByRole('button', { name: words.composerRepeats, exact: true })
          .click();
        await expect(
          composer.getByText(words.repeatNone, { exact: true })
        ).toBeVisible();
        await expectNoEnglish(composer, messages, FIXTURE_WORDS);
        await composer.getByText(words.customRepeat, { exact: true }).click();
        await expect(
          composer.getByLabel(words.repeatInterval, { exact: true })
        ).toBeVisible();
        await expectNoEnglish(composer, messages, FIXTURE_WORDS);
        await capture(page, `language-phone-${locale}`);
      });
    });
  });
}

test.describe("a new event's Task tab", () => {
  /** A new event on empty grid time; `?plan` gives its popover the Task tab. */
  async function newEvent(page: Page, query: string) {
    await answerCalendar(page, { events: [] });
    await openFixture(page, `/composer.html?grid${query}`);
    const slot = await emptyTime(page);
    await page.mouse.click(slot.x, slot.y);
    const composer = page.getByRole('region', { name: 'Event composer' });
    await expect(composer.getByLabel('Title')).toBeVisible();
    const start = await page
      .getByRole('list', { name: 'New events' })
      .getByRole('listitem')
      .textContent();
    return { composer, start: new Date(start ?? '').toISOString() };
  }

  const kinds = (composer: Locator) =>
    composer.getByRole('radiogroup', { name: 'Event type' });
  const chooseKind = (composer: Locator, name: string) =>
    kinds(composer).getByText(name, { exact: true }).click();
  const search = (composer: Locator) =>
    composer.getByRole('combobox', { name: 'Search tasks' });
  const tasks = (composer: Locator) =>
    composer.getByRole('listbox').getByRole('option');
  const planned = (page: Page) =>
    page.evaluate(() => window.plannedTasks ?? []);

  test('is offered only where a plan can be made', async ({ page }) => {
    const { composer } = await newEvent(page, '');
    await expect(
      kinds(composer).getByText('Event', { exact: true })
    ).toBeVisible();
    await expect(
      kinds(composer).getByText('Task', { exact: true })
    ).toHaveCount(0);
  });

  test('keeps the popover, moves the typed title into the search and back', async ({
    page,
  }) => {
    const { composer } = await newEvent(page, '&plan');
    await composer.getByLabel('Title').fill('brief');
    const before = await composer.boundingBox();
    await chooseKind(composer, 'Task');

    await expect(search(composer)).toHaveValue('brief');
    await expect(tasks(composer)).toHaveText([
      'Write the briefJan 4, 2030',
      'Draft the budget brief',
    ]);
    const after = await composer.boundingBox();
    expect(Math.round(after?.width ?? 0)).toBe(Math.round(before?.width ?? 0));
    expect(Math.round(after?.height ?? 0)).toBe(
      Math.round(before?.height ?? 0)
    );

    await search(composer).fill('zzz');
    await expect(composer.getByText('No open tasks match')).toBeVisible();
    await expect(composer.getByRole('button', { name: 'Plan' })).toBeDisabled();

    await search(composer).fill('brief');
    await chooseKind(composer, 'Event');
    await expect(composer.getByLabel('Title')).toHaveValue('brief');
    await expect(composer.getByLabel('Title')).toBeFocused();
    expect(await planned(page)).toEqual([]);
  });

  test('the arrow keys move through Event, Task and Out of office, keeping focus on the choices', async ({
    page,
  }) => {
    const { composer } = await newEvent(page, '&plan');
    const choice = (name: string) =>
      kinds(composer).getByRole('radio', { name, exact: true });
    await composer.getByLabel('Title').press('Tab');
    await expect(choice('Event')).toBeFocused();

    await page.keyboard.press('ArrowRight');
    await expect(search(composer)).toBeVisible();
    await expect(choice('Task')).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(choice('Out of office')).toBeChecked();
    await expect(choice('Out of office')).toBeFocused();
    await page.keyboard.press('ArrowLeft');
    await expect(choice('Task')).toBeFocused();
    await page.keyboard.press('ArrowLeft');
    await expect(composer.getByLabel('Title')).toBeVisible();
    await expect(choice('Event')).toBeFocused();

    await chooseKind(composer, 'Task');
    await expect(search(composer)).toBeFocused();
    await chooseKind(composer, 'Out of office');
    await expect(composer.getByLabel('Title')).toBeFocused();
  });

  test('keeps a typed title unsaved while the Task tab is open', async ({
    page,
  }) => {
    const { composer } = await newEvent(page, '&plan');
    const unsaved = page.getByRole('status', { name: 'Draft' });
    await composer.getByLabel('Title').fill('brief');
    await expect(unsaved).toBeVisible();

    await chooseKind(composer, 'Task');
    await expect(search(composer)).toHaveValue('brief');
    await expect(unsaved).toBeVisible();

    await chooseKind(composer, 'Event');
    await expect(composer.getByLabel('Title')).toHaveValue('brief');
    await expect(unsaved).toBeVisible();
  });

  test('offers to read the tasks again when they could not be read', async ({
    page,
  }) => {
    const { composer } = await newEvent(page, '&plan&tasks=failed');
    await chooseKind(composer, 'Task');
    const retry = composer.getByRole('button', {
      name: 'Couldn’t load tasks. Try again',
    });
    await expect(retry).toBeVisible();
    await expect(composer.getByText('No open tasks')).toHaveCount(0);

    await retry.click();
    await expect(tasks(composer)).toHaveCount(3);
    await expect(retry).toHaveCount(0);
  });

  test('plans the slot on the task chosen with the arrow keys and Enter', async ({
    page,
  }) => {
    const { composer, start } = await newEvent(page, '&plan');
    await chooseKind(composer, 'Task');
    await expect(search(composer)).toBeFocused();
    await expect(tasks(composer)).toHaveCount(3);
    await expect(tasks(composer).first()).toHaveAttribute(
      'aria-selected',
      'true'
    );

    await search(composer).press('ArrowDown');
    await expect(tasks(composer).nth(1)).toHaveAttribute(
      'aria-selected',
      'true'
    );
    await search(composer).press('Enter');
    await expect(composer).toBeHidden();
    const [plan] = await planned(page);
    expect(plan?.taskId).toBe('review');
    expect(plan?.start).toBe(start);
    expect(Date.parse(plan?.end ?? '')).toBeGreaterThan(Date.parse(start));
  });

  test('says why a slot cannot be planned, with Plan off', async ({ page }) => {
    const { composer } = await newEvent(page, '&plan=too-long');
    await chooseKind(composer, 'Task');
    await expect(
      composer.getByText('A session is at most 24 hours')
    ).toBeVisible();
    await expect(composer.getByRole('button', { name: 'Plan' })).toBeDisabled();
    await search(composer).press('Enter');
    expect(await planned(page)).toEqual([]);
  });

  test('shows why a plan was refused and keeps the popover open', async ({
    page,
  }) => {
    const { composer } = await newEvent(page, '&plan=refuse');
    await chooseKind(composer, 'Task');
    await composer.getByRole('button', { name: 'Plan' }).click();
    await expect(composer.getByRole('alert')).toHaveText(
      'You need edit access to plan time on this task'
    );
    await expect(search(composer)).toBeFocused();
  });

  test('keeps the keyboard in the search while a plan is out', async ({
    page,
  }) => {
    const { composer } = await newEvent(page, '&plan=hold');
    await chooseKind(composer, 'Task');
    await search(composer).press('Enter');
    await expect(composer.getByRole('button', { name: 'Plan' })).toBeDisabled();
    await expect(search(composer)).toBeFocused();
  });
});

/**
 * A meeting someone else organizes, on the viewer's calendar, whose organizer
 * lets guests neither change it nor invite: the viewer and, with `another`,
 * one more guest.
 */
function guestCopy(another: boolean) {
  const item = organizedEvent({
    id: 'event-partner',
    title: 'Partner sync',
    startsAt: '2030-01-03T15:00:00Z',
    endsAt: '2030-01-03T16:00:00Z',
    calendarIds: ['calendar-1'],
  });
  const attendee = (
    email: string,
    responseStatus: string,
    flags: { isOrganizer?: boolean; isSelf?: boolean } = {}
  ) => ({
    email,
    isOptional: false,
    isOrganizer: flags.isOrganizer ?? false,
    isSelf: flags.isSelf ?? false,
    responseStatus,
  });
  Object.assign(item.event, {
    organizerEmail: 'alex@example.com',
    ownerId: 'macro|alex@example.com',
    guestPolicy: {
      canInviteOthers: false,
      canModify: false,
      canSeeOtherGuests: true,
    },
    viewerCan: {
      editDetails: false,
      inviteGuests: false,
      removeGuests: false,
      setGuestPolicy: false,
      rsvp: true,
      organize: false,
    },
    attendees: [
      attendee('alex@example.com', 'accepted', { isOrganizer: true }),
      attendee('viewer@example.com', 'needs_action', { isSelf: true }),
      ...(another ? [attendee('sam@example.com', 'declined')] : []),
    ],
  });
  return item;
}

test.describe("the guests of a meeting the viewer can't change", () => {
  // Class web-cal-guest-list: when this fails, a guest opening the guest list
  // of a meeting they can't change sees only that the organizer invites, not
  // who is invited.
  const CASES = [
    {
      name: 'one guest',
      another: false,
      people: [/alex@example\.com/, /viewer@example\.com/],
      responses: ['Accepted', 'Awaiting response'],
    },
    {
      name: 'two guests',
      another: true,
      people: [/alex@example\.com/, /sam@example\.com/, /viewer@example\.com/],
      responses: ['Accepted', 'Declined', 'Awaiting response'],
    },
  ];

  async function openGuests(page: Page, another: boolean) {
    await answerCalendar(page, { events: [guestCopy(another)] });
    await openFixture(page, '/composer.html');
    await page.getByRole('button', { name: 'Partner sync' }).click();
    const composer = page.getByRole('region', { name: 'Event composer' });
    await expect(composer.getByLabel('Title')).toHaveValue('Partner sync');
    await composer.getByRole('button', { name: /^\d+ guests/ }).click();
    return composer;
  }

  async function expectGuests(
    composer: Locator,
    { people, responses }: (typeof CASES)[number]
  ) {
    const rows = composer
      .getByRole('list', { name: 'Guests' })
      .getByRole('listitem');
    await expect(rows).toHaveText(people);
    for (const [index, response] of responses.entries())
      await expect(
        rows.nth(index).getByRole('img', { name: response })
      ).toBeVisible();
    // One short line under the list says why it can't change, nothing more.
    await expect(
      composer.getByText('Only the organizer can invite guests.', {
        exact: true,
      })
    ).toBeVisible();
    await expect(composer.getByText(/forward the invitation/i)).toHaveCount(0);
  }

  for (const guests of CASES) {
    test(`lists the organizer and ${guests.name}`, async ({ page }) => {
      const composer = await openGuests(page, guests.another);
      await expectGuests(composer, guests);
    });
  }

  test.describe('on a phone', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    for (const guests of CASES) {
      test(`lists the organizer and ${guests.name}`, async ({ page }) => {
        const composer = await openGuests(page, guests.another);
        await expectGuests(composer, guests);
      });
    }
  });
});

test.describe('a desktop composer row', () => {
  // Class web-cal-composer-rows: when this fails, a calendar setting stops
  // lining up with the fields above it, or fills before it's hovered.
  test('spans its value column with no fill until hovered', async ({
    page,
  }) => {
    await answerCalendar(page, { events: [weeklyReview()] });
    const composer = await editWeeklyReview(page);
    for (const name of ['Reminder', 'Availability', 'Visibility']) {
      const control = composer.getByRole('button', { name, exact: true });
      const fit = await control.evaluate((button) => {
        // The row's value column is the icon column's next sibling.
        let value: Element | null = button;
        while (value && !value.previousElementSibling?.querySelector('svg'))
          value = value.parentElement;
        const column = value?.getBoundingClientRect();
        const box = button.getBoundingClientRect();
        return column
          ? { left: box.left - column.left, right: column.right - box.right }
          : null;
      });
      expect(fit, name).toEqual({ left: 0, right: 0 });
      const fill = () =>
        control.evaluate((button) => getComputedStyle(button).backgroundColor);
      expect(await fill(), name).toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
      await control.hover();
      await expect
        .poll(fill, { message: name })
        .not.toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
    }
  });

  // Class web-cal-composer-rows: when this fails, a row's icon stays where
  // its two-line summary put it after the summary opens into one-line
  // fields, and sits above the field it labels.
  test('keeps its icon on the first line after its summary opens', async ({
    page,
  }) => {
    await answerCalendar(page, {
      events: [designReview()],
      calendars: [outlookCalendar()],
    });
    await openFixture(page, '/composer.html');
    await page.getByRole('button', { name: 'Design review' }).click();
    const composer = page.getByRole('region', { name: 'Event composer' });
    await composer.getByRole('button', { name: /^1 guest/ }).click();
    // The picker opens with the group; closed, its trigger is the first line.
    await expect(page.getByRole('menu', { name: 'Add guests' })).toBeVisible();
    await page.keyboard.press('Escape');
    const add = composer.getByRole('button', { name: /^Add guests/ });
    await expect(add).toBeVisible();
    const offset = await add.evaluate((button) => {
      // The row's icon column is the value column's sibling before it.
      let value: Element | null = button;
      while (value && !value.previousElementSibling?.querySelector('svg'))
        value = value.parentElement;
      const icon = value?.previousElementSibling?.getBoundingClientRect();
      const line = button.getBoundingClientRect();
      if (!icon) return null;
      return Math.abs(icon.y + icon.height / 2 - (line.y + line.height / 2));
    });
    expect(offset).not.toBeNull();
    expect(offset).toBeLessThanOrEqual(1);
  });
});
