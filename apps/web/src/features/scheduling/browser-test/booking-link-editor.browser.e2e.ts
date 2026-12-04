import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/src/features/scheduling/browser-test/index.html';

/**
 * The app's fonts, swapped in for `--font-sans`, which the app's text uses,
 * and the system fallback. `face` is the web font the case must have loaded.
 */
const FONTS = [
  { name: 'Inter', stack: '"Inter Variable"', face: 'Inter Variable' },
  {
    name: 'Playfair Display',
    stack: '"Playfair Display Variable"',
    face: 'Playfair Display Variable',
  },
  {
    name: 'Roboto Mono',
    stack: '"Roboto Mono Variable"',
    face: 'Roboto Mono Variable',
  },
  { name: 'system sans-serif', stack: 'sans-serif', face: undefined },
] as const;

/** Opens the editor for a new link, or for the fixture's existing one. */
async function openEditor(page: Page, link: 'new' | 'existing') {
  await page.goto(fixture);
  if (link === 'new') {
    await page
      .getByRole('button', { name: 'New booking link' })
      .first()
      .click();
  } else if (await isTouch(page)) {
    await editByLongPress(page);
  } else {
    await page
      .getByRole('button', { name: 'Options for 30 minute meeting' })
      .click();
    await page.getByRole('menuitem', { name: 'Edit' }).click();
  }
  await expect(page.getByLabel('Duration minutes')).toBeVisible();
}

const isTouch = (page: Page) =>
  page.evaluate(() => document.documentElement.dataset.touchDevice === 'true');

/** Touch hides a link's options button: holding the row opens its actions. */
async function editByLongPress(page: Page) {
  const link = page.getByRole('button', {
    name: '30 minute meeting',
    exact: true,
  });
  await link.scrollIntoViewIfNeeded();
  const row = await link.boundingBox();
  if (!row) throw new Error('The existing link is not rendered');
  const point = { x: row.x + row.width / 2, y: row.y + row.height / 2 };
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [point],
  });
  const edit = page
    .getByRole('dialog', { name: '30 minute meeting' })
    .getByRole('button', { name: 'Edit', exact: true });
  await expect(edit).toBeVisible();
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
  await cdp.detach();
  await edit.tap();
}

async function useFont(page: Page, font: (typeof FONTS)[number]) {
  const loaded = await page.evaluate(async ({ stack, face }) => {
    document.documentElement.style.setProperty('--font-sans', stack);
    if (!face) return true;
    const faces = await document.fonts.load(`16px "${face}"`, '0123456789');
    return (
      faces.length > 0 &&
      faces.every((fontFace) => fontFace.status === 'loaded')
    );
  }, font);
  expect(loaded, `${font.name} loaded`).toBe(true);
}

/** The box shows every digit of its value: nothing scrolls out of view. */
async function expectShown(box: Locator, what: string) {
  const size = await box.evaluate((input: HTMLInputElement) => ({
    value: input.value,
    clientWidth: input.clientWidth,
    scrollWidth: input.scrollWidth,
  }));
  expect(size.scrollWidth, `${what}: "${size.value}"`).toBeLessThanOrEqual(
    size.clientWidth
  );
}

/** Each duration box fits its value, and three typed digits, in every font. */
async function expectDurationFits(page: Page) {
  for (const font of FONTS) {
    await useFont(page, font);
    for (const part of ['minutes', 'hours']) {
      const box = page.getByLabel(`Duration ${part}`);
      const what = `${part} in ${font.name}`;
      const saved = await box.inputValue();
      await expectShown(box, what);
      for (const digits of ['480', '999', '888']) {
        await box.fill(digits);
        await expect(box).toHaveValue(digits);
        await expectShown(box, what);
      }
      await box.fill(saved);
      await box.blur();
      await expect(box).toHaveValue(saved);
    }
  }
}

test.describe('desktop', () => {
  test.use({ viewport: { width: 1280, height: 820 } });

  for (const link of ['new', 'existing'] as const) {
    test(`the duration boxes show every digit (${link} link)`, async ({
      page,
    }) => {
      await openEditor(page, link);
      await expectDurationFits(page);
    });
  }
});

test.describe('Escape on a slider', () => {
  test.use({ viewport: { width: 1280, height: 820 } });

  test('hides the duration value, then asks to discard', async ({ page }) => {
    await openEditor(page, 'existing');
    await page.getByLabel('Duration minutes').fill('999');
    await page.getByRole('button', { name: 'Next' }).click();
    const slider = page.getByRole('slider');
    await expect(slider).toBeFocused();
    const value = page.getByRole('tooltip', { includeHidden: true });
    await expect(value).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(value).toBeHidden();
    await expect(slider).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(
      page.getByRole('dialog', { name: 'Discard changes?' })
    ).toBeVisible();
  });

  test('hides a booking range value, then closes the editor', async ({
    page,
  }) => {
    await openEditor(page, 'existing');
    for (const step of [
      'Location & availability',
      'Questions',
      'Booking rules',
    ]) {
      await page.getByRole('button', { name: 'Next' }).click();
      await expect(page.getByRole('heading', { name: step })).toBeVisible();
    }
    const slider = page.getByRole('slider', { name: 'Earliest booking time' });
    await slider.focus();
    const value = page.getByRole('tooltip', { includeHidden: true });
    await expect(value).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(value).toBeHidden();
    await expect(slider).toBeFocused();

    // Hidden until the slider lets go of it, not for good.
    await slider.blur();
    await slider.focus();
    await expect(value).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(value).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();
  });
});

test.describe('phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  for (const link of ['new', 'existing'] as const) {
    test(`the duration boxes show every digit (${link} link)`, async ({
      page,
    }) => {
      await openEditor(page, link);
      await expectDurationFits(page);
    });
  }
});
