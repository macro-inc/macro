import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

/** The screen point at the middle of the first text shape on slide 1. */
async function textCenter(page: Page) {
  const deck = await page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
  const found = deck.slides[0].shapes.find((s) => s.kind === 'text');
  if (!found) throw new Error('No text on slide 1.');
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const scale = box.width / deck.width;
  return {
    x: box.x + (found.x + found.w / 2) * scale,
    y: box.y + (found.y + found.h / 2) * scale,
  };
}

test('a presentation dialog closed as it opens lets the next click through', async ({
  page,
}) => {
  await open(page);
  await page.getByTestId('pptx-tab-insert').click();
  // Open the SmartArt dialog and close it in one task, as a fast Escape
  // does: nothing may be left over the page.
  const after = await page.evaluate(() => {
    document
      .querySelector<HTMLElement>('[data-testid="pptx-insert-smartart"]')
      ?.click();
    const opened = document.querySelectorAll('[role="dialog"]').length;
    document.activeElement?.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
      })
    );
    return {
      opened,
      dialogs: document.querySelectorAll('[role="dialog"]').length,
      scrims: document.querySelectorAll('.scrim-glass').length,
      pointerEvents: getComputedStyle(document.body).pointerEvents,
    };
  });
  expect(after).toEqual({
    opened: 1,
    dialogs: 0,
    scrims: 0,
    pointerEvents: 'auto',
  });
  const text = await textCenter(page);
  await page.mouse.click(text.x, text.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
});

test('an animated dialog closed as it opens is gone at once', async ({
  page,
}) => {
  await open(page);
  // The shared desktop open animation (`dialog-*-open-animation`), as the
  // app's animated dialogs play it: closed before it starts, the dialog
  // must unmount at once instead of holding the page inert until it ends.
  const after = await page.evaluate(() => {
    window.pptxFixture.openAnimatedDialog?.();
    const opened = document
      .querySelector('[role="dialog"]')
      ?.classList.contains('dialog-content-open-animation');
    document.activeElement?.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
      })
    );
    return {
      opened,
      dialogs: document.querySelectorAll('[role="dialog"]').length,
      scrims: document.querySelectorAll('.scrim-glass').length,
      pointerEvents: getComputedStyle(document.body).pointerEvents,
    };
  });
  expect(after).toEqual({
    opened: true,
    dialogs: 0,
    scrims: 0,
    pointerEvents: 'auto',
  });
  const text = await textCenter(page);
  await page.mouse.click(text.x, text.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
});
