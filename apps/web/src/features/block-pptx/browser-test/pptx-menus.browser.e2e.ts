import { expect, type Locator, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

function outline(page: Page) {
  return page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
}

async function goToSlide(page: Page, index: number) {
  await page.getByTestId('pptx-thumbnail').nth(index).click();
  await expect(page.getByTestId('pptx-thumbnail').nth(index)).toHaveAttribute(
    'aria-current',
    'true'
  );
}

/** Screen position of a slide point. */
async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const deck = await outline(page);
  const scale = box.width / deck.width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

/** Labels and shortcuts in every open menu that are cut off. */
function clipped(page: Page) {
  return page.evaluate(() =>
    [...document.querySelectorAll('[role="menu"] [role^="menuitem"] *')]
      .filter(
        (el): el is HTMLElement =>
          el instanceof HTMLElement &&
          el.childElementCount === 0 &&
          !!el.textContent?.trim() &&
          el.scrollWidth > el.clientWidth + 1
      )
      .map((el) => el.textContent?.trim())
  );
}

/** Opens each submenu of the open menu in turn and checks nothing is clipped. */
async function checkMenu(page: Page, what: string) {
  const root = page.getByRole('menu').first();
  await expect(root).toBeVisible();
  expect(await clipped(page), `${what} menu`).toEqual([]);
  const triggers: Locator = root.locator('[aria-haspopup="true"]');
  const count = await triggers.count();
  for (let i = 0; i < count; i++) {
    const trigger = triggers.nth(i);
    if (await trigger.isDisabled()) continue;
    const name = (await trigger.textContent())?.trim();
    await trigger.hover();
    await expect(page.getByRole('menu')).toHaveCount(2);
    expect(await clipped(page), `${what} ▸ ${name}`).toEqual([]);
  }
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
}

test('right-click menus and their submenus fit their labels and shortcuts', async ({
  page,
}) => {
  await open(page);
  const deck = await outline(page);

  // The empty slide.
  const empty = await screen(page, 10, 10);
  await page.mouse.click(empty.x, empty.y, { button: 'right' });
  await checkMenu(page, 'slide');

  // One shape of each kind the deck has.
  const seen = new Set<string>();
  for (const [index, slide] of deck.slides.entries()) {
    for (const shape of slide.shapes) {
      if (seen.has(shape.kind) || shape.rotation !== 0) continue;
      seen.add(shape.kind);
      await goToSlide(page, index);
      const at = await screen(
        page,
        shape.x + shape.w / 2,
        shape.y + Math.min(shape.h / 2, 12)
      );
      await page.mouse.click(at.x, at.y);
      await page.mouse.click(at.x, at.y, { button: 'right' });
      await checkMenu(page, shape.kind);
    }
  }
  expect([...seen]).toEqual(expect.arrayContaining(['text', 'table']));

  // The slide rail.
  await page.getByTestId('pptx-thumbnail').first().click({ button: 'right' });
  await checkMenu(page, 'rail');
});
