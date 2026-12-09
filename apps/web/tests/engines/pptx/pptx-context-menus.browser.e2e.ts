import { expect, type Locator, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
const TABLES = 'generated/tables-builtin-styles.pptx';

async function open(page: Page, deck: string) {
  await page.goto(`/?deck=${encodeURIComponent(deck)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

/** The screen point at the middle of the first shape of `kind` on slide 1. */
async function shapeCenter(page: Page, kind: string) {
  const deck = await page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
  const found = deck.slides[0].shapes.find((s) => s.kind === kind);
  if (!found) throw new Error(`No ${kind} on slide 1.`);
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const scale = box.width / deck.width;
  return {
    x: box.x + (found.x + found.w / 2) * scale,
    y: box.y + (found.y + found.h / 2) * scale,
  };
}

/** The left edge of every row's label in an open menu. */
async function labelStarts(menu: Locator) {
  await expect(menu).toBeVisible();
  return menu
    .locator('[role="menuitem"], [role="menuitemcheckbox"]')
    .evaluateAll((rows) =>
      rows.map((row) => {
        // A row's label is the text that grows to fill it.
        const label = row.querySelector('.flex-1');
        return {
          text: label?.textContent ?? '',
          left: Math.round(label?.getBoundingClientRect().left ?? -1),
        };
      })
    );
}

/** Every label starts in one column, past the icon column. */
async function expectLabelsAligned(menu: Locator) {
  const rows = await labelStarts(menu);
  expect(rows.length).toBeGreaterThan(3);
  const column = rows[0].left;
  for (const row of rows) expect(row, row.text).toMatchObject({ left: column });
}

test("the rail's menu lines up every label, Layout opening its list", async ({
  page,
}) => {
  await open(page, KITCHEN_SINK);
  await page.getByTestId('pptx-thumbnail').nth(1).click({ button: 'right' });
  const menu = page.getByRole('menu').first();
  await expectLabelsAligned(menu);
  await menu.getByRole('menuitem', { name: 'Layout' }).hover();
  const layouts = page.getByRole('menu').nth(1);
  await expectLabelsAligned(layouts);
  // The slide's own layout is ticked.
  await expect(layouts.locator('svg').first()).toBeVisible();
});

test('the slide, shape and table menus line up every label', async ({
  page,
}) => {
  await open(page, KITCHEN_SINK);
  const stage = page.getByTestId('pptx-stage');
  const box = await stage.boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  await page.mouse.click(box.x + 4, box.y + box.height - 4, {
    button: 'right',
  });
  await expectLabelsAligned(page.getByRole('menu').first());
  await page.keyboard.press('Escape');

  const text = await shapeCenter(page, 'text');
  await page.mouse.click(text.x, text.y);
  await page.mouse.click(text.x, text.y, { button: 'right' });
  const shapeMenu = page.getByRole('menu').first();
  await expectLabelsAligned(shapeMenu);
  await shapeMenu.getByRole('menuitem', { name: 'Rotate' }).hover();
  await expectLabelsAligned(page.getByRole('menu').nth(1));
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');

  await open(page, TABLES);
  const table = await shapeCenter(page, 'table');
  await page.mouse.click(table.x, table.y);
  await page.mouse.click(table.x, table.y, { button: 'right' });
  await expectLabelsAligned(page.getByRole('menu').first());
});

test('a menu closed as it opens lets the next click through at once', async ({
  page,
}) => {
  await open(page, KITCHEN_SINK);
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const corner = { x: box.x + 4, y: box.y + box.height - 4 };
  // Open the slide's menu and close it in one task, before its open
  // animation has started, as a fast Escape does.
  const after = await page.evaluate(({ x, y }) => {
    document.elementFromPoint(x, y)?.dispatchEvent(
      new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        button: 2,
        clientX: x,
        clientY: y,
      })
    );
    const opened = document.querySelectorAll('[role="menu"]').length;
    document.activeElement?.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
      })
    );
    return {
      opened,
      menus: document.querySelectorAll('[role="menu"]').length,
      pointerEvents: getComputedStyle(document.body).pointerEvents,
    };
  }, corner);
  expect(after).toEqual({ opened: 1, menus: 0, pointerEvents: 'auto' });
  // So a click right after selects the shape under it.
  const text = await shapeCenter(page, 'text');
  await page.mouse.click(text.x, text.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
});

test('a ribbon menu closed as it opens is gone at once', async ({ page }) => {
  await open(page, KITCHEN_SINK);
  // Open Shapes and close it in one task, before its open animation starts.
  const menus = await page.evaluate(() => {
    document
      .querySelector<HTMLElement>('[data-testid="pptx-insert-shape"]')
      ?.click();
    const opened = document.querySelectorAll('[data-ribbon-menu]').length;
    document.activeElement?.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
      })
    );
    return [opened, document.querySelectorAll('[data-ribbon-menu]').length];
  });
  expect(menus).toEqual([1, 0]);
});

test('the Selection pane shows every shape’s eye without hovering', async ({
  page,
}) => {
  await open(page, KITCHEN_SINK);
  await page.keyboard.press('Alt+F10');
  const pane = page.getByTestId('pptx-selection-pane');
  await expect(pane).toBeVisible();
  const eyes = pane.getByTestId('pptx-selection-eye');
  expect(await eyes.count()).toBeGreaterThan(1);
  await page.mouse.move(0, 0);
  for (const opacity of await eyes.evaluateAll((all) =>
    all.map((eye) => getComputedStyle(eye).opacity)
  ))
    expect(opacity).toBe('1');
});
