import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/src/features/scheduling/browser-test/index.html';

/**
 * The app's fonts, swapped in for `--font-sans`, which the app's text uses:
 * its own stack (Inter here), the serif and mono stacks, and the system
 * fallback. `face` is the web font the case must have loaded.
 */
const FONTS = [
  { name: 'sans', stack: undefined, face: 'Inter Variable' },
  {
    name: 'serif',
    stack: 'var(--font-serif)',
    face: 'Playfair Display Variable',
  },
  { name: 'mono', stack: 'var(--font-mono)', face: 'Roboto Mono Variable' },
  { name: 'system', stack: 'sans-serif', face: undefined },
] as const;

/** Opens the editor for a new link, or for the fixture's existing one. */
async function openEditor(page: Page, link: 'new' | 'existing') {
  await page.goto(fixture);
  if (link === 'new') {
    await page
      .getByRole('button', { name: 'New booking link' })
      .first()
      .click();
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
    const root = document.documentElement.style;
    if (stack) root.setProperty('--font-sans', stack);
    else root.removeProperty('--font-sans');
    if (!face) return true;
    const spec = `16px "${face}"`;
    await document.fonts.load(spec, '0123456789');
    await document.fonts.ready;
    return document.fonts.check(spec, '0123456789');
  }, font);
  expect(loaded, `${font.face} loaded`).toBe(true);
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
      const layout = await page
        .getByLabel('Duration minutes')
        .evaluate((input) => {
          const group = input
            .closest('[data-slot="button-group"]')
            ?.getBoundingClientRect();
          const row = input
            .closest('[data-booking-slider-row]')
            ?.getBoundingClientRect();
          return {
            viewport: window.innerWidth,
            overflow: group && row ? group.right - row.right : undefined,
          };
        });
      expect(layout.viewport).toBe(390);
      expect(layout.overflow).toBeLessThanOrEqual(0);
    });
  }
});
