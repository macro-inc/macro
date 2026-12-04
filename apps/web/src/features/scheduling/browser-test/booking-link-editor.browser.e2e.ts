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

  test("a booking link's duration reads one way everywhere", async ({
    page,
  }) => {
    await openEditor(page, 'existing');
    await page.getByLabel('Duration hours').fill('1');
    await page.getByLabel('Duration minutes').fill('15');
    const slider = page.getByRole('slider');
    await expect(slider).toHaveAttribute(
      'aria-valuetext',
      '1 hour, 15 minutes'
    );
    await slider.focus();
    await expect(page.getByRole('tooltip', { includeHidden: true })).toHaveText(
      '1h 15m'
    );
    await expect(page.locator('[data-booking-slider-scale]')).toHaveText(
      '5m8h'
    );

    for (const step of [
      'Location & availability',
      'Questions',
      'Booking rules',
      'Review',
    ]) {
      await page.getByRole('button', { name: 'Next' }).click();
      await expect(
        page.getByRole('heading', { name: step, exact: true })
      ).toBeVisible();
    }
    const review = page.locator('[data-booking-step="review"]');
    await expect(review.getByText('1h 15m', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Save changes' }).click();

    const row = page.getByRole('article').filter({
      has: page.getByRole('heading', { name: '30 minute meeting' }),
    });
    await expect(row.getByText('1h 15m', { exact: true })).toBeVisible();
    await row
      .getByRole('button', { name: '30 minute meeting', exact: true })
      .click();
    const details = page.getByRole('dialog', { name: 'Booking link details' });
    await expect(details.getByText('1h 15m', { exact: true })).toBeVisible();
    await page.keyboard.press('Escape');

    await page.getByRole('button', { name: 'Public booking page' }).click();
    await expect(page.getByText(/^1h 15m ·/)).toBeVisible();
    await page.getByText('30 minute meeting').first().click();
    await expect(page.getByText('1h 15m', { exact: true })).toBeVisible();
  });

  test("a booking's length reads like its link's duration", async ({
    page,
  }) => {
    await page.goto(fixture);
    await page
      .getByRole('navigation', { name: 'Booking tabs' })
      .getByRole('button', { name: 'Bookings' })
      .click();
    await expect(page.getByText('30m', { exact: true }).first()).toBeVisible();
    await expect(page.getByText(/\d+ mins\b/)).toHaveCount(0);
  });
});

test.describe('a German browser', () => {
  test.use({ locale: 'de-DE', viewport: { width: 1280, height: 820 } });

  test('the booking page writes a duration in German', async ({ page }) => {
    await page.goto(fixture);
    await page.getByRole('button', { name: 'Public booking page' }).click();
    await expect(page.getByText(/^30 Min\. ·/)).toBeVisible();
  });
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

test.describe('keyboard', () => {
  test.use({ viewport: { width: 1280, height: 820 } });

  test('the arrow, Page and Home/End keys step the duration from either box', async ({
    page,
  }) => {
    await openEditor(page, 'existing');
    const hours = page.getByLabel('Duration hours');
    const minutes = page.getByLabel('Duration minutes');
    const press = async (key: string, expected: [string, string]) => {
      await page.keyboard.press(key);
      await expect(hours, key).toHaveValue(expected[0]);
      await expect(minutes, key).toHaveValue(expected[1]);
    };
    await expect(hours).toHaveValue('0');
    await expect(minutes).toHaveValue('30');

    // The hours box keeps the minutes, within 5 minutes to 8 hours.
    await hours.focus();
    await press('ArrowUp', ['1', '30']);
    await press('ArrowDown', ['0', '30']);
    await press('ArrowDown', ['0', '30']);
    await press('End', ['8', '0']);
    await press('ArrowUp', ['8', '0']);
    await press('Home', ['0', '5']);
    await press('PageUp', ['8', '0']);
    await press('PageDown', ['0', '5']);
    await press('ArrowUp', ['1', '5']);

    // The minutes box borrows from and carries into the hours.
    await minutes.focus();
    await press('Home', ['1', '0']);
    await press('ArrowDown', ['0', '59']);
    await press('ArrowUp', ['1', '0']);
    await press('PageUp', ['1', '10']);
    await press('PageDown', ['1', '0']);
    await press('End', ['1', '59']);
    await press('ArrowUp', ['2', '0']);
    await press('ArrowDown', ['1', '59']);

    // Nothing steps below 5 minutes.
    await hours.focus();
    await press('Home', ['0', '59']);
    await minutes.focus();
    await press('Home', ['0', '5']);
    await press('ArrowDown', ['0', '5']);

    // A typed duration past the longest steps only down.
    await hours.fill('9');
    await press('ArrowUp', ['9', '5']);
    await press('ArrowDown', ['8', '5']);

    // Typed minutes past an hour step from the whole duration, and an emptied
    // box steps from 0.
    await press('Home', ['0', '5']);
    await minutes.fill('90');
    await press('ArrowUp', ['1', '31']);
    await minutes.fill('');
    await press('ArrowUp', ['1', '1']);

    // Enter keeps the editor on Details, so the box still has the keyboard.
    await page.keyboard.press('Enter');
    await press('ArrowUp', ['1', '2']);
    await expect(minutes).toBeFocused();
    await expect(page.getByRole('slider')).toHaveAttribute(
      'aria-valuenow',
      '62'
    );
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
