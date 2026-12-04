import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/src/features/scheduling/browser-test/index.html';

/** The app's font stacks, from `--font-sans` in `index.css`. */
const FONTS = ['var(--font-sans)', 'var(--font-serif)', 'var(--font-mono)'];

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

const setFont = (page: Page, font: string) =>
  page.evaluate((stack) => {
    document.documentElement.style.setProperty('--font-sans', stack);
  }, font);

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
    await setFont(page, font);
    for (const part of ['minutes', 'hours']) {
      const box = page.getByLabel(`Duration ${part}`);
      const saved = await box.inputValue();
      await expectShown(box, `${part} in ${font}`);
      for (const digits of ['480', '999', '888']) {
        await box.fill(digits);
        await expectShown(box, `${part} in ${font}`);
      }
      await box.fill(saved);
      await box.blur();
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
      const group = await page
        .getByLabel('Duration minutes')
        .evaluate(
          (input) =>
            input.closest('[data-slot="button-group"]')?.getBoundingClientRect()
              .right
        );
      expect(group).toBeLessThanOrEqual(390);
    });
  }
});
