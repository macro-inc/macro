import { expect, type Page, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

const CALENDAR_IDS = [
  'calendar-viewer',
  'holidays-viewer',
  'calendar-work',
  'holidays-work',
];

/** Every fixture calendar counts toward availability until a save says not. */
async function answerAvailability(page: Page, calendarIds = CALENDAR_IDS) {
  const busy = new Map(calendarIds.map((calendarId) => [calendarId, true]));
  const saves: { calendarId: string; contributesToAvailability: boolean }[] =
    [];
  await page.route('**/availability-calendars', (route) =>
    route.fulfill({
      json: {
        calendars: [...busy].map(([calendarId, contributesToAvailability]) => ({
          calendarId,
          contributesToAvailability,
          isPrimary:
            calendarId.startsWith('calendar-') || calendarId === 'outlook-0',
          name: calendarId,
        })),
      },
    })
  );
  await page.route('**/availability-calendars/*', (route) => {
    const calendarId = decodeURIComponent(
      new URL(route.request().url()).pathname.split('/').at(-1) ?? ''
    );
    const body = route.request().postDataJSON() as {
      contributesToAvailability: boolean;
    };
    busy.set(calendarId, body.contributesToAvailability);
    saves.push({ calendarId, ...body });
    return route.fulfill({ json: {} });
  });
  return saves;
}

test.use({
  viewport: { width: 390, height: 844 },
  hasTouch: true,
  isMobile: true,
});

test('lists each account’s busy calendars under its address', async ({
  page,
}) => {
  await serveFromNode(page);
  const saves = await answerAvailability(page);
  await openFixture(page, '/busy-calendars.html');
  expect(await page.evaluate(() => window.innerWidth)).toBe(390);

  const list = page.getByRole('region', {
    name: 'Which calendars make you busy',
  });
  const viewer = list.getByRole('group', { name: 'viewer@example.com' });
  const work = list.getByRole('group', { name: 'work@example.com' });
  await expect(list.getByRole('heading', { level: 3 })).toHaveText([
    'viewer@example.com',
    'work@example.com',
  ]);
  await expect(viewer.getByRole('checkbox')).toHaveCount(2);
  await expect(work.getByRole('checkbox')).toHaveCount(2);

  const viewerHolidays = viewer.getByRole('checkbox', {
    name: 'Holidays in United States',
  });
  const workHolidays = work.getByRole('checkbox', {
    name: 'Holidays in United States',
  });
  await expect(viewerHolidays).toBeChecked();
  await expect(workHolidays).toBeChecked();
  await expect(
    work.getByRole('img', { name: 'Subscription calendar' })
  ).toBeVisible();

  await work.getByText('Holidays in United States', { exact: true }).tap();
  await expect(workHolidays).not.toBeChecked();
  await expect(viewerHolidays).toBeChecked();
  // The box unchecks optimistically, before the save reaches the route.
  await expect
    .poll(() => saves)
    .toEqual([
      { calendarId: 'holidays-work', contributesToAvailability: false },
    ]);

  if (process.env.BUSY_CALENDARS_SCREENSHOT_DIR)
    await page.screenshot({
      path: `${process.env.BUSY_CALENDARS_SCREENSHOT_DIR}/busy-calendars-phone.png`,
    });
});

test('lets the last calendars scroll out from under the notifications prompt', async ({
  page,
}) => {
  await serveFromNode(page);
  const saves = await answerAvailability(page, [
    ...CALENDAR_IDS,
    ...[0, 1, 2, 3, 4, 5].map((index) => `outlook-${index}`),
  ]);
  await openFixture(page, '/busy-calendars.html?prompt');

  const list = page.getByRole('region', {
    name: 'Which calendars make you busy',
  });
  const scroller = list.locator('xpath=..');
  const prompt = page.locator('[data-macro-toast]', {
    hasText: 'Enable notifications',
  });
  const outlook = list.getByRole('group', { name: 'outlook@example.com' });
  const lastRow = outlook.locator(':scope > div').last();
  await expect(prompt).toBeVisible();
  await expect(outlook.getByRole('checkbox')).toHaveCount(6);
  await expect(lastRow).toHaveText('United States holidays');

  // How far the last row's bottom sits below the prompt's top once the list
  // is scrolled to its end.
  const overlap = async () => {
    await scroller.evaluate((element) =>
      element.scrollTo({ top: element.scrollHeight })
    );
    const promptBox = await prompt.boundingBox();
    const rowBox = await lastRow.boundingBox();
    if (!promptBox || !rowBox) return Number.POSITIVE_INFINITY;
    return rowBox.y + rowBox.height - promptBox.y;
  };
  await expect.poll(overlap).toBeLessThanOrEqual(0);

  await lastRow.getByText('United States holidays', { exact: true }).tap();
  await expect(
    outlook.getByRole('checkbox', { name: 'United States holidays' })
  ).not.toBeChecked();
  await expect
    .poll(() => saves)
    .toEqual([{ calendarId: 'outlook-5', contributesToAvailability: false }]);

  if (process.env.BUSY_CALENDARS_SCREENSHOT_DIR)
    await page.screenshot({
      path: `${process.env.BUSY_CALENDARS_SCREENSHOT_DIR}/busy-calendars-prompt-phone.png`,
    });

  // Once the prompt is answered, the list keeps only the dock's room.
  await prompt.getByRole('button', { name: 'Not now' }).tap();
  await expect(prompt).toHaveCount(0);
  await expect
    .poll(() =>
      scroller.evaluate((element) => getComputedStyle(element).paddingBottom)
    )
    .toBe('148px');
});
