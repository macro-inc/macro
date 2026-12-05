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

/** Each view the header switches to, and the arrows that page it. */
const VIEWS = [
  { view: 'dayGridMonth', previous: 'previousMonth', next: 'nextMonth' },
  { view: 'timeGridWeek', previous: 'previousWeek', next: 'nextWeek' },
  { view: 'timeGridDay', previous: 'previousDay', next: 'nextDay' },
  { view: 'agenda', previous: 'previousWeek', next: 'nextWeek' },
] as const satisfies { view: string; previous: Label; next: Label }[];

const VIEW_TABS = [
  'viewDay',
  'viewWeek',
  'viewMonth',
  'viewAgenda',
] as const satisfies Label[];

const FILTER_MENU = [
  'searchIn',
  'searchStatus',
  'searchOrganizer',
  'searchAttendee',
] as const satisfies Label[];

/** Every message the checks below read from the header. */
const HEADER_LABELS = [
  'goToToday',
  'today',
  'viewLabel',
  'createMenu',
  'searchEvents',
  'searchFilters',
  ...VIEWS.flatMap(({ previous, next }) => [previous, next]),
  ...VIEW_TABS,
  ...FILTER_MENU,
] as const satisfies Label[];

for (const { locale, messages } of LANGUAGES) {
  const words = { ...en.calendar, ...messages.calendar };
  /** The keys whose translation differs from English, so English shows they are untranslated. */
  const translated = (keys: readonly Label[]) =>
    keys.filter((key) => words[key] !== en.calendar[key]);

  test.describe(`the desktop calendar header in ${locale}`, () => {
    test.use({ locale, viewport: { width: 1600, height: 600 } });

    // Class web-cal-interface-language: when this fails, the header shows
    // English Today, view names or arrows beside the translated month.
    test('names Today, the arrows, the views, New and Search in the interface language', async ({
      page,
    }) => {
      // A message missing from the language reads in English, which the
      // checks below would then expect.
      for (const key of HEADER_LABELS)
        expect(messages.calendar, key).toHaveProperty(key);

      await page.goto(`${ORIGIN}/?width=1400`);
      const pane = page.locator('[data-fixture-pane="header"]');
      const today = pane.getByRole('button', {
        name: words.goToToday,
        exact: true,
      });
      await expect(today).toBeVisible();
      await expect(today).toHaveText(words.today);

      for (const { view, previous, next } of VIEWS) {
        await page.evaluate((period) => {
          window.calendarHeader.setView(period);
        }, view);
        for (const key of [previous, next])
          await expect(
            pane.getByRole('button', { name: words[key], exact: true })
          ).toBeVisible();
        for (const key of translated([previous, next]))
          await expect(
            pane.getByRole('button', { name: en.calendar[key], exact: true })
          ).toHaveCount(0);
      }

      const tabs = pane.getByRole('radiogroup', {
        name: words.viewLabel,
        exact: true,
      });
      for (const key of VIEW_TABS)
        await expect(
          tabs.getByRole('radio', { name: words[key], exact: true })
        ).toHaveCount(1);
      for (const key of translated(VIEW_TABS))
        await expect(
          tabs.getByRole('radio', { name: en.calendar[key], exact: true })
        ).toHaveCount(0);

      await expect(
        pane.getByRole('button', { name: words.createMenu, exact: true })
      ).toBeVisible();
      await expect(
        pane.getByRole('searchbox', { name: words.searchEvents, exact: true })
      ).toBeVisible();

      await pane
        .getByRole('button', { name: words.searchFilters, exact: true })
        .click();
      const menu = page.getByRole('menu');
      for (const key of FILTER_MENU)
        await expect(
          menu.getByRole('menuitem', { name: words[key], exact: true })
        ).toBeVisible();
      for (const key of translated(FILTER_MENU))
        await expect(
          menu.getByRole('menuitem', { name: en.calendar[key], exact: true })
        ).toHaveCount(0);
    });
  });
}
