import path from 'node:path';
import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/src/features/scheduling/browser-test/index.html';
const screenshots = process.env.SCHEDULING_SCREENSHOT_DIR;

async function capture(page: Page, name: string) {
  if (screenshots)
    await page.screenshot({ path: path.join(screenshots, `${name}.png`) });
}

async function openBookingPage(page: Page) {
  await page.goto(fixture);
  await page.getByRole('button', { name: 'Public booking page' }).click();
}

/** Opens an upcoming booking's receipt from its private link, as a new load. */
async function openReceiptLink(page: Page) {
  await page.goto(`${fixture}#receipt`);
  await page.reload();
}

/** The switch sits at the end of the brand's row, inside the page. */
async function expectBesideBrand(page: Page, brand: Locator, group: Locator) {
  const brandBox = await brand.boundingBox();
  const groupBox = await group.boundingBox();
  const width = page.viewportSize()?.width ?? 0;
  if (!brandBox || !groupBox) throw new Error('brand or switch not laid out');
  expect(groupBox.x).toBeGreaterThan(brandBox.x + brandBox.width);
  expect(groupBox.x + groupBox.width).toBeLessThanOrEqual(width);
  expect(
    Math.abs(
      groupBox.y + groupBox.height / 2 - (brandBox.y + brandBox.height / 2)
    )
  ).toBeLessThan(2);
}

/** Each option's height: its whole face, since the radio input inside is hidden. */
async function optionHeights(group: Locator) {
  return Promise.all(
    (await group.getByRole('radio').all()).map(
      async (radio) =>
        (await radio.locator('xpath=..').boundingBox())?.height ?? 0
    )
  );
}

/** A time next month, picked and booked as Grace Hopper. */
async function bookInEnglish(page: Page) {
  await page
    .getByRole('button', { name: /30 minute meeting/ })
    .first()
    .click();
  await page.getByRole('button', { name: 'Next month' }).click();
  await page.getByRole('gridcell', { name: /\b15, \d{4}$/ }).click();
  await page.getByRole('button', { name: /^2:00\sPM$/ }).click();
  await page.getByLabel('Name').fill('Grace Hopper');
  await page.getByLabel('Email address').fill('grace@example.com');
  await page.getByRole('button', { name: 'Confirm booking' }).click();
}

test.describe('an English browser', () => {
  test('shows no language switch', async ({ page }) => {
    await openBookingPage(page);
    await expect(page.getByText('Find a time to connect')).toBeVisible();
    await expect(page.getByRole('radio', { name: 'English' })).toHaveCount(0);
  });
});

