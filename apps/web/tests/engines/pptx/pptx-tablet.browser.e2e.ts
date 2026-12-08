import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

test.use({ isMobile: true, hasTouch: true });

/** Opens the deck and Format shape… on the title. */
async function formatTitle(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  const deck = await page.evaluate(async () =>
    window.pptxFixture.engine()!.outline()
  );
  const title = deck.slides[0].shapes.find((s) => s.id === 2)!;
  const stage = (await page.getByTestId('pptx-stage').boundingBox())!;
  const k = stage.width / deck.width;
  const at = {
    x: stage.x + (title.x + 40) * k,
    y: stage.y + (title.y + title.h / 2) * k,
  };
  await page.touchscreen.tap(at.x, at.y);
  await page.mouse.click(at.x, at.y, { button: 'right' });
  await page.getByRole('menuitem', { name: /Format (shape|text)/ }).click();
  return page.getByTestId('pptx-format-pane');
}

test('an upright tablet shows the Format pane as a bottom sheet', async ({
  page,
}) => {
  await page.setViewportSize({ width: 820, height: 1180 });
  const pane = await formatTitle(page);
  await expect(pane).toBeVisible();
  const box = (await pane.boundingBox())!;
  expect(box.width).toBeGreaterThan(700);
  expect(box.y).toBeGreaterThan(1180 / 3);
});

test('a tablet held sideways keeps the Format pane beside the slide', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1180, height: 820 });
  const pane = await formatTitle(page);
  await expect(pane).toBeVisible();
  const box = (await pane.boundingBox())!;
  expect(Math.round(box.width)).toBe(320);
  expect(box.x + box.width).toBeCloseTo(1180, 0);
});

test('turning the tablet upright moves the open Format pane into a sheet', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1180, height: 820 });
  const pane = await formatTitle(page);
  await expect(pane).toBeVisible();
  expect(Math.round((await pane.boundingBox())!.width)).toBe(320);
  await page.setViewportSize({ width: 820, height: 1180 });
  await expect
    .poll(async () => (await pane.boundingBox())?.width ?? 0)
    .toBeGreaterThan(700);
});

test('turning the tablet keeps a comment that is not posted yet', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1180, height: 820 });
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  await page.getByTestId('pptx-tab-review').click();
  await page.getByTestId('pptx-review-new-comment').click();
  const draft = page.getByTestId('pptx-comment-draft');
  await draft.fill('Is this the final title?');
  await page.setViewportSize({ width: 820, height: 1180 });
  await expect
    .poll(
      async () =>
        (await page.getByTestId('pptx-comments-pane').boundingBox())?.width ?? 0
    )
    .toBeGreaterThan(700);
  await expect(draft).toHaveValue('Is this the final title?');
});
