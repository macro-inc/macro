import { expect, test } from '@playwright/test';
import de from '../../../../lib/i18n/locales/de';
import en from '../../../../lib/i18n/locales/en';
import ja from '../../../../lib/i18n/locales/ja';
import { CALENDAR_HEADER_BROWSER_PORT } from './port';

const ORIGIN = `http://127.0.0.1:${CALENDAR_HEADER_BROWSER_PORT}`;

// A cold dev server takes most of a minute to serve the sidebar's first load.
test.describe.configure({ timeout: 120_000 });

type Calendar = typeof en.calendar;
type Label = {
  [K in keyof Calendar]: Calendar[K] extends string ? K : never;
}[keyof Calendar];

const LANGUAGES = [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
];

const SECTIONS = [
  'bookingLinks',
  'upcomingEvents',
  'calendars',
] as const satisfies Label[];

const SETTINGS_MENU = [
  'settingsMenuDisplay',
  'settingsMenuShowWeekends',
  'settingsMenuWeekStartsOn',
  'settingsMenuTimeFormat',
  'settingsMenuAccounts',
] as const satisfies Label[];

/** Every calendar message the checks below read from the sidebar. */
const SIDEBAR_LABELS = [
  'navigation',
  'watchTutorial',
  'settingsMenuLabel',
  'upcomingNow',
  'upcomingAllDay',
  'upcomingDayTime',
  'tomorrow',
  ...SECTIONS,
  ...SETTINGS_MENU,
] as const satisfies Label[];

const escapeRegExp = (text: string) =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

for (const { locale, messages } of LANGUAGES) {
  const words = { ...en.calendar, ...messages.calendar };
  const nav = { ...en.nav, ...messages.nav };

  test.describe(`the desktop calendar sidebar in ${locale}`, () => {
    test.use({ locale, viewport: { width: 900, height: 900 } });

    // Class web-cal-interface-language: when this fails, a sidebar label
    // reads in English, which the checks below then expect.
    test('has a message of its own for every label the checks read', () => {
      for (const key of SIDEBAR_LABELS)
        expect(messages.calendar, key).toHaveProperty(key);
    });

    // Class web-cal-interface-language: when this fails, the sidebar's
    // sections and Settings read English beside the translated New and month.
    test('names its title, sections and Settings in the interface language', async ({
      page,
    }) => {
      await page.goto(`${ORIGIN}/sidebar.html`);
      const sidebar = page.getByRole('complementary', {
        name: words.navigation,
        exact: true,
      });
      await expect(
        sidebar.getByRole('heading', { name: nav.calendar, exact: true })
      ).toBeVisible();
      await expect(
        sidebar
          .getByRole('navigation', { name: words.watchTutorial, exact: true })
          .getByText(words.watchTutorial, { exact: true })
      ).toBeVisible();
      for (const key of SECTIONS)
        await expect(
          sidebar.getByRole('button', { name: words[key], exact: true })
        ).toBeVisible();
      for (const english of [
        en.nav.calendar,
        en.calendar.watchTutorial,
        ...SECTIONS.map((key) => en.calendar[key]),
      ])
        await expect(sidebar.getByText(english, { exact: true })).toHaveCount(
          0
        );

      const settings = sidebar.getByRole('button', {
        name: words.settingsMenuLabel,
        exact: true,
      });
      await expect(settings).toHaveText(nav.settings);
      await settings.click();
      const menu = page.getByRole('menu');
      for (const key of SETTINGS_MENU)
        await expect(menu.getByText(words[key], { exact: true })).toBeVisible();
      for (const key of SETTINGS_MENU)
        await expect(
          menu.getByText(en.calendar[key], { exact: true })
        ).toHaveCount(0);
    });

    // Class web-cal-interface-language: when this fails, an upcoming event
    // starts "Now", "Tomorrow" or "All day" in English.
    test('words when an upcoming event starts in the interface language', async ({
      page,
    }) => {
      await page.goto(`${ORIGIN}/sidebar.html`);
      await expect(
        page.getByRole('complementary', { name: words.navigation, exact: true })
      ).toBeVisible();
      const rows = await page.evaluate(() => {
        const now = new Date(2026, 8, 15, 10, 0);
        const event = (start: string, allDay = false) =>
          ({ start, allDay }) as Parameters<
            typeof window.calendarSidebar.upcomingEventWhen
          >[0];
        const when = (start: string, allDay?: boolean) =>
          window.calendarSidebar.upcomingEventWhen(
            event(start, allDay),
            now,
            '12-hour'
          );
        return {
          now: when(new Date(2026, 8, 15, 9, 30).toISOString()),
          tomorrow: when(new Date(2026, 8, 16, 15, 0).toISOString()),
          allDay: when('2026-09-18', true),
          allDayDate: new Intl.DateTimeFormat(navigator.language, {
            month: 'short',
            day: 'numeric',
          }).format(new Date(2026, 8, 18)),
        };
      });
      expect(rows.now).toBe(words.upcomingNow);
      const [before = '', after = ''] = words.upcomingDayTime
        .replace('{{day}}', words.tomorrow)
        .split('{{time}}');
      expect(rows.tomorrow).toMatch(
        new RegExp(`^${escapeRegExp(before)}.+${escapeRegExp(after)}$`)
      );
      expect(rows.allDay).toBe(
        words.upcomingAllDay.replace('{{day}}', rows.allDayDate)
      );
    });
  });
}