test.describe('a German browser', () => {
  test.use({ locale: 'de-DE' });

  test('switches the booking page to English and back, beside the brand', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await openBookingPage(page);
    const german = page.getByRole('radiogroup', { name: 'Sprache' });
    await expect(german.getByRole('radio')).toHaveCount(2);
    await expect(page.getByRole('radio', { name: 'Deutsch' })).toBeChecked();
    await expect(page.getByText('Termin finden')).toBeVisible();
    await expectBesideBrand(
      page,
      page.getByRole('link', { name: 'Macro Terminplanung' }),
      german
    );
    await capture(page, 'language-desktop-german');

    await german.getByText('English', { exact: true }).click();
    const english = page.getByRole('radiogroup', { name: 'Language' });
    await expect(page.getByRole('radio', { name: 'English' })).toBeChecked();
    await expect(page.getByText('Find a time to connect')).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    // What the link's owner wrote stays as written.
    await expect(
      page.getByRole('heading', { name: 'Alex Morgan' })
    ).toBeVisible();
    await expect(
      page.getByRole('button', { name: /30 minute meeting/ }).first()
    ).toBeVisible();
    await capture(page, 'language-desktop-english');

    await english.getByText('Deutsch', { exact: true }).click();
    await expect(page.getByRole('radio', { name: 'Deutsch' })).toBeChecked();
    await expect(page.getByText('Termin finden')).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'de');
  });

  test('remembers English across a reload, onto the receipt, rescheduling and cancelling', async ({
    page,
  }) => {
    // The fixture's frame does not scroll, so the receipt gets a tall window.
    await page.setViewportSize({ width: 1280, height: 1400 });
    await openBookingPage(page);
    await page
      .getByRole('radiogroup', { name: 'Sprache' })
      .getByText('English', { exact: true })
      .click();

    await page.reload();
    await page.getByRole('button', { name: 'Public booking page' }).click();
    await expect(page.getByRole('radio', { name: 'English' })).toBeChecked();
    await expect(page.getByText('Find a time to connect')).toBeVisible();

    await bookInEnglish(page);
    await expect(
      page.getByRole('heading', { name: 'You’re booked' })
    ).toBeVisible();
    await expect(page.getByText(/\b15, \d{4} at 2:00\sPM$/)).toBeVisible();
    await page.getByRole('button', { name: 'Reschedule' }).click();
    await expect(
      page.getByRole('heading', { name: 'Choose a new time' })
    ).toBeVisible();
    await page.getByRole('button', { name: 'Keep current time' }).click();
    await page.getByRole('button', { name: 'Cancel booking' }).click();
    await page.getByRole('button', { name: 'Confirm cancellation' }).click();
    await expect(
      page.getByRole('heading', { name: 'Booking cancelled' })
    ).toBeVisible();

    await openReceiptLink(page);
    await expect(
      page.getByRole('heading', { name: 'You’re booked' })
    ).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Reschedule' })
    ).toBeVisible();

    // Leaving the booking pages gives the rest of the app German again.
    await page.getByRole('button', { name: 'Booking workspace' }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'de');
  });

  test('remembers going back to German onto the receipt', async ({ page }) => {
    await openBookingPage(page);
    const german = page.getByRole('radiogroup', { name: 'Sprache' });
    await german.getByText('English', { exact: true }).click();
    await page
      .getByRole('radiogroup', { name: 'Language' })
      .getByText('Deutsch', { exact: true })
      .click();

    await openReceiptLink(page);
    await expect(
      page.getByRole('heading', { name: 'Ihr Termin ist gebucht' })
    ).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Verschieben' })
    ).toBeVisible();
  });

  test('switches by keyboard, as one Tab stop', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await openBookingPage(page);
    const deutsch = page.getByRole('radio', { name: 'Deutsch' });
    const english = page.getByRole('radio', { name: 'English' });

    await page.getByRole('link', { name: 'Macro Terminplanung' }).focus();
    await page.keyboard.press('Tab');
    await expect(deutsch).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(english).toBeChecked();
    await expect(english).toBeFocused();
    await expect(page.getByText('Find a time to connect')).toBeVisible();
    await capture(page, 'language-keyboard');

    await page.keyboard.press('Shift+Tab');
    await expect(
      page.getByRole('link', { name: 'Macro Scheduling' })
    ).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(english).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(deutsch).not.toBeFocused();
    await expect(english).not.toBeFocused();

    await english.focus();
    await page.keyboard.press('ArrowLeft');
    await expect(deutsch).toBeChecked();
    await expect(deutsch).toBeFocused();
    await expect(page.getByText('Termin finden')).toBeVisible();

    await english.focus();
    await page.keyboard.press('Space');
    await expect(english).toBeChecked();
    await expect(page.getByText('Find a time to connect')).toBeVisible();
  });
});

test.describe('a German browser on a website', () => {
  test.use({ locale: 'de-DE' });

  test('keeps a framed booking page in German after choosing English elsewhere', async ({
    page,
  }) => {
    await openBookingPage(page);
    await page
      .getByRole('radiogroup', { name: 'Sprache' })
      .getByText('English', { exact: true })
      .click();
    await expect(page.getByText('Find a time to connect')).toBeVisible();

    await page.setContent(
      `<iframe src="${new URL(fixture, page.url()).href}" style="width:1000px;height:800px"></iframe>`
    );
    const framed = page.frameLocator('iframe');
    await framed.getByRole('button', { name: 'Public booking page' }).click();
    await expect(framed.getByText('Termin finden')).toBeVisible();
    await expect(framed.getByRole('radiogroup')).toHaveCount(0);
    await expect(framed.locator('html')).toHaveAttribute('lang', 'de');
  });
});

