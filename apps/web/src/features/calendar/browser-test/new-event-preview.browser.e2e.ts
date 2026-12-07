import { expect, type Page, test } from '@playwright/test';
import { openFixture } from './serve-from-node';

const WORDINGS = [
  { locale: 'en-US', label: 'New event' },
  { locale: 'de-DE', label: 'Neuer Termin' },
  { locale: 'ja-JP', label: '新しい予定' },
];

/** The middle of Wednesday 2 January 2030's slot that starts at `time`. */
async function slot(page: Page, time: string) {
  const day = await page
    .locator('.fc-timegrid-col[data-date="2030-01-02"]')
    .boundingBox();
  const lane = await page
    .locator(`.fc-timegrid-slot-lane[data-time="${time}"]`)
    .boundingBox();
  if (!day || !lane) throw new Error('grid not on screen');
  // A lane is half an hour and the grid snaps to quarter hours: aim at the
  // middle of the lane's first quarter hour.
  return { x: day.x + day.width / 2, y: lane.y + lane.height / 4 };
}

for (const { locale, label } of WORDINGS) {
  test.describe(`dragging out a new event in ${locale}`, () => {
    test.use({ locale });

    // Class web-cal-interface-language: when this fails, the block drawn
    // while dragging out a new event on the grid says "New event" in English
    // whatever the interface language.
    test('names the event being drawn in the interface language', async ({
      page,
    }) => {
      await page.setViewportSize({ width: 1280, height: 900 });
      await openFixture(page, '/menus.html');
      const created = page
        .getByRole('list', { name: 'New events' })
        .getByRole('listitem');

      const start = await slot(page, '10:00:00');
      const end = await slot(page, '11:00:00');
      await page.mouse.move(start.x, start.y);
      await page.mouse.down();
      await page.mouse.move(end.x, end.y, { steps: 8 });

      const preview = page.locator('.calendar-event-selection-preview');
      await expect(preview).toHaveCount(1);
      await expect(preview.locator('span').first()).toHaveText(label);

      await page.mouse.up();
      await expect(created).toHaveText(['2030-01-02T10:00:00-05:00']);
    });
  });
}
