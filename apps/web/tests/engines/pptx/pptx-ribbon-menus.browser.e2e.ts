import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
/** Slide 1's title (shape 2), in slide points. */
const TITLE = { x: 480, y: 226 };

async function open(page: Page) {
  await page.setViewportSize({ width: 1800, height: 1000 });
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

async function selectTitle(page: Page) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const width = await page.evaluate(
    async () => (await window.pptxFixture.engine()?.outline())?.width ?? 0
  );
  const scale = box.width / width;
  await page.mouse.click(box.x + TITLE.x * scale, box.y + TITLE.y * scale);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
}

/**
 * What is wrong with the open dropdown: a row whose text spills out, an icon
 * drawn 0px wide, or more than one current choice.
 */
function menuProblems(page: Page, id: string) {
  return page.evaluate((id) => {
    const menu = document.getElementById(id);
    if (!menu) return ['no menu opened'];
    const problems: string[] = [];
    for (const row of menu.querySelectorAll<HTMLElement>(
      '[role^="menuitem"]'
    )) {
      const name = row.textContent?.trim() || row.dataset.testid || 'row';
      if (row.scrollWidth > row.clientWidth + 1)
        problems.push(`${name} spills out of its row`);
      for (const icon of row.querySelectorAll('svg'))
        if (icon.getBoundingClientRect().width === 0)
          problems.push(`${name} draws its icon 0px wide`);
    }
    const checked = menu.querySelectorAll(
      '[role="menuitemradio"][aria-checked="true"]'
    );
    if (checked.length > 1)
      problems.push(`${checked.length} choices are checked`);
    return problems;
  }, id);
}

test('every ribbon dropdown is a tidy menu and gives the keyboard back', async ({
  page,
}) => {
  test.setTimeout(240_000);
  await open(page);
  await selectTitle(page);
  const problems: string[] = [];
  const tabs = await page
    .getByRole('tablist', { name: 'Ribbon' })
    .getByRole('tab')
    .evaluateAll((els) =>
      els.map((el) => el.getAttribute('data-testid') ?? '')
    );
  let opened = 0;
  for (const tab of tabs) {
    await page.getByTestId(tab).click();
    const triggers = page
      .getByTestId('pptx-ribbon-row')
      .locator('[aria-expanded]');
    const count = await triggers.count();
    for (let i = 0; i < count; i++) {
      const trigger = triggers.nth(i);
      // Hidden: the button a group folds into, while it isn't folded.
      if (!(await trigger.isVisible()) || !(await trigger.isEnabled()))
        continue;
      const name = (await trigger.getAttribute('aria-label')) ?? `#${i}`;
      await trigger.click();
      await expect(trigger).toHaveAttribute('aria-expanded', 'true');
      const id = await trigger.getAttribute('aria-controls');
      if (!id) throw new Error(`${name} names no menu`);
      opened++;
      for (const problem of await menuProblems(page, id))
        problems.push(`${tab} › ${name}: ${problem}`);
      await page.keyboard.press('Escape');
      await expect(trigger).toHaveAttribute('aria-expanded', 'false');
      await expect(page.locator(`[id="${id}"]`)).toHaveCount(0);
      // Escape hands the keyboard back to the slide, not the page or the
      // trigger.
      await expect(page.getByTestId('pptx-stage')).toBeFocused();
      await page.getByTestId(tab).click();
    }
  }
  expect(opened).toBeGreaterThan(20);
  expect(problems).toEqual([]);
});

test('arrow keys move between a dropdown’s rows', async ({ page }) => {
  await open(page);
  await selectTitle(page);
  await page.getByTestId('pptx-char-spacing').click();
  const menu = await page
    .getByTestId('pptx-char-spacing')
    .getAttribute('aria-controls');
  const rows = page.locator(`[id="${menu}"] [role^="menuitem"]`);
  await rows.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  await page.keyboard.press('End');
  await expect(rows.last()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(rows.first()).toBeFocused();
});

test('arrow keys in a flyout stay in the flyout', async ({ page }) => {
  await open(page);
  await selectTitle(page);
  await page.getByTestId('pptx-tab-shape-format').click();
  await page.getByTestId('pptx-shape-effects').click();
  await page.getByTestId('pptx-effects-shadow').focus();
  const options = page.locator('[data-flyout] [role^="menuitem"]', {
    hasText: 'Shadow Options',
  });
  await options.focus();
  await page.keyboard.press('ArrowDown');
  await expect(options).toBeFocused();
  // The categories still move among themselves.
  await page.getByTestId('pptx-effects-shadow').focus();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByTestId('pptx-effects-reflection')).toBeFocused();
});

test('Line spacing lists PowerPoint’s values and ticks the current one', async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  const trigger = page.getByRole('button', { name: 'Line spacing' }).first();
  await trigger.click();
  const menu = page.locator('[data-ribbon-menu]');
  await expect(menu.getByRole('menuitemradio')).toHaveText([
    '1.0',
    '1.15',
    '1.5',
    '2.0',
    '2.5',
    '3.0',
  ]);
  await menu.getByRole('menuitemradio', { name: '1.5' }).click();
  await trigger.click();
  await expect(
    menu.getByRole('menuitemradio', { name: '1.5' })
  ).toHaveAttribute('aria-checked', 'true');
  await expect(
    menu.locator('[role="menuitemradio"][aria-checked="true"]')
  ).toHaveCount(1);
});

test('Arrange opens Align and Rotate beside it, as PowerPoint does', async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  await page.getByTestId('pptx-arrange').click();
  const menu = page.locator('[data-ribbon-menu]');
  // Their commands are not in the menu itself.
  await expect(menu.getByRole('menuitem', { name: 'Align top' })).toHaveCount(
    0
  );
  await page.getByTestId('pptx-arrange-align').hover();
  await expect(menu.getByRole('menuitem', { name: 'Align top' })).toBeVisible();
  await page.getByTestId('pptx-arrange-rotate').hover();
  await expect(menu.getByRole('menuitem', { name: 'Align top' })).toHaveCount(
    0
  );
  const rotate = menu.getByRole('menuitem', { name: 'Rotate right 90°' });
  await expect(rotate).toBeVisible();
  await rotate.click();
  await expect
    .poll(
      async () =>
        (
          await page.evaluate(async () =>
            window.pptxFixture.engine()?.outline()
          )
        )?.slides[0].shapes.find((s) => s.id === 2)?.rotation
    )
    .toBe(90);
});
