import { expect, type Page, test } from '@playwright/test';
import { answerCalendar, outlookCalendar } from './calendar-routes';
import { openFixture } from './serve-from-node';
import { VIEWER_ID } from './stubs/user-context';

/** The viewer's only inbox, its import finished. */
const inbox = (overrides: Record<string, unknown> = {}) => ({
  id: 'link-1',
  macro_id: VIEWER_ID,
  fusionauth_user_id: 'fixture-viewer',
  email_address: 'viewer@example.com',
  provider: 'OUTLOOK',
  is_primary: true,
  is_sync_active: true,
  needs_reauth: false,
  needs_calendar_permission: false,
  calendar_disabled: false,
  has_calendar_data: true,
  sync_status: 'READY',
  settings: {},
  created_at: '2030-01-01T00:00:00Z',
  updated_at: '2030-01-01T00:00:00Z',
  ...overrides,
});

/** Opens the agent's draft with these inboxes and no calendar listed. */
async function openDraft(page: Page, links: unknown[]) {
  const calendar = await answerCalendar(page, { events: [] });
  await page.route('**/email/links', (route) =>
    route.fulfill({ json: { links } })
  );
  await openFixture(page, '/draft.html');
  const draft = page.getByRole('region', { name: 'Agent draft' });
  await expect(draft.getByLabel('Title')).toHaveValue('Customer demo');
  return { draft, calendar };
}

const notice = (draft: ReturnType<Page['getByRole']>) =>
  draft.getByRole('status').filter({ hasNotText: 'Loading' });

/** Saves a screenshot when `DRAFT_SCREENSHOT_DIR` names a directory. */
async function screenshot(page: Page, name: string) {
  const directory = process.env.DRAFT_SCREENSHOT_DIR;
  if (directory) await page.screenshot({ path: `${directory}/${name}.png` });
}

// Class web-cal-draft-no-calendar: when this fails, an agent's event draft
// for someone with no calendar they can write to offers Choose calendar
// over an empty menu, or tells them to choose another calendar when there is
// none, instead of saying what to do, as the calendar's own composer does.
for (const device of ['desktop', 'phone'] as const) {
  test.describe(`an agent's event draft with no calendar to choose (${device})`, () => {
    if (device === 'phone')
      test.use({
        viewport: { width: 390, height: 844 },
        hasTouch: true,
        isMobile: true,
      });

    test('asks to connect a calendar without offering an empty choice', async ({
      page,
    }) => {
      const { draft } = await openDraft(page, []);
      await expect(notice(draft)).toHaveText(
        /^Connect a calendar to create this event\.\s*Connect calendar$/
      );
      await expect(draft.getByText('Choose calendar')).toHaveCount(0);
      await expect(
        draft.getByRole('button', { name: 'Calendar', exact: true })
      ).toHaveCount(0);
      await screenshot(page, `no-calendar-${device}`);
    });

    test('asks to reconnect an inbox without calendar access', async ({
      page,
    }) => {
      const { draft } = await openDraft(page, [
        inbox({ needs_calendar_permission: true }),
      ]);
      await expect(notice(draft)).toHaveText(
        /^The requested calendar is unavailable\. Reconnect it\.\s*Reconnect calendar$/
      );
      await expect(draft.getByText('Choose calendar')).toHaveCount(0);
      await screenshot(page, `needs-access-${device}`);
    });
  });
}

test('offers the calendar once it arrives', async ({ page }) => {
  const { draft, calendar } = await openDraft(page, [inbox()]);
  await expect(notice(draft)).toHaveText(
    'The requested calendar is unavailable. Wait for it to sync.'
  );
  const summary = draft.getByRole('button', { name: /Add reminder/ });
  await summary.click();
  await expect(
    draft.getByRole('button', { name: 'Reminder', exact: true })
  ).toBeVisible();
  const calendarRow = draft.getByRole('button', {
    name: 'Calendar',
    exact: true,
  });
  await expect(calendarRow).toHaveCount(0);

  calendar.calendars.push(outlookCalendar());
  await page.evaluate(() =>
    window.calendarFixture.refreshCalendar({
      event: 'synced',
      link_id: 'link-1',
    })
  );
  await expect(notice(draft)).toHaveCount(0);
  await expect(calendarRow).toHaveText('viewer@example.com');
  await calendarRow.focus();
  await page.keyboard.press('Enter');
  const option = draft.getByRole('menuitemradio', {
    name: 'viewer@example.com',
  });
  await expect(option).toBeVisible();
  await screenshot(page, 'calendar-arrived');
  await page.keyboard.press('Escape');
  await expect(option).toHaveCount(0);
  await expect(calendarRow).toBeFocused();
});
