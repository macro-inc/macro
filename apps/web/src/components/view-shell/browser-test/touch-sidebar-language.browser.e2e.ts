import { expect, test } from '@playwright/test';
import de from '../../../lib/i18n/locales/de';
import en from '../../../lib/i18n/locales/en';
import ja from '../../../lib/i18n/locales/ja';

const LANGUAGES = [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
];

/** Every message the checks below read from the toggle and its sheet. */
const SHEET_LABELS = ['showSidebar', 'sidebar'] as const;

for (const { locale, messages } of LANGUAGES) {
  const words = { ...en.nav, ...messages.nav };

  test.describe(`the phone sidebar sheet in ${locale}`, () => {
    test.use({
      locale,
      viewport: { width: 390, height: 844 },
      hasTouch: true,
    });

    // Class web-cal-interface-language: when this fails, a label reads in
    // English, which the check below then expects.
    test('has a message of its own for its toggle and its name', () => {
      for (const key of SHEET_LABELS)
        expect(messages.nav, key).toHaveProperty(key);
    });

    // Class web-cal-interface-language: when this fails, a phone view's
    // translated header has an English Show sidebar opening an English sheet.
    test('names Show sidebar and the sheet it opens in the interface language', async ({
      page,
    }) => {
      test.setTimeout(120000);
      await page.goto(
        '/src/components/view-shell/browser-test/touch-sidebar.html?workspace&sheet-chrome'
      );
      const opener = page.getByRole('button', {
        name: words.showSidebar,
        exact: true,
      });
      await expect(opener).toBeVisible();
      await expect(
        page.getByRole('button', { name: en.nav.showSidebar, exact: true })
      ).toHaveCount(0);
      await opener.tap();
      await expect(
        page.getByRole('dialog', { name: words.sidebar, exact: true })
      ).toBeInViewport();
      await expect(
        page.getByRole('dialog', { name: en.nav.sidebar, exact: true })
      ).toHaveCount(0);
    });
  });
}
