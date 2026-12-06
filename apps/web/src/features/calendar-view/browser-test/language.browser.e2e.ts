import { expect, type Locator, type Page, test } from '@playwright/test';
import de from '../../../lib/i18n/locales/de';
import en from '../../../lib/i18n/locales/en';
import ja from '../../../lib/i18n/locales/ja';

type Calendar = typeof en.calendar;
type Label = {
  [K in keyof Calendar]: Calendar[K] extends string ? K : never;
}[keyof Calendar];

const LANGUAGES = [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
];

/** The organizer's header actions, on the popover and the phone sheet. */
const HEADER_ACTIONS = [
  'copyEvent',
  'downloadIcs',
  'forwardByEmail',
  'detailsEditEvent',
  'deleteEvent',
  'closeEventDetails',
] as const satisfies Label[];

/** The guest list's and the RSVP row's controls. */
const BODY_ACTIONS = [
  'copyGuestEmails',
  'emailGuests',
  'replyYes',
  'replyMaybe',
  'replyNo',
] as const satisfies Label[];

async function openDetails(page: Page, query: string, closeLabel: string) {
  await page.goto(`/?${query}`);
  await page
    .getByRole('button', { name: 'Planning review', exact: true })
    .click();
  const details = page.getByRole('dialog', { name: 'Planning review' });
  // The close button is labelled once the language's messages have loaded.
  await expect(
    details.getByRole('button', { name: closeLabel, exact: true })
  ).toBeVisible();
  return details;
}

/** Fails while any of `keys` still names a button in English. */
async function expectNoEnglishButtons(scope: Locator, keys: readonly Label[]) {
  for (const key of keys) {
    await expect(
      scope.getByRole('button', { name: en.calendar[key], exact: true })
    ).toHaveCount(0);
  }
}

for (const { locale, messages } of LANGUAGES) {
  const words = { ...en.calendar, ...messages.calendar };
  const count = (key: 'attendeeCount', n: number) => {
    const forms: Record<string, string> = words[key];
    const form = forms[new Intl.PluralRules(locale).select(n)] ?? forms.other;
    return form.replace('{{count}}', String(n));
  };

  test.describe(`event details in ${locale}`, () => {
    test.use({ locale });

    // Class web-cal-interface-language: when this fails, event details show
    // English labels ("Organizer", "Going?", "Delete event") beside dates and
    // views in the interface language.
    test('speak the interface language', async ({ page }) => {
      const details = await openDetails(
        page,
        'guests=add',
        words.closeEventDetails
      );
      for (const key of [...HEADER_ACTIONS, ...BODY_ACTIONS]) {
        await expect(
          details.getByRole('button', { name: words[key], exact: true })
        ).toBeVisible();
      }
      await expectNoEnglishButtons(details, [
        ...HEADER_ACTIONS,
        ...BODY_ACTIONS,
        'addGuestsAction',
      ]);
      await expect(
        details.getByText(words.going, { exact: true })
      ).toBeVisible();
      await expect(
        details.getByText(words.organizer, { exact: true }).first()
      ).toBeVisible();
      await expect(
        details.getByText(count('attendeeCount', 3), { exact: true })
      ).toBeVisible();
      for (const english of [
        en.calendar.going,
        en.calendar.organizer,
        '3 attendees',
      ]) {
        await expect(details.getByText(english, { exact: true })).toHaveCount(
          0
        );
      }
    });

    // Class web-cal-interface-language: when this fails, the delete
    // confirmation asks in English, or keeps English Cancel and Delete.
    test('ask to delete in the interface language', async ({ page }) => {
      const details = await openDetails(page, '', words.closeEventDetails);
      await details
        .getByRole('button', { name: words.deleteEvent, exact: true })
        .click();
      const confirm = page.getByRole('dialog', { name: words.deleteEvent });
      await expect(
        confirm.getByText(
          words.deleteEventPromptGuests.replace('{{title}}', 'Planning review'),
          { exact: true }
        )
      ).toBeVisible();
      for (const label of [messages.common.cancel, messages.common.delete]) {
        await expect(
          confirm.getByRole('button', { name: label, exact: true })
        ).toBeVisible();
      }
      for (const english of ['Cancel', 'Delete']) {
        await expect(
          confirm.getByRole('button', { name: english, exact: true })
        ).toHaveCount(0);
      }
    });

    // Class web-cal-interface-language: when this fails, a guest editor
    // opened from event details keeps English labels.
    test('add guests in the interface language', async ({ page }) => {
      const details = await openDetails(
        page,
        'guests=add',
        words.closeEventDetails
      );
      await details
        .getByRole('button', { name: words.addGuestsAction, exact: true })
        .click();
      const editor = page.getByRole('dialog', { name: words.addGuestsAction });
      await expect(
        editor.getByPlaceholder(words.guestSearchPlaceholder)
      ).toBeVisible();
      await editor.getByRole('option', { name: 'Avery Park' }).click();
      await expect(
        editor.getByRole('list', { name: words.detailsNewGuests })
      ).toBeVisible();
      await expect(
        editor.getByRole('button', { name: words.sendInvitations, exact: true })
      ).toBeVisible();
      await expect(
        editor.getByText(words.optionalGuest, { exact: true })
      ).toBeVisible();
      await expectNoEnglishButtons(editor, ['sendInvitations']);
      await expect(editor.getByPlaceholder('Add guests...')).toHaveCount(0);
    });

    // Class web-cal-interface-language: when this fails, a guest who may not
    // invite others forwards in English. The details explain no restriction.
    test('forward an invitation in the interface language', async ({
      page,
    }) => {
      const details = await openDetails(
        page,
        'guests=forward',
        words.closeEventDetails
      );
      await expect(
        details.getByText(words.guestInvitesRestrictedForward, { exact: true })
      ).toHaveCount(0);
      await details
        .getByRole('button', { name: words.forwardInvitation, exact: true })
        .click();
      const editor = page.getByRole('dialog', {
        name: words.forwardInvitation,
      });
      await expect(
        editor.getByText(words.forwardNote, { exact: true })
      ).toBeVisible();
      await expect(
        editor.getByRole('button', { name: words.forward, exact: true })
      ).toBeVisible();
      await expectNoEnglishButtons(editor, ['forward']);
    });
  });
}
