import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

const PANES = [
  'pptx-format-pane',
  'pptx-animation-pane',
  'pptx-selection-pane',
  'pptx-comments-pane',
  'pptx-spelling-pane',
];

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

/** The right-side panes on screen, by test id. */
async function shown(page: Page) {
  const visible: string[] = [];
  for (const id of PANES)
    if (await page.getByTestId(id).isVisible()) visible.push(id);
  return visible;
}

test('the right-side panes share one slot', async ({ page }) => {
  await open(page);
  expect(await shown(page)).toEqual([]);

  // Format shape… from the slide's title.
  const stage = await page.getByTestId('pptx-stage').boundingBox();
  if (!stage) throw new Error('The stage is not visible.');
  const at = { x: stage.x + stage.width / 2, y: stage.y + stage.height * 0.42 };
  await page.mouse.click(at.x, at.y);
  await page.mouse.click(at.x, at.y, { button: 'right' });
  await page.getByRole('menuitem', { name: /Format (shape|text)/ }).click();
  await expect.poll(() => shown(page)).toEqual(['pptx-format-pane']);

  // The Selection Pane replaces it.
  await page.getByTestId('pptx-tab-home').click();
  await page.getByTestId('pptx-arrange').click();
  await page.getByTestId('pptx-selection-pane-toggle').click();
  await expect.poll(() => shown(page)).toEqual(['pptx-selection-pane']);

  // Show Comments replaces that, and its toggle empties the slot.
  await page.getByTestId('pptx-tab-review').click();
  await page.getByTestId('pptx-review-show-comments').click();
  await expect.poll(() => shown(page)).toEqual(['pptx-comments-pane']);
  await page.getByTestId('pptx-review-show-comments').click();
  await expect.poll(() => shown(page)).toEqual([]);

  // The Animation Pane opens alone, and closing it leaves nothing behind.
  await page.getByTestId('pptx-tab-animations').click();
  await page.getByTestId('pptx-animation-pane-toggle').click();
  await expect.poll(() => shown(page)).toEqual(['pptx-animation-pane']);
  await page
    .getByTestId('pptx-animation-pane')
    .getByRole('button', { name: 'Close' })
    .click();
  await expect.poll(() => shown(page)).toEqual([]);
});
