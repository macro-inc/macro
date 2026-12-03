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

/** Probe an area shared by both popup surfaces, not only their CSS z-index. */
async function expectFrontAtOverlap(page: Page, back: string, front: string) {
  await expect(page.locator(back)).toBeVisible();
  await expect(page.locator(front)).toBeVisible();
  const boxes = await Promise.all([
    page.locator(back).boundingBox(),
    page.locator(front).boundingBox(),
  ]);
  const [under, over] = boxes;
  if (!under || !over) throw new Error('menu surfaces not on screen');
  const left = Math.max(under.x, over.x);
  const right = Math.min(under.x + under.width, over.x + over.width);
  const top = Math.max(under.y, over.y);
  const bottom = Math.min(under.y + under.height, over.y + over.height);
  expect(
    right - left,
    'submenus must actually overlap their parent'
  ).toBeGreaterThan(8);
  expect(
    bottom - top,
    'submenus must actually overlap their parent'
  ).toBeGreaterThan(8);
  await expect
    .poll(() =>
      page.evaluate(
        ({ x, y, selector }) =>
          Boolean(document.elementFromPoint(x, y)?.closest(selector)),
        { x: (left + right) / 2, y: (top + bottom) / 2, selector: front }
      )
    )
    .toBe(true);
}

async function openDropdownLevels(page: Page, name: string) {
  const root = `[data-stack="${name}-root"]`;
  const first = `[data-stack="${name}-first"]`;
  const second = `[data-stack="${name}-second"]`;
  await page.getByRole('button', { name, exact: true }).click();
  await page
    .locator(root)
    .getByRole('menuitem', { name: 'First level' })
    .hover();
  await expectFrontAtOverlap(page, root, first);
  await page
    .locator(first)
    .getByRole('menuitem', { name: 'Second level' })
    .hover();
  await expectFrontAtOverlap(page, first, second);
  await expect(
    page.locator(second).getByRole('menuitem', { name: 'Last level' })
  ).toBeVisible();
}

test.describe('calendar menu portal stacking', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 900 });
    await openFixture(page, '/menus.html');
  });

  test('a high-z-index dropdown remains behind both submenu portals after reopening', async ({
    page,
  }) => {
    await openDropdownLevels(page, 'Stacked calendar menu');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await expect(
      page.locator('[data-stack="Stacked calendar menu-root"]')
    ).toBeHidden();
    await openDropdownLevels(page, 'Stacked calendar menu');
  });

  test('nested context menu portals paint ahead of their ancestors after reopening', async ({
    page,
  }) => {
    for (let attempt = 0; attempt < 2; attempt++) {
      await page
        .getByRole('button', { name: 'Right-click calendar' })
        .click({ button: 'right' });
      const root = '.stack-context-root';
      const first = '.stack-context-first';
      const second = '.stack-context-second';
      await page
        .locator(root)
        .getByRole('menuitem', { name: 'First level' })
        .hover();
      await expectFrontAtOverlap(page, root, first);
      await page
        .locator(first)
        .getByRole('menuitem', { name: 'Second level' })
        .hover();
      await expectFrontAtOverlap(page, first, second);
      await page.keyboard.press('Escape');
      await page.keyboard.press('Escape');
      await page.keyboard.press('Escape');
      await expect(page.locator(root)).toBeHidden();
    }
  });

  for (const host of [
    { trigger: 'Popover menus', name: 'Popover dropdown' },
    { trigger: 'Dialog menus', name: 'Dialog dropdown' },
    {
      trigger: 'Composer-style approximation menus',
      name: 'Composer-style dropdown',
    },
  ]) {
    test(`dropdown submenus escape ${host.trigger}`, async ({ page }) => {
      await page.getByRole('button', { name: host.trigger }).click();
      if (host.trigger === 'Composer-style approximation menus') {
        await expect(
          page.locator('[data-composer-style-approximation-surface]')
        ).toBeVisible();
      }
      await openDropdownLevels(page, host.name);
    });
  }

  test('calendar people filter submenu paints over its parent without a backend', async ({
    page,
  }) => {
    await page.getByRole('button', { name: 'Filter events' }).click();
    const root =
      '[data-calendar-search-filters][role="menu"]:has([role="menuitem"]:text-is("Organizer"))';
    await page
      .locator(root)
      .getByRole('menuitem', { name: 'Organizer' })
      .hover();
    const field = page.getByRole('textbox', {
      name: 'Search organizer contacts',
    });
    await expect(field).toBeVisible();
    const child =
      '[data-calendar-search-filters]:has(input[aria-label="Search organizer contacts"])';
    await expectFrontAtOverlap(page, root, child);
    await field.fill('test@example.invalid');
    await expect(
      page
        .locator(child)
        .getByRole('menuitem', { name: 'Add test@example.invalid' })
    ).toBeVisible();
  });
});
