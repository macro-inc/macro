import { expect, type Page, test } from '@playwright/test';
import { openFixture } from './serve-from-node';

// New and the color picker are non-modal, so without their guard the
// dismissing press reaches the grid. The modal ones keep it from the grid
// here; on the page a modal layer has let it through too.
const MENUS = [
  { name: 'New event, call, or booking link', role: 'menu' },
  { name: 'Work calendar color', role: 'dialog' },
  { name: 'Modal menu', role: 'menu' },
  { name: 'Choose month', role: 'dialog' },
] as const;

/**
 * Empty grid time at 10:00 on Wednesday 2 January 2030, read before a menu
 * opens: a modal menu hides the grid from the accessibility tree.
 */
async function tenOClock(page: Page) {
  const day = await page
    .getByRole('columnheader', { name: 'January 2, 2030' })
    .boundingBox();
  const slot = await page
    .locator('.fc-timegrid-slot-lane[data-time="10:00:00"]')
    .boundingBox();
  if (!day || !slot) throw new Error('grid not on screen');
  return { x: day.x + day.width / 2, y: slot.y + slot.height / 2 };
}

test.describe('closing a calendar menu from the grid', () => {
  // Class web-cal-menu-click-through: when this fails, the click on the grid
  // that closes an open header menu (New, Booking links, the month picker)
  // also opens a new event there, instead of only closing the menu.
  for (const menu of MENUS) {
    test(`a click on empty time only closes ${menu.name}`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 900 });
      await openFixture(page, '/menus.html');
      const created = page
        .getByRole('list', { name: 'New events' })
        .getByRole('listitem');

      const slot = await tenOClock(page);

      await page.getByRole('button', { name: menu.name, exact: true }).click();
      const popup = page.getByRole(menu.role);
      await expect(popup).toBeVisible();

      await page.mouse.click(slot.x, slot.y);
      await expect(popup).toBeHidden();
      await expect(created).toHaveCount(0);

      await page.mouse.click(slot.x, slot.y);
      await expect(created).toHaveText(['2030-01-02T10:00:00-05:00']);
    });
  }
});
