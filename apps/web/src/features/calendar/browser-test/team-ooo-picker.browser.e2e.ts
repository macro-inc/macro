import { expect, type Page, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

const VIEWER = 'macro|viewer@example.com';
// The picker lists teammates by name, an address without one by the address.
const TEAMMATES = [
  'macro|ada@example.com',
  'macro|busy@example.com',
  'macro|chris.montgomery-whitfield@example.com',
  'macro|dana@example.com',
  'macro|open@example.com',
  'macro|pat@example.com',
  'macro|riley@example.com',
  'macro|sam@example.com',
];
const FIRST_FIVE = TEAMMATES.slice(0, 5);
const SAVED_CHOICES = 'macro:pref:calendar:settings';

async function openPicker(page: Page, theme = 'dark') {
  await serveFromNode(page);
  await page.route('**/auth/team', (route) =>
    route.fulfill({
      json: {
        team: { id: 'team-1', name: 'Example team' },
        members: [VIEWER, ...TEAMMATES].map((user_id) => ({ user_id })),
      },
    })
  );
  await openFixture(page, `/team-ooo-picker.html?theme=${theme}`);
}

const configure = (page: Page) =>
  page.getByRole('button', { name: 'Configure team calendars' });

const shown = (page: Page) =>
  page.getByRole('status', { name: 'Shown teammates' });

/** The viewer's saved choice for the team, or undefined once forgotten. */
const savedChoice = (page: Page) =>
  page.evaluate(
    ([key, scope]) =>
      JSON.parse(localStorage.getItem(key) ?? '{}').teamOooMemberSelections?.[
        scope
      ],
    [SAVED_CHOICES, JSON.stringify([VIEWER, 'team-1'])] as const
  );

const row = (page: Page, text: string) =>
  page.locator('[data-entity-index]').filter({ hasText: text });

/**
 * WCAG contrast between a row's unchecked box, as its border draws over the
 * menu, and the menu itself.
 */
const boxContrast = (page: Page, name: string) =>
  row(page, name).evaluate((element) => {
    const rgba = (color: string) => {
      const context = document.createElement('canvas').getContext('2d');
      if (!context) throw new Error('no canvas');
      context.fillStyle = color;
      context.fillRect(0, 0, 1, 1);
      const [r = 0, g = 0, b = 0, a = 0] = context.getImageData(
        0,
        0,
        1,
        1
      ).data;
      return { r, g, b, a: a / 255 };
    };
    const luminance = ({ r, g, b }: { r: number; g: number; b: number }) => {
      const channel = (value: number) => {
        const c = value / 255;
        return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      };
      return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
    };
    const control = element.querySelector('input[type="checkbox"] ~ div');
    const surfaceElement = element.closest('.menu-surface');
    if (!control || !surfaceElement) throw new Error('no box or menu');
    const border = rgba(getComputedStyle(control).borderTopColor);
    const surface = rgba(getComputedStyle(surfaceElement).backgroundColor);
    const drawn = {
      r: border.r * border.a + surface.r * (1 - border.a),
      g: border.g * border.a + surface.g * (1 - border.a),
      b: border.b * border.a + surface.b * (1 - border.a),
    };
    const [light, dark] = [luminance(drawn), luminance(surface)].sort(
      (left, right) => right - left
    );
    return (light! + 0.05) / (dark! + 0.05);
  });

test.describe('the Team out of office teammate picker', () => {
  // A cold server compiles the people picker's module graph on the first
  // load, which can take longer than the suite's default.
  test.describe.configure({ timeout: 240_000 });

  for (const theme of ['dark', 'light']) {
    test(`every teammate has a box you can see and a name, chosen or not (${theme})`, async ({
      page,
    }) => {
      await openPicker(page, theme);
      await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));
      await configure(page).click();
      const search = page.getByRole('textbox', { name: 'Search teammates' });

      // An unchosen teammate's box is drawn too, not only on hover, with the
      // checkbox's own border (about 1.45:1 on white, more in dark), as the
      // phone sheet's boxes are; the faint border it had measured 1.0 and 1.17.
      await search.fill('Riley');
      await expect(
        row(page, 'Riley Reed').getByRole('checkbox')
      ).not.toBeChecked();
      await page.mouse.move(0, 0);
      expect(await boxContrast(page, 'Riley Reed')).toBeGreaterThan(1.3);

      // Someone without a name reads as name and address, as a named person
      // does.
      await search.fill('pat');
      await expect(row(page, 'pat@example.com')).toHaveText(
        /pat\s+pat@example\.com/
      );
    });
  }

  test('Select all shows everyone and Reset goes back to the first five', async ({
    page,
  }) => {
    await openPicker(page);
    const search = page.getByRole('textbox', { name: 'Search teammates' });
    const selectAll = page.getByRole('button', { name: 'Select all' });
    const reset = page.getByRole('button', { name: 'Reset' });

    await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));
    await page.clock.install({ time: new Date('2030-01-02T15:00:00Z') });
    await page.clock.pauseAt(new Date('2030-01-02T15:01:00Z'));
    await configure(page).focus();
    await page.keyboard.press('Enter');
    await expect(search).toBeFocused();
    await page.clock.runFor(16); // Position the popover.
    await expect(search).toBeInViewport();
    await page.keyboard.press('Shift+Tab');
    await expect(reset).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    // Focus stays on the action when the selector's delayed autofocus would run.
    await page.clock.runFor(200);
    await expect(selectAll).toBeFocused();
    await page.clock.resume();
    await page.keyboard.press('Enter');
    await expect(shown(page)).toHaveText(TEAMMATES.join(' '));
    await page.keyboard.press('Tab');
    await expect(reset).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));

    await search.focus();
    await selectAll.click();
    await expect(shown(page)).toHaveText(TEAMMATES.join(' '));
    // The search keeps focus, as it does when a row is picked.
    await expect(search).toBeFocused();
    expect(await savedChoice(page)).toEqual(TEAMMATES);

    await reset.click();
    await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));
    expect(await savedChoice(page)).toBeUndefined();
  });

  test('Configure opens on the search, so typing at once searches and chooses no one', async ({
    page,
  }) => {
    await openPicker(page);
    // The popover focused its first control, Select all, before the search
    // took focus, so the first letters were lost (and a Space pressed it).
    await configure(page).focus();
    await page.keyboard.press('Enter');
    await page.keyboard.type('ri');
    await expect(
      page.getByRole('textbox', { name: 'Search teammates' })
    ).toHaveValue('ri');
    await expect(row(page, 'Riley Reed')).toBeVisible();
    await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));
    expect(await savedChoice(page)).toBeUndefined();
  });

  test.describe('on a phone', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    // The phone sidebar had no Configure, so a phone always showed the
    // first five teammates and could not change them.
    test("Configure in the sidebar's Team section opens the picker and counts who it shows", async ({
      page,
    }) => {
      await openPicker(page);
      const team = page.getByRole('region', { name: 'Team' });
      const row = team.getByRole('button', {
        name: 'Configure team calendars',
      });
      await expect(row).toContainText('Configure');
      await expect(row).toContainText(String(FIRST_FIVE.length));

      await row.tap();
      const selectAll = page.getByRole('button', { name: 'Select all' });
      await expect(selectAll).toBeVisible();
      await selectAll.tap();
      await page.getByRole('button', { name: 'Done' }).tap();
      await expect(shown(page)).toHaveText(TEAMMATES.join(' '));
      await expect(row).toContainText(String(TEAMMATES.length));
    });

    test('picks wait for Done, and Cancel leaves the teammates as they were', async ({
      page,
    }) => {
      await openPicker(page);
      const selectAll = page.getByRole('button', { name: 'Select all' });
      const reset = page.getByRole('button', { name: 'Reset' });

      await configure(page).tap();
      await selectAll.tap();
      await expect(
        page.getByRole('checkbox', { name: /Riley Reed/ })
      ).toBeChecked();
      await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));
      await page.getByRole('button', { name: 'Cancel' }).tap();
      await expect(selectAll).toBeHidden();
      await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));
      expect(await savedChoice(page)).toBeUndefined();

      await configure(page).tap();
      await selectAll.tap();
      await page.getByRole('button', { name: 'Done' }).tap();
      await expect(shown(page)).toHaveText(TEAMMATES.join(' '));

      await configure(page).tap();
      await expect(
        page.getByRole('checkbox', { name: /Riley Reed/ })
      ).toBeChecked();
      await reset.tap();
      await expect(
        page.getByRole('checkbox', { name: /Riley Reed/ })
      ).not.toBeChecked();
      await page.getByRole('button', { name: 'Done' }).tap();
      await expect(shown(page)).toHaveText(FIRST_FIVE.join(' '));
      expect(await savedChoice(page)).toBeUndefined();
    });
  });
});
