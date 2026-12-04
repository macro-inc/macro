import { expect, type Page, test } from '@playwright/test';
import type { PartialDictionary } from '../../../../lib/i18n/dictionary';
import de from '../../../../lib/i18n/locales/de';
import en from '../../../../lib/i18n/locales/en';
import ja from '../../../../lib/i18n/locales/ja';
import { CALENDAR_HEADER_BROWSER_PORT } from './port';

const ORIGIN = `http://127.0.0.1:${CALENDAR_HEADER_BROWSER_PORT}`;

// A cold dev server takes most of a minute to serve the first load.
test.describe.configure({ timeout: 120_000 });

const LANGUAGES = [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
];

/** Every message the checks below read from the time-zone prompt. */
const TIME_ZONE_LABELS = [
  'timeZoneTitle',
  'timeZoneContent',
  'timeZoneAction',
  'notNow',
] as const;

/** Every message the checks below read from the notifications prompt. */
const NOTIFICATION_LABELS = [
  'promptTitle',
  'promptContent',
  'promptAction',
  'promptNotNow',
  'blocked',
] as const;

/** Every message the checks below read from the "Enable calendar" prompt. */
const CALENDAR_LABELS = ['enableTitle', 'enableAction', 'notNow'] as const;

/** Every message the checks below read from the turn-off confirmation. */
const TURN_OFF_LABELS = [
  'turnOffTitle',
  'turnOffDescription',
  'turnOffConfirm',
  'turnOffFailed',
] as const;

const fill = (message: string, values: Record<string, string>) =>
  message.replace(/\{\{(\w+)\}\}/g, (_, name: string) => values[name] ?? '');

