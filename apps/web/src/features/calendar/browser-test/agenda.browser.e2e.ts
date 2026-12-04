import { expect, type Page, test } from '@playwright/test';
import { openFixture } from './serve-from-node';

const WORDINGS = [
  {
    locale: 'en-US',
    allDay: 'All day',
    untitled: '(Untitled)',
    untitledTask: 'Untitled task',
    noEvents: 'No events',
    dayEvents: 'Day events',
    create: 'Create event on selected day',
  },
  {
    locale: 'de-DE',
    allDay: 'Ganztägig',
    untitled: '(Ohne Titel)',
    untitledTask: 'Aufgabe ohne Titel',
    noEvents: 'Keine Termine',
    dayEvents: 'Termine des Tages',
    create: 'Termin am ausgewählten Tag erstellen',
  },
  {
    locale: 'ja-JP',
    allDay: '終日',
    untitled: '（無題）',
    untitledTask: '無題のタスク',
    noEvents: '予定はありません',
    dayEvents: 'この日の予定',
    create: '選択した日に予定を作成',
  },
];

/** English words Agenda and the day sheet show for untitled and empty days. */
const ENGLISH = /All day|Untitled|No events/;

/** The text a surface shows, read the way a person sees it. */
async function shownText(page: Page, selector: string) {
  return page.locator(selector).first().innerText();
}

for (const words of WORDINGS) {
  test.describe(`Agenda and the phone Month day sheet in ${words.locale}`, () => {
    test.use({ locale: words.locale });

    // Class web-cal-interface-language: when this fails, Agenda or the phone
    // Month day sheet mixes languages: a date or "All day" in the interface
    // language beside English "(Untitled)", "Untitled task" or "No events".
    test('Agenda rows speak one language', async ({ page }) => {
      await openFixture(page, '/agenda.html');
      const agenda = page.getByRole('region', { name: 'Agenda' });
      await expect(agenda.getByText(words.untitled)).toHaveCount(1);
      await expect(agenda.getByText(words.untitledTask)).toHaveCount(2);
      await expect(agenda.getByText(words.allDay, { exact: true })).toHaveCount(
        3
      );
      if (words.locale !== 'en-US')
        expect(
          await shownText(page, 'section[aria-label="Agenda"]')
        ).not.toMatch(ENGLISH);
    });

    test('the day sheet speaks one language', async ({ page }) => {
      await openFixture(page, '/agenda.html');
      const sheet = page.getByRole('dialog');
      await expect(sheet).toHaveAttribute('aria-label', words.dayEvents);
      await expect(
        sheet.getByRole('button', { name: words.create })
      ).toBeVisible();
      await expect(sheet.getByText(words.untitled)).toBeVisible();
      await expect(sheet.getByText(words.untitledTask)).toBeVisible();
      if (words.locale !== 'en-US')
        expect(await shownText(page, '[role="dialog"]')).not.toMatch(ENGLISH);
    });

    test('an empty day in the day sheet speaks one language', async ({
      page,
    }) => {
      await openFixture(page, '/agenda.html?empty');
      const sheet = page.getByRole('dialog');
      await expect(sheet.getByText(words.noEvents)).toBeVisible();
      if (words.locale !== 'en-US')
        expect(await shownText(page, '[role="dialog"]')).not.toMatch(ENGLISH);
    });
  });
}