test.describe('a Traditional Chinese browser', () => {
  test.use({ locale: 'zh-TW' });

  test('names its side in Traditional Chinese', async ({ page }) => {
    await openBookingPage(page);
    await expect(page.getByRole('radio', { name: '繁體中文' })).toBeChecked();
    await expect(
      page.getByRole('radio', { name: 'English' })
    ).not.toBeChecked();
  });
});

for (const visitor of [
  { locale: 'de-DE', name: 'German', own: 'Deutsch', group: 'Sprache' },
  { locale: 'zh-CN', name: 'Chinese', own: '简体中文', group: '语言' },
]) {
  test.describe(`a ${visitor.name} browser on desktop`, () => {
    test.use({ locale: visitor.locale });

    test(`keeps the switch on the brand's row (${visitor.name}, desktop)`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 1280, height: 820 });
      await openBookingPage(page);
      const group = page.getByRole('radiogroup', { name: visitor.group });
      await expect(
        page.getByRole('radio', { name: visitor.own })
      ).toBeChecked();
      await expectBesideBrand(
        page,
        page.getByRole('link', { name: /^Macro / }),
        group
      );
      for (const height of await optionHeights(group))
        expect(height).toBeLessThan(44);
      await capture(page, `language-desktop-${visitor.name.toLowerCase()}`);
    });
  });

  test.describe(`a ${visitor.name} phone`, () => {
    test.use({ locale: visitor.locale, hasTouch: true, isMobile: true });

    test(`fits a finger beside the brand (${visitor.name}, phone)`, async ({
      page,
    }) => {
      // The fixture's frame does not scroll, so the phone gets a tall window.
      await page.setViewportSize({ width: 390, height: 1600 });
      await openBookingPage(page);
      expect(await page.evaluate(() => window.innerWidth)).toBe(390);
      const group = page.getByRole('radiogroup', { name: visitor.group });
      await expect(
        page.getByRole('radio', { name: visitor.own })
      ).toBeChecked();
      await expectBesideBrand(
        page,
        page.getByRole('link', { name: /^Macro / }),
        group
      );
      for (const height of await optionHeights(group))
        expect(height).toBeGreaterThanOrEqual(44);
      await capture(page, `language-phone-${visitor.name.toLowerCase()}`);

      await group.getByText('English', { exact: true }).tap();
      await expect(page.getByRole('radio', { name: 'English' })).toBeChecked();
      await expect(page.getByText('Find a time to connect')).toBeVisible();
    });
  });
}

test.describe('a Portuguese phone', () => {
  test.use({ locale: 'pt-PT', hasTouch: true, isMobile: true });

  test('moves a long language name under the brand, still at the end', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 1600 });
    await openBookingPage(page);
    const group = page.getByRole('radiogroup', { name: 'Idioma' });
    await expect(
      page.getByRole('radio', { name: 'Português (Portugal)' })
    ).toBeChecked();
    const brandBox = await page
      .getByRole('link', { name: /^Macro / })
      .boundingBox();
    const groupBox = await group.boundingBox();
    if (!brandBox || !groupBox) throw new Error('brand or switch not laid out');
    expect(groupBox.y).toBeGreaterThanOrEqual(brandBox.y + brandBox.height);
    expect(groupBox.x + groupBox.width).toBeLessThanOrEqual(390 - 16 + 0.5);
    expect(groupBox.x + groupBox.width).toBeGreaterThan(390 - 16 - 2);
    await capture(page, 'language-phone-portuguese');
  });
});
