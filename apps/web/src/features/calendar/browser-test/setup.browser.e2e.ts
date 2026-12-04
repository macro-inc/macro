import { expect, type Page, test } from '@playwright/test';
import en from '../../../lib/i18n/locales/en';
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

/** A Google inbox whose calendar syncs. */
const HEALTHY = [inbox({ has_calendar_data: true })];

type Wording = Record<
  keyof typeof STATES,
  { title: string; description: string; action: string }
>;

const WORDINGS: {
  locale: string;
  states: Wording;
  syncing: { title: string; description: string };
  range: string;
}[] = [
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
    syncing: {
      title: 'Ihr Kalender wird synchronisiert…',
      description:
        'Termine werden importiert. Das kann eine Weile dauern. Sie können Macro währenddessen wie gewohnt verwenden.',
    },
    range: 'Für diesen Zeitraum sind keine Kalendertermine verfügbar.',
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
    syncing: {
      title: 'カレンダーを同期しています…',
      description:
        '予定を読み込んでいます。しばらく時間がかかる場合がありますが、その間も Macro は通常どおり使えます。',
    },
    range: 'この期間のカレンダーの予定は表示できません。',
  },
];

async function openSetup(page: Page, links: readonly unknown[], query = '') {
  await answerCalendar(page, { events: [], calendars: [] });
  await page.route('**/email/links', (route) =>
    route.fulfill({ json: { links } })
  );
  await openFixture(page, `/setup.html${query}`);
}

for (const { locale, states, syncing, range } of WORDINGS) {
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

    // Class web-cal-interface-language: when this fails, the first sync's
    // banner reads English above the setup banner it can show with.
    test('says the calendar is syncing in the interface language', async ({
      page,
    }) => {
      await openSetup(page, STATES.stopped, '?syncing');
      await expect(
        page.getByText(syncing.title, { exact: true })
      ).toBeVisible();
      await expect(
        page.getByText(syncing.description, { exact: true })
      ).toBeVisible();
      await expect(
        page.getByText(states.stopped.title, { exact: true })
      ).toBeVisible();
    });

    // Class web-cal-interface-language: when this fails, paging past the
    // dates the calendar holds swaps in an English banner.
    test('says a range has no events in the interface language', async ({
      page,
    }) => {
      await openSetup(page, HEALTHY, '?range=later');
      await expect(
        page.getByRole('status').getByText(range, { exact: true })
      ).toBeVisible();
    });
  });
}

test.describe('the calendar setup banner while German loads', () => {
  test.use({ locale: 'de-DE' });

  // Class web-cal-interface-language: when this fails, a banner drawn before
  // the interface language's messages arrive keeps its English wording.
  test('switches to German once the messages arrive', async ({ page }) => {
    await openSetup(page, STATES.connect);
    let release: () => void = () => undefined;
    const released = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route(/\/lib\/i18n\/locales\/de\.ts/, async (route) => {
      await released;
      await route.fallback();
    });
    await page.reload({ waitUntil: 'domcontentloaded' });

    const banner = page.getByRole('status');
    await expect(
      banner.getByText('Connect your calendar', { exact: true })
    ).toBeVisible();
    release();
    await expect(
      banner.getByText(WORDINGS[0]!.states.connect.title, { exact: true })
    ).toBeVisible();
    await expect(
      banner.getByRole('button', { name: 'Kalender verbinden', exact: true })
    ).toBeVisible();
  });
});

test.describe('the range banner on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  for (const view of ['grid', 'agenda'] as const) {
    // When this fails, a phone paged past the dates the calendar holds hides
    // the banner saying so under its floating bottom bar.
    test(`shows above the ${view} and clear of the bottom bar`, async ({
      page,
    }) => {
      await openSetup(page, HEALTHY, `?range=later&phone=${view}`);
      const banner = page
        .getByRole('status')
        .filter({ hasText: en.calendar.rangeUnavailable });
      await expect(banner).toBeVisible();
      await page.waitForFunction(() => document.getAnimations().length === 0);

      const box = await banner.boundingBox();
      const content = await page.getByTestId('calendar-content').boundingBox();
      expect(box!.y + box!.height).toBeLessThanOrEqual(content!.y);
      const covered = await banner.evaluate((element) => {
        const { left, top, width, height } = element.getBoundingClientRect();
        const hit = document.elementFromPoint(
          left + width / 2,
          top + height / 2
        );
        return !element.contains(hit);
      });
      expect(covered).toBe(false);
    });
  }
});
