import { expect, test } from '@playwright/test';
import { answerCalendar } from './calendar-routes';
import { expectNoEnglish, LANGUAGES, wordsIn } from './language';
import { openFixture } from './serve-from-node';

const fill = (message: string, values: Record<string, string>) =>
  message.replace(/\{\{(\w+)\}\}/g, (_, name: string) => values[name] ?? '');

/** Every message the checks below read from the dialog. */
const COPY_AVAILABILITY_LABELS = [
  'copyAvailability',
  'copyAvailabilitySettings',
  'copyAvailabilityExcludeWeekends',
  'copyAvailabilityClose',
  'copyAvailabilityToday',
  'copyAvailabilityThisWeek',
  'copyAvailabilityNext7Days',
  'copyAvailabilityNext14Days',
  'copyAvailabilityForRange',
  'copyAvailabilityRangeCopied',
  'copyAvailabilityCopiedStatus',
  'copyAvailabilityStartTime',
  'copyAvailabilityEndTime',
  'wheelHour',
] as const;

for (const { locale, messages } of LANGUAGES) {
  const { calendar } = wordsIn(messages);
  const ranges = [
    calendar.copyAvailabilityToday,
    calendar.copyAvailabilityThisWeek,
    calendar.copyAvailabilityNext7Days,
    calendar.copyAvailabilityNext14Days,
  ];

  test.describe(`Copy availability in ${locale}`, () => {
    test.use({
      locale,
      timezoneId: 'America/New_York',
      permissions: ['clipboard-read', 'clipboard-write'],
    });

    // Class web-cal-interface-language: when this fails, a label reads in
    // English, which the checks below then expect.
    test('has a message of its own for every label the checks read', () => {
      for (const key of COPY_AVAILABILITY_LABELS)
        expect(messages.calendar, key).toHaveProperty(key);
    });

    // Class web-cal-interface-language: when this fails, the dialog the
    // calendar's Copy availability opens reads English in a translated
    // calendar, or the text it copies, which is pasted elsewhere, changed.
    test('speaks the interface language, and copies the same text', async ({
      page,
    }) => {
      await page.clock.setFixedTime(new Date('2026-12-01T14:00:00Z'));
      await answerCalendar(page, { events: [] });
      await openFixture(page, '/copy-availability.html');
      const dialog = page.getByRole('dialog');
      await expect(
        dialog.getByText(calendar.copyAvailability, { exact: true })
      ).toBeVisible();
      await expect(
        dialog.getByText(calendar.copyAvailabilitySettings, { exact: true })
      ).toBeVisible();
      await expect(
        dialog.getByRole('switch', {
          name: calendar.copyAvailabilityExcludeWeekends,
        })
      ).toBeVisible();
      await expect(
        dialog.getByRole('button', {
          name: calendar.copyAvailabilityClose,
          exact: true,
        })
      ).toBeVisible();
      for (const range of ranges)
        await expect(
          dialog.getByRole('button', {
            name: fill(calendar.copyAvailabilityForRange, { range }),
            exact: true,
          })
        ).toBeEnabled();
      await expectNoEnglish(dialog, messages);

      const today = ranges[0]!;
      await dialog
        .getByRole('button', {
          name: fill(calendar.copyAvailabilityForRange, { range: today }),
          exact: true,
        })
        .click();
      await expect(
        dialog.getByRole('button', {
          name: fill(calendar.copyAvailabilityRangeCopied, { range: today }),
          exact: true,
        })
      ).toBeVisible();
      await expect(dialog.getByRole('status')).toHaveText(
        calendar.copyAvailabilityCopiedStatus
      );
      await expectNoEnglish(dialog, messages);
      expect(await page.evaluate(() => navigator.clipboard.readText())).toMatch(
        /^My availability \(.+\):\n.+: .+ – .+/
      );
    });
  });

  test.describe(`Copy availability on a phone in ${locale}`, () => {
    test.use({
      locale,
      timezoneId: 'America/New_York',
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    // Class web-cal-interface-language: when this fails, a phone's start and
    // end times, or the wheels they open, read English in the dialog.
    test('names its times and their wheels in the interface language', async ({
      page,
    }) => {
      await page.clock.setFixedTime(new Date('2026-12-01T14:00:00Z'));
      await answerCalendar(page, { events: [] });
      await openFixture(page, '/copy-availability.html');
      expect(await page.evaluate(() => window.innerWidth)).toBe(390);
      const dialog = page.getByRole('dialog');
      await dialog
        .getByRole('button', {
          name: calendar.copyAvailabilityStartTime,
          exact: true,
        })
        .click();
      await expect(
        dialog.getByRole('spinbutton', {
          name: calendar.wheelHour,
          exact: true,
        })
      ).toBeVisible();
      await expect(
        dialog.getByText(calendar.copyAvailabilityEndTime, { exact: true })
      ).toBeVisible();
      await expectNoEnglish(dialog, messages);
    });
  });
}