for (const { locale, messages } of LANGUAGES) {
  const zone = { ...en.calendarPrompt, ...messages.calendarPrompt };
  const inbox = { ...en.notificationsInbox, ...messages.notificationsInbox };
  const calendar = { ...en.calendar, ...messages.calendar };
  const cancel = messages.common.cancel ?? en.common.cancel;

  test.describe(`the calendar's prompts in ${locale}`, () => {
    test.use({
      locale,
      timezoneId: 'Asia/Tokyo',
      viewport: { width: 1280, height: 800 },
    });

    // Class web-cal-interface-language: when this fails, a prompt reads in
    // English, which the checks below then expect.
    test('have a message of their own for every label the checks read', () => {
      for (const key of [...TIME_ZONE_LABELS, ...CALENDAR_LABELS])
        expect(messages.calendarPrompt, key).toHaveProperty(key);
      for (const key of NOTIFICATION_LABELS)
        expect(messages.notificationsInbox, key).toHaveProperty(key);
      for (const key of TURN_OFF_LABELS)
        expect(messages.calendar, key).toHaveProperty(key);
      expect(messages.common, 'cancel').toHaveProperty('cancel');
    });

    // Class web-cal-interface-language: when this fails, the time-zone
    // prompt's Not now reads English under its translated question.
    test('the time-zone prompt asks in the interface language', async ({
      page,
    }) => {
      await page.goto(`${ORIGIN}/prompts.html?prompt=time-zone`);
      const places = { device: 'Tokyo', current: 'New York' };
      const prompt = page.getByText(zone.timeZoneTitle, { exact: true });
      await expect(prompt).toBeVisible();
      await expect(
        page.getByText(fill(zone.timeZoneContent, places), { exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('button', {
          name: fill(zone.timeZoneAction, places),
          exact: true,
        })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: zone.notNow, exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('button', {
          name: en.calendarPrompt.notNow,
          exact: true,
        })
      ).toHaveCount(0);
    });

    // Class web-cal-interface-language: when this fails, the notifications
    // prompt, or what it says when the browser refuses, reads in English.
    test('the notifications prompt asks, and says it was refused, in the interface language', async ({
      page,
    }) => {
      await page.goto(`${ORIGIN}/prompts.html?prompt=notifications`);
      await expect(
        page.getByText(inbox.promptTitle, { exact: true })
      ).toBeVisible();
      await expect(
        page.getByText(inbox.promptContent, { exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: inbox.promptNotNow, exact: true })
      ).toBeVisible();
      for (const english of [
        en.notificationsInbox.promptTitle,
        en.notificationsInbox.promptContent,
      ])
        await expect(page.getByText(english, { exact: true })).toHaveCount(0);
      for (const english of [
        en.notificationsInbox.promptAction,
        en.notificationsInbox.promptNotNow,
      ])
        await expect(
          page.getByRole('button', { name: english, exact: true })
        ).toHaveCount(0);

      await page
        .getByRole('button', { name: inbox.promptAction, exact: true })
        .click();
      await expect(
        page.getByText(inbox.blocked, { exact: true })
      ).toBeVisible();
      await expect(
        page.getByText(en.notificationsInbox.blocked, { exact: true })
      ).toHaveCount(0);
    });

    // Class web-cal-interface-language: when this fails, turning a calendar
    // off from the calendar asks, or fails, in English.
    test('turning a calendar off asks and fails in the interface language', async ({
      page,
    }) => {
      await page.route(
        (url) => url.origin !== ORIGIN,
        (route) => route.abort()
      );
      await page.goto(`${ORIGIN}/prompts.html?prompt=turn-off`);
      const dialog = page.getByRole('dialog', {
        name: calendar.turnOffTitle,
        exact: true,
      });
      await expect(dialog).toBeVisible();
      await expect(dialog).toContainText(
        fill(calendar.turnOffDescription, { email: 'viewer@example.com' })
      );
      await expect(
        dialog.getByRole('button', { name: cancel, exact: true })
      ).toBeVisible();
      for (const english of [en.calendar.turnOffConfirm, en.common.cancel])
        await expect(
          dialog.getByRole('button', { name: english, exact: true })
        ).toHaveCount(0);
      await dialog
        .getByRole('button', { name: calendar.turnOffConfirm, exact: true })
        .click();
      await expect(
        page.getByText(calendar.turnOffFailed, { exact: true })
      ).toBeVisible();
    });

    // Settings → Email isn't translated yet, so its turn-off confirmation
    // stays English.
    test('turning a calendar off from Settings → Email asks and fails in English', async ({
      page,
    }) => {
      await page.route(
        (url) => url.origin !== ORIGIN,
        (route) => route.abort()
      );
      await page.goto(`${ORIGIN}/prompts.html?prompt=turn-off&english`);
      const dialog = page.getByRole('dialog', {
        name: en.calendar.turnOffTitle,
        exact: true,
      });
      await expect(dialog).toContainText(
        fill(en.calendar.turnOffDescription, { email: 'viewer@example.com' })
      );
      await expect(
        dialog.getByRole('button', { name: en.common.cancel, exact: true })
      ).toBeVisible();
      await dialog
        .getByRole('button', { name: en.calendar.turnOffConfirm, exact: true })
        .click();
      await expect(
        page.getByText(en.calendar.turnOffFailed, { exact: true })
      ).toBeVisible();
    });
  });
}

const PLACES = { device: 'Tokyo', current: 'New York' };

/** Each prompt's title and buttons, as a language's messages word them. */
const PROMPT_WORDS = [
  {
    name: 'Enable calendar',
    query: 'prompt=calendar&viewer',
    words: (messages: PartialDictionary) => {
      const zone = { ...en.calendarPrompt, ...messages.calendarPrompt };
      return [zone.enableTitle, zone.notNow, zone.enableAction];
    },
  },
  {
    name: 'notifications',
    query: 'prompt=notifications',
    words: (messages: PartialDictionary) => {
      const inbox = {
        ...en.notificationsInbox,
        ...messages.notificationsInbox,
      };
      return [inbox.promptTitle, inbox.promptNotNow, inbox.promptAction];
    },
  },
  {
    name: 'time-zone',
    query: 'prompt=time-zone',
    words: (messages: PartialDictionary) => {
      const zone = { ...en.calendarPrompt, ...messages.calendarPrompt };
      return [
        zone.timeZoneTitle,
        zone.notNow,
        fill(zone.timeZoneAction, PLACES),
      ];
    },
  },
] as const;

/** The prompt's title, then its buttons, read in `words`, and none in `others`. */
async function expectWords(
  page: Page,
  [title, ...buttons]: readonly string[],
  others: readonly string[]
) {
  await expect(page.getByText(title!, { exact: true })).toBeVisible();
  for (const name of buttons)
    await expect(page.getByRole('button', { name, exact: true })).toBeVisible();
  for (const other of others.filter(
    (word) => ![title, ...buttons].includes(word)
  ))
    await expect(page.getByText(other, { exact: true })).toHaveCount(0);
}

for (const { name, query, words } of PROMPT_WORDS) {
  test.describe(`the calendar's ${name} prompt while the language changes`, () => {
    test.use({
      locale: 'de-DE',
      timezoneId: 'Asia/Tokyo',
      viewport: { width: 1280, height: 800 },
    });

    // Class web-cal-interface-language: when this fails, a prompt that opened
    // before the German messages arrived keeps an English title and buttons
    // over a German message, as on a slow first load.
    test('reads German once the messages arrive', async ({ page }) => {
      let release: () => void = () => undefined;
      const released = new Promise<void>((resolve) => {
        release = resolve;
      });
      await page.route(/\/lib\/i18n\/locales\/de\.ts/, async (route) => {
        await released;
        await route.fallback();
      });
      await page.goto(`${ORIGIN}/prompts.html?${query}&late`);
      await expectWords(page, words(en), []);
      release();
      await expectWords(page, words(de), words(en));
    });

    // Class web-cal-interface-language: when this fails, a prompt keeps the
    // language it opened in after the interface switches, as when the
    // account's language loads after the device's.
    test('follows a switch to Japanese while it is open', async ({ page }) => {
      await page.goto(`${ORIGIN}/prompts.html?${query}`);
      await expectWords(page, words(de), words(en));
      await page.evaluate(() =>
        (
          window as unknown as { setInterfaceLanguage: (next: 'ja') => void }
        ).setInterfaceLanguage('ja')
      );
      await expectWords(page, words(ja), words(de));
    });
  });
}
