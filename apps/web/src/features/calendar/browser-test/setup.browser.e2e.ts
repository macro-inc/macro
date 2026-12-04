import { expect, type Page, test } from '@playwright/test';
import { answerCalendar } from './calendar-routes';
import { openFixture } from './serve-from-node';
import { VIEWER_ID } from './stubs/user-context';

/** The viewer's inbox, its calendar in the state a banner asks to repair. */
const inbox = (calendar: {
  needs_calendar_permission?: boolean;
  calendar_disabled?: boolean;
  needs_reauth?: boolean;
  has_calendar_data?: boolean;
}) => ({
  id: 'link-1',
  macro_id: VIEWER_ID,
  fusionauth_user_id: 'fixture-viewer',
  email_address: 'viewer@example.com',
  provider: 'GMAIL',
  is_primary: true,
  is_sync_active: true,
  needs_reauth: false,
  needs_calendar_permission: false,
  calendar_disabled: false,
  has_calendar_data: false,
  sync_status: 'COMPLETE',
  settings: {},
  created_at: '2030-01-01T00:00:00Z',
  updated_at: '2030-01-01T00:00:00Z',
  ...calendar,
});

const STATES = {
  connect: [],
  permission: [inbox({ needs_calendar_permission: true })],
  disabled: [
    inbox({ needs_calendar_permission: true, calendar_disabled: true }),
  ],
  reauth: [inbox({ needs_reauth: true })],
  stopped: [
    inbox({ needs_calendar_permission: true, has_calendar_data: true }),
  ],
} as const;

type Wording = Record<
  keyof typeof STATES,
  { title: string; description: string; action: string }
>;

const WORDINGS: { locale: string; states: Wording }[] = [
  {
    locale: 'de-DE',
    states: {
      connect: {
        title: 'Verbinden Sie Ihren Kalender',
        description:
          'Verbinden Sie ein Google- oder Microsoft-Konto, um Ihre Kalendertermine anzuzeigen.',
        action: 'Kalender verbinden',
      },
      permission: {
        title: 'Kalender aktivieren',
        description:
          'Erlauben Sie den Kalenderzugriff, um Ihre Termine in Macro anzuzeigen.',
        action: 'Zugriff erlauben',
      },
      disabled: {
        title: 'Kalender ist ausgeschaltet',
        description:
          'Erlauben Sie den Kalenderzugriff erneut, um Ihre Termine in Macro anzuzeigen.',
        action: 'Einschalten',
      },
      reauth: {
        title: 'Kalender erneut verbinden',
        description:
          'Verbinden Sie Ihr Konto erneut, um die Kalendersynchronisierung fortzusetzen.',
        action: 'Erneut verbinden',
      },
      stopped: {
        title: 'Kalender für viewer@example.com synchronisiert nicht mehr',
        description:
          'Verbinden Sie ihn erneut, um seine Termine wieder in Macro anzuzeigen.',
        action: 'Erneut verbinden',
      },
    },
  },
  {
    locale: 'ja-JP',
    states: {
      connect: {
        title: 'カレンダーを接続しましょう',
        description:
          'Google または Microsoft アカウントを接続すると、カレンダーの予定が表示されます。',
        action: 'カレンダーを接続',
      },
      permission: {
        title: 'カレンダーを有効にする',
        description:
          'カレンダーへのアクセスを許可すると、Macro に予定が表示されます。',
        action: 'アクセスを許可',
      },
      disabled: {
        title: 'カレンダーはオフです',
        description:
          'カレンダーへのアクセスをもう一度許可すると、Macro に予定が表示されます。',
        action: 'オンにする',
      },
      reauth: {
        title: 'カレンダーを再接続',
        description:
          'アカウントを再接続すると、カレンダーの同期が再開されます。',
        action: '再接続',
      },
      stopped: {
        title: 'viewer@example.com のカレンダーの同期が停止しました',
        description:
          '再接続すると、このカレンダーの予定が再び Macro に表示されます。',
        action: '再接続',
      },
    },
  },
];

async function openSetup(page: Page, links: readonly unknown[]) {
  await answerCalendar(page, { events: [], calendars: [] });
  await page.route('**/email/links', (route) =>
    route.fulfill({ json: { links } })
  );
  await openFixture(page, '/setup.html');
}

for (const { locale, states } of WORDINGS) {
  test.describe(`the calendar setup banner in ${locale}`, () => {
    test.use({ locale });

    for (const state of Object.keys(STATES) as (keyof typeof STATES)[]) {
      // Class web-cal-interface-language: when this fails, the banner above the
      // grid reads English over translated weekday headers.
      test(`says what the ${state} state needs in the interface language`, async ({
        page,
      }) => {
        await openSetup(page, STATES[state]);
        const banner = page.getByRole('status');
        const words = states[state];
        await expect(
          banner.getByText(words.title, { exact: true })
        ).toBeVisible();
        await expect(
          banner.getByText(words.description, { exact: true })
        ).toBeVisible();
        await expect(
          banner.getByRole('button', { name: words.action, exact: true })
        ).toBeVisible();
      });
    }
  });
}
