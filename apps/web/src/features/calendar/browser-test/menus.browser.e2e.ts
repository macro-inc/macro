import { expect, type Locator, type Page, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

test.beforeEach(({ page }) => serveFromNode(page));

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
  // A lane is half an hour and the grid snaps to quarter hours: aim at the
  // middle of the lane's first quarter hour.
  return { x: day.x + day.width / 2, y: slot.y + slot.height / 4 };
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

/** Hit-test an area shared by both popup surfaces. */
async function expectFrontAtOverlap(back: Locator, front: Locator) {
  await expect(back).toBeVisible();
  await expect(front).toBeVisible();
  const [under, over] = await Promise.all([
    back.boundingBox(),
    front.boundingBox(),
  ]);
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
      front.evaluate(
        (element, { x, y }) =>
          element.contains(document.elementFromPoint(x, y)),
        { x: (left + right) / 2, y: (top + bottom) / 2 }
      )
    )
    .toBe(true);
}

async function openDropdownLevels(page: Page, name: string) {
  const root = page.locator(`[data-stack="${name}-root"]`);
  const first = page.locator(`[data-stack="${name}-first"]`);
  const second = page.locator(`[data-stack="${name}-second"]`);
  await page.getByRole('button', { name, exact: true }).click();
  await root.getByRole('menuitem', { name: 'First level' }).hover();
  await expectFrontAtOverlap(root, first);
  await first.getByRole('menuitem', { name: 'Second level' }).hover();
  await expectFrontAtOverlap(first, second);
  await expect(
    second.getByRole('menuitem', { name: 'Last level' })
  ).toBeVisible();
}

async function expectMenuDepth(page: Page, selector: string, depth: number) {
  const menu = page.locator(selector);
  await expect(menu).toBeVisible();
  await expect(
    menu.locator('xpath=ancestor::*[@data-layer][1]')
  ).toHaveAttribute('data-depth', String(depth));
  const colors = await menu.evaluate((element, expectedDepth) => {
    const reference = document.createElement('div');
    reference.style.backgroundColor = `var(--color-surface-${expectedDepth})`;
    element.append(reference);
    const result = {
      actual: getComputedStyle(element).backgroundColor,
      expected: getComputedStyle(reference).backgroundColor,
    };
    reference.remove();
    return result;
  }, depth);
  expect(colors.actual).toBe(colors.expected);
}

test.describe('calendar menu portal stacking', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 900 });
    await openFixture(page, '/menus.html');
  });

  for (const light of [false, true]) {
    test(`menus advance from page and composer layers in ${light ? 'light' : 'dark'} mode`, async ({
      page,
    }) => {
      await page.evaluate((value) => {
        document.documentElement.dataset.themeLight = String(value);
        document.documentElement.dataset.touchDevice = 'false';
      }, light);
      await openDropdownLevels(page, 'Page-layer dropdown');
      await expectMenuDepth(page, '[data-stack="Page-layer dropdown-root"]', 1);
      await expectMenuDepth(
        page,
        '[data-stack="Page-layer dropdown-first"]',
        2
      );
      await expectMenuDepth(
        page,
        '[data-stack="Page-layer dropdown-second"]',
        3
      );
      await page.keyboard.press('Escape');
      await expect(
        page.locator('[data-stack="Page-layer dropdown-root"]')
      ).toBeHidden();
      await page
        .getByRole('button', { name: 'Composer-style approximation menus' })
        .click();
      await openDropdownLevels(page, 'Composer-style dropdown');
      await expectMenuDepth(
        page,
        '[data-stack="Composer-style dropdown-root"]',
        4
      );
      await expectMenuDepth(
        page,
        '[data-stack="Composer-style dropdown-first"]',
        4
      );
      await expectMenuDepth(
        page,
        '[data-stack="Composer-style dropdown-second"]',
        4
      );
      await page.keyboard.press('Escape');
      await expect(
        page.locator('[data-stack="Composer-style dropdown-root"]')
      ).toBeHidden();
      await expect(
        page.locator('[data-composer-style-approximation-surface]')
      ).toBeVisible();
      await page
        .getByRole('button', { name: 'Composer raw menu', exact: true })
        .click();
      await expectMenuDepth(page, '[data-raw-composer-menu]', 4);
    });
  }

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
      const root = page.locator('.stack-context-root');
      const first = page.locator('.stack-context-first');
      const second = page.locator('.stack-context-second');
      await root.getByRole('menuitem', { name: 'First level' }).hover();
      await expectFrontAtOverlap(root, first);
      await first.getByRole('menuitem', { name: 'Second level' }).hover();
      await expectFrontAtOverlap(first, second);
      await page.keyboard.press('Escape');
      await page.keyboard.press('Escape');
      await page.keyboard.press('Escape');
      await expect(root).toBeHidden();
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
    const organizer = { name: 'Organizer', exact: true };
    const root = page
      .locator('[data-calendar-search-filters][role="menu"]')
      .filter({ has: page.getByRole('menuitem', organizer) });
    await root.getByRole('menuitem', organizer).hover();
    const field = page.getByRole('textbox', {
      name: 'Search organizer contacts',
    });
    await expect(field).toBeVisible();
    const child = page
      .locator('[data-calendar-search-filters]')
      .filter({ has: field });
    // The submenu opens beside its parent. Move it over the parent after
    // hovering so it cannot cover the trigger while Playwright hovers it.
    await child.evaluate((element) => {
      element.style.marginLeft = '-85px';
    });
    await expectFrontAtOverlap(root, child);
    await field.fill('test@example.invalid');
    await expect(
      child.getByRole('menuitem', { name: 'Add test@example.invalid' })
    ).toBeVisible();
  });
});
