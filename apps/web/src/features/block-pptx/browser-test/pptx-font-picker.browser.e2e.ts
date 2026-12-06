import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
/** Slide 1's title (shape 2), in slide points. */
const TITLE = { x: 480, y: 226 };

async function open(page: Page) {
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

/** The font of the title's first run. */
function titleFont(page: Page) {
  return page.evaluate(async () => {
    const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
    return layout?.styles[0]?.runs[0]?.font;
  });
}

test('the font picker searches, and only picks a listed font', async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  const before = await titleFont(page);
  const trigger = page.getByTestId('pptx-font-family');
  // Closed, it is a select, not a text box.
  await expect(trigger).toHaveRole('button');
  await expect(
    page.getByRole('textbox', { name: 'Font', exact: true })
  ).toHaveCount(0);

  await trigger.click();
  const search = page.getByTestId('pptx-font-search');
  await expect(search).toBeFocused();
  await expect(search).toHaveAttribute('placeholder', 'Search fonts');
  await expect(page.getByText('Theme fonts')).toBeVisible();
  await expect(page.getByText('All fonts')).toBeVisible();

  // Typing filters the list.
  await search.fill('geor');
  // Georgia is listed as drawn with a substitute.
  await expect(page.getByTestId('pptx-font-option')).toHaveText([/^Georgia/]);

  // A name nobody lists can't be committed.
  await search.fill('Not A Real Font');
  await expect(page.getByTestId('pptx-font-option')).toHaveCount(0);
  await expect(page.getByText('No fonts match')).toBeVisible();
  await search.press('Enter');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  expect(await titleFont(page)).toBe(before);
  // Closing hands the keyboard back to the slide, never to the page.
  await expect
    .poll(() => page.evaluate(() => document.activeElement === document.body))
    .toBe(false);

  // Tab closes the list without moving the selection to another shape.
  await trigger.click();
  await page.getByTestId('pptx-font-search').press('Tab');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  await expect(page.getByTestId('pptx-tab-shape-format')).toBeVisible();
  expect(
    await page.evaluate(() =>
      window.pptxFixture
        .engine()
        ?.outline()
        .then((d) => d.slides[0].shapes.length)
    )
  ).toBeGreaterThan(0);

  // Arrow keys and Enter pick from the list.
  await trigger.click();
  await page.getByTestId('pptx-font-search').fill('verdana');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  await expect.poll(() => titleFont(page)).toBe('Verdana');
  await expect(trigger).toContainText('Verdana');

  // Escape closes without picking.
  await trigger.click();
  await page.getByTestId('pptx-font-search').fill('georgia');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  expect(await titleFont(page)).toBe('Verdana');

  // The font just used is listed under Recently used, with a check.
  await trigger.click();
  await expect(page.getByText('Recently used')).toBeVisible();
  await expect(
    page.getByTestId('pptx-font-option').filter({ hasText: 'Verdana' }).first()
  ).toHaveAttribute('aria-selected', 'true');
});

test('the font size box steps through the standard sizes', async ({ page }) => {
  await open(page);
  await selectTitle(page);
  const size = page.getByTestId('pptx-font-size');
  await size.fill('20');
  await size.press('Enter');
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
        return layout?.styles[0]?.runs[0]?.size;
      })
    )
    .toBe(20);
  // Enter hands the keyboard back to the slide, as PowerPoint does.
  await expect(size).not.toBeFocused();
  // Fast steps go on from the size asked for last, not the one applied yet;
  // the field keeps the keyboard throughout.
  await size.focus();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect(size).toBeFocused();
  await expect(size).toHaveValue('32');
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
        return layout?.styles[0]?.runs[0]?.size;
      })
    )
    .toBe(32);
  await page.keyboard.press('ArrowDown');
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
        return layout?.styles[0]?.runs[0]?.size;
      })
    )
    .toBe(28);
  await page.getByRole('button', { name: 'Font sizes' }).click();
  await expect(
    page.getByTestId('pptx-font-size-option').filter({ hasText: /^28$/ })
  ).toHaveAttribute('aria-selected', 'true');
});
