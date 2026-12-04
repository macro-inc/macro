import { expect, type Page, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

/** Every fixture calendar counts toward availability until a save says not. */
async function answerAvailability(page: Page) {
  const busy = new Map(
    [
      'calendar-viewer',
      'holidays-viewer',
      'calendar-work',
      'holidays-work',
    ].map((calendarId) => [calendarId, true])
  );
  const saves: { calendarId: string; contributesToAvailability: boolean }[] =
    [];
  await page.route('**/availability-calendars', (route) =>
    route.fulfill({
      json: {
        calendars: [...busy].map(([calendarId, contributesToAvailability]) => ({
          calendarId,
          contributesToAvailability,
          isPrimary: calendarId.startsWith('calendar-'),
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
