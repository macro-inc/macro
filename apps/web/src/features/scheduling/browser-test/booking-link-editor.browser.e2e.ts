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
  } else if (await page.evaluate(() => navigator.maxTouchPoints > 0)) {
    // A phone has no Options button: a long press opens the link's sheet.
    await page
      .getByRole('button', { name: '30 minute meeting', exact: true })
      .dispatchEvent('contextmenu');
    await page.getByRole('button', { name: 'Edit', exact: true }).click();
  } else {
    await page
      .getByRole('button', { name: 'Options for 30 minute meeting' })
      .click();
    await page.getByRole('menuitem', { name: 'Edit' }).click();
  }
  await expect(page.getByLabel('Duration minutes')).toBeVisible();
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
