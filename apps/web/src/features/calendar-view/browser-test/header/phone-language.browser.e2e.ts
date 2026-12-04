import { expect, test } from '@playwright/test';
import de from '../../../../lib/i18n/locales/de';
import en from '../../../../lib/i18n/locales/en';
import ja from '../../../../lib/i18n/locales/ja';
import { CALENDAR_HEADER_BROWSER_PORT } from './port';

const ORIGIN = `http://127.0.0.1:${CALENDAR_HEADER_BROWSER_PORT}`;

// A cold dev server takes most of a minute to serve the header's first load.
test.describe.configure({ timeout: 120_000 });

type Calendar = typeof en.calendar;
type Label = {
  [K in keyof Calendar]: Calendar[K] extends string ? K : never;
}[keyof Calendar];

const LANGUAGES = [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
];

/** Every message the checks below read from the phone header and its month sheet. */
const PHONE_HEADER_LABELS = [
  'chooseMonth',
  'goToToday',
  'searchEvents',
  'wheelMonth',
  'wheelYear',
  'today',
] as const satisfies Label[];

for (const { locale, messages } of LANGUAGES) {
  const words = { ...en.calendar, ...messages.calendar };

  test.describe(`the phone calendar header in ${locale}`, () => {
    test.use({
      locale,
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    // Class web-cal-interface-language: when this fails, a phone header
    // label reads in English, which the checks below then expect.
    test('has a message of its own for every label the checks read', () => {
      for (const key of PHONE_HEADER_LABELS)
        expect(messages.calendar, key).toHaveProperty(key);
    });

    // Class web-cal-interface-language: when this fails, the phone header or
    // its month sheet reads English beside the translated month.
    test('names the month, Today and Search, and the month sheet, in the interface language', async ({
      page,
    }) => {
      await page.goto(`${ORIGIN}/?width=390`);
      const pane = page.locator('[data-fixture-pane="header"]');
      const name = (key: Label) => ({ name: words[key], exact: true });
      const english = (key: Label) => ({ name: en.calendar[key], exact: true });

      await expect(pane.getByRole('button', name('goToToday'))).toBeVisible();
      await expect(
        pane.getByRole('button', name('searchEvents'))
      ).toBeVisible();
      const month = pane.getByRole('button', name('chooseMonth'));
      await expect(month).toBeVisible();
      for (const key of ['goToToday', 'searchEvents', 'chooseMonth'] as const)
        await expect(pane.getByRole('button', english(key))).toHaveCount(0);

      await month.tap();
      const sheet = page.getByRole('dialog', name('chooseMonth'));
      await expect(sheet).toBeVisible();
      const wheels = sheet.getByRole('group', name('chooseMonth'));
      for (const key of ['wheelMonth', 'wheelYear'] as const) {
        await expect(wheels.getByRole('spinbutton', name(key))).toBeVisible();
        await expect(wheels.getByRole('spinbutton', english(key))).toHaveCount(
          0
        );
      }
      await expect(
        sheet.getByRole('button', { name: words.today, exact: true })
      ).toBeVisible();
      await expect(
        sheet.getByRole('button', { name: en.calendar.today, exact: true })
      ).toHaveCount(0);
    });
  });
}
