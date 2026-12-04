import { expect, type Locator, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

// What the phone calendar menu says in each interface language, from its
// heading to the Configure sheet's Done.
const WORDINGS = [
  {
    locale: 'de-DE',
    menu: 'Kalendernavigation',
    title: 'Kalender',
    close: 'Schließen',
    views: 'Kalenderansichten',
    viewNames: ['Agenda', 'Tag', '3 Tage', 'Woche', 'Monat'],
    tasks: 'Aufgaben',
    assignedToMe: 'Mir zugewiesen',
    calendars: 'Kalender',
    connect: 'Kalenderkonto verbinden',
    syncFailed: 'Synchronisierung fehlgeschlagen: HTTP 404',
    subscription: 'Abonnierter Kalender',
    team: 'Team',
    outOfOffice: 'Abwesenheiten',
    configureTeam: 'Teamkalender konfigurieren',
    configure: 'Konfigurieren',
    bookingLinks: 'Buchungslinks',
    newBookingLink: 'Neuer Buchungslink',
    retryBookingLinks: 'Buchungslinks erneut laden',
    manageBookingLinks: 'Buchungslinks verwalten',
    settings: 'Einstellungen',
    options: 'Kalenderoptionen',
    back: 'Zurück',
    color: 'Kalenderfarbe',
    colorOf: 'Farbe von Work',
    showOnly: 'Nur diesen Kalender anzeigen',
    closeColorPicker: 'Farbauswahl schließen',
    swatch: 'Rosenrot',
    colorField: 'Sättigung und Helligkeit',
    hue: 'Farbton',
    hex: 'Hex-Farbe',
    suggested: 'Vorgeschlagene Farben',
    resetColor: 'Auf Standard zurücksetzen',
    resetColorOf: 'Farbe von Work zurücksetzen',
    cancel: 'Abbrechen',
    done: 'Fertig',
    selectAll: 'Alle auswählen',
    reset: 'Zurücksetzen',
    searchTeammates: 'Teammitglieder suchen',
    noTeammates: 'Keine Teammitglieder gefunden',
  },
  {
    locale: 'ja-JP',
    menu: 'カレンダーのナビゲーション',
    title: 'カレンダー',
    close: '閉じる',
    views: 'カレンダーの表示',
    viewNames: ['アジェンダ', '日', '3日間', '週', '月'],
    tasks: 'タスク',
    assignedToMe: '自分に割り当て',
    calendars: 'カレンダー',
    connect: 'カレンダーアカウントを接続',
    syncFailed: '同期に失敗しました: HTTP 404',
    subscription: '購読カレンダー',
    team: 'チーム',
    outOfOffice: '不在',
    configureTeam: 'チームカレンダーを設定',
    configure: 'メンバーを選択',
    bookingLinks: '予約リンク',
    newBookingLink: '新しい予約リンク',
    retryBookingLinks: '予約リンクを再読み込み',
    manageBookingLinks: '予約リンクを管理',
    settings: '設定',
    options: 'カレンダーのオプション',
    back: '戻る',
    color: 'カレンダーの色',
    colorOf: 'Workの色',
    showOnly: 'このカレンダーのみ表示',
    closeColorPicker: 'カラーピッカーを閉じる',
    swatch: 'ローズ',
    colorField: '彩度と明度',
    hue: '色相',
    hex: '16進カラー',
    suggested: 'おすすめの色',
    resetColor: 'デフォルトに戻す',
    resetColorOf: 'Workの色をリセット',
    cancel: 'キャンセル',
    done: '完了',
    selectAll: 'すべて選択',
    reset: 'リセット',
    searchTeammates: 'チームメンバーを検索',
    noTeammates: 'チームメンバーが見つかりません',
  },
];

const button = (scope: Locator, name: string) =>
  scope.getByRole('button', { name, exact: true });

test.describe('the phone calendar menu speaks the interface language', () => {
  // The first test waits for Vite to bundle the fixture's dependencies.
  test.describe.configure({ timeout: 240_000 });

  for (const words of WORDINGS) {
    test.describe(words.locale, () => {
      test.use({
        locale: words.locale,
        viewport: { width: 390, height: 844 },
        hasTouch: true,
        isMobile: true,
      });

      test('its sections, a calendar’s options and the Configure sheet', async ({
        page,
      }) => {
        await serveFromNode(page);
        await page.route('**/auth/team', (route) =>
          route.fulfill({
            json: {
              team: { id: 'team-1', name: 'Example team' },
              members: [
                'macro|viewer@example.com',
                'macro|ada@example.com',
              ].map((user_id) => ({ user_id })),
            },
          })
        );
        await openFixture(page, '/team-ooo-picker.html');

        const menu = page.getByRole('complementary', {
          name: words.menu,
          exact: true,
        });
        await expect(
          menu.getByRole('heading', { name: words.title, exact: true })
        ).toBeVisible();
        await expect(button(menu, words.close)).toHaveCount(1);

        const views = menu.getByRole('navigation', {
          name: words.views,
          exact: true,
        });
        await expect(views.getByRole('button')).toHaveText(words.viewNames);

        const tasks = menu.getByRole('region', {
          name: words.tasks,
          exact: true,
        });
        await expect(tasks).toContainText(words.assignedToMe);

        const calendars = menu.getByRole('region', {
          name: words.calendars,
          exact: true,
        });
        await expect(button(calendars, words.connect)).toBeVisible();
        await expect(calendars.getByText(words.syncFailed)).toBeVisible();
        await expect(
          calendars.getByRole('img', { name: words.subscription, exact: true })
        ).toBeVisible();

        const team = menu.getByRole('region', {
          name: words.team,
          exact: true,
        });
        await expect(
          team.getByRole('checkbox', { name: words.outOfOffice, exact: true })
        ).toBeVisible();
        const configure = button(team, words.configureTeam);
        await expect(configure).toContainText(words.configure);
        // Configure never reads like the menu's own Settings.
        await expect(
          menu.getByText(words.settings, { exact: true })
        ).toHaveCount(1);

        const bookingLinks = menu.getByRole('region', {
          name: words.bookingLinks,
          exact: true,
        });
        await expect(bookingLinks).toContainText(words.bookingLinks);
        await expect(button(bookingLinks, words.newBookingLink)).toBeVisible();
        await expect(
          button(bookingLinks, words.retryBookingLinks)
        ).toBeVisible();
        await expect(
          button(bookingLinks, words.manageBookingLinks)
        ).toBeVisible();
        await expect(button(menu, words.settings)).toBeVisible();

        await calendars
          .getByText('Work', { exact: true })
          .dispatchEvent('contextmenu');
        const options = menu.getByRole('region', {
          name: words.options,
          exact: true,
        });
        await expect(options).toContainText(words.color);
        await expect(button(options, words.colorOf)).toBeVisible();
        await expect(button(options, words.showOnly)).toBeVisible();

        await button(options, words.colorOf).tap();
        const picker = page.getByRole('dialog', {
          name: words.color,
          exact: true,
        });
        await expect(picker).toContainText(words.colorOf);
        await expect(
          picker.getByRole('slider', { name: words.colorField, exact: true })
        ).toBeVisible();
        await expect(
          picker.getByRole('slider', { name: words.hue, exact: true })
        ).toBeVisible();
        await expect(
          picker.getByRole('textbox', { name: words.hex, exact: true })
        ).toBeVisible();
        await expect(
          button(
            picker.getByRole('group', { name: words.suggested, exact: true }),
            words.swatch
          )
        ).toBeVisible();
        await expect(button(picker, words.resetColorOf)).toHaveText(
          words.resetColor
        );
        await button(picker, words.closeColorPicker).tap();
        await expect(picker).toBeHidden();
        await button(options, words.back).tap();

        await configure.tap();
        const sheet = page.getByRole('dialog', {
          name: words.configureTeam,
          exact: true,
        });
        for (const name of [
          words.cancel,
          words.done,
          words.selectAll,
          words.reset,
        ])
          await expect(button(sheet, name)).toBeVisible();
        // The title keeps clear of Cancel and Done, wrapping if it must.
        const [cancelBox, titleBox, doneBox] = await Promise.all(
          [
            button(sheet, words.cancel),
            sheet.getByRole('heading', { name: words.configureTeam }),
            button(sheet, words.done),
          ].map((control) => control.boundingBox())
        );
        expect(titleBox?.x).toBeGreaterThanOrEqual(
          (cancelBox?.x ?? 0) + (cancelBox?.width ?? 0)
        );
        expect((titleBox?.x ?? 0) + (titleBox?.width ?? 0)).toBeLessThanOrEqual(
          doneBox?.x ?? 0
        );
        await sheet
          .getByRole('textbox', { name: words.searchTeammates, exact: true })
          .fill('zzz');
        await expect(sheet.getByText(words.noTeammates)).toBeVisible();
        await button(sheet, words.cancel).tap();
        await expect(sheet).toBeHidden();
      });
    });
  }
});
