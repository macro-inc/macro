import { expect, type Page, test } from '@playwright/test';
import de from '../../../lib/i18n/locales/de';
import en from '../../../lib/i18n/locales/en';
import ja from '../../../lib/i18n/locales/ja';

async function confirmAndRecover(page: Page) {
  await page.goto('/?calendar-replacement');
  await page
    .getByRole('button', { name: 'Replace event…', exact: true })
    .click();
  await expect(page.getByRole('dialog')).toBeVisible();
  // The preview shows the unsaved edits the replacement carries.
  await expect(
    page.getByText('Weekly review, moved', { exact: true })
  ).toBeVisible();
  await expect(page.getByTestId('replacement-actions')).toHaveText(
    'preview:Weekly review, moved'
  );
  const confirm = page.getByRole('button', {
    name: 'Replace event',
    exact: true,
  });
  await expect(confirm).toBeDisabled();
  await expect(
    page.getByText('Entire recurring series', { exact: true })
  ).toBeVisible();
  await page
    .getByRole('checkbox', {
      name: 'I understand this cancels the old invitation and sends a new one.',
    })
    .check();
  await confirm.click();
  await expect(page.getByRole('alert')).toContainText('interrupted');
  await page.getByRole('button', { name: 'Close', exact: true }).click();
  // Reopening asks how the confirmed operation is doing instead of
  // preparing another.
  await page
    .getByRole('button', { name: 'Replace event…', exact: true })
    .click();
  await expect(
    page
      .getByRole('dialog')
      .getByRole('status')
      .filter({ hasText: 'Replacement complete' })
  ).toBeVisible();
  await expect(page.getByTestId('replacement-actions')).toHaveText(
    'preview:Weekly review, moved,confirm:saved-operation,check:saved-operation'
  );
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
}
test('replacement explicitly confirms cancellation and recovers the same operation', async ({
  page,
}) => {
  await confirmAndRecover(page);
});
test.describe('mobile replacement confirmation', () => {
  test.use({ viewport: { width: 390, height: 780 }, hasTouch: true });
  test('preserves the warning and recovery controls on a small screen', async ({
    page,
  }) => {
    await confirmAndRecover(page);
  });
});

for (const { locale, messages } of [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
]) {
  const words = { ...en.calendar, ...messages.calendar };
  const notice = () => {
    const forms: Record<string, string> = words.replacementNoticeNoMeeting;
    const form = forms[new Intl.PluralRules(locale).select(3)] ?? forms.other;
    return form.replace('{{count}}', '3');
  };
  test.describe(`replacement confirmation in ${locale}`, () => {
    test.use({ locale });

    // Class web-cal-interface-language: when this fails, the Replace Outlook
    // event dialog explains, asks and reports failures in English whatever
    // the interface language.
    test('speaks the interface language', async ({ page }) => {
      await page.goto('/?calendar-replacement');
      await page
        .getByRole('button', { name: 'Replace event…', exact: true })
        .click();
      const dialog = page.getByRole('dialog', {
        name: words.replaceOutlookEvent,
      });
      await expect(dialog).toBeVisible();
      await expect(
        dialog.getByText(words.replacementSeries, { exact: true })
      ).toBeVisible();
      await expect(dialog.getByText(notice(), { exact: true })).toBeVisible();
      await dialog
        .getByRole('checkbox', { name: words.replacementUnderstand })
        .check();
      await dialog
        .getByRole('button', { name: words.replaceEvent, exact: true })
        .click();
      await expect(dialog.getByRole('alert')).toContainText(
        words.replacementConfirmFailed
      );
      for (const english of [
        en.calendar.replacementSeries,
        en.calendar.replacementConfirmFailed,
      ]) {
        await expect(dialog.getByText(english, { exact: true })).toHaveCount(0);
      }
      await dialog
        .getByRole('button', { name: words.closeReplacement, exact: true })
        .click();
      await expect(dialog).toHaveCount(0);
    });
  });
}
