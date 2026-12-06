import {
  type CDPSession,
  expect,
  type Locator,
  type Page,
  test,
} from '@playwright/test';
import type { PlanningWrite } from './planning-adapter';

// Wednesday, November 4, 2026, 10am in New York. The fixture plans one
// session at 8am today, already over, and one on Friday at 10am.
const NOW = new Date('2026-11-04T15:00:00Z');
// "tue 2pm 1h": Tuesday, November 10, 2pm to 3pm in New York.
const TUESDAY_2PM = {
  kind: 'plan',
  startsAt: '2026-11-10T19:00:00.000Z',
  endsAt: '2026-11-10T20:00:00.000Z',
} satisfies PlanningWrite;

const SCREENSHOTS = process.env.TIME_TRACKING_SCREENSHOT_DIR;

async function snap(page: Page, name: string) {
  if (!SCREENSHOTS) return;
  await page.screenshot({ path: `${SCREENSHOTS}/${name}.png` });
}

async function open(page: Page, query: string) {
  await page.clock.setFixedTime(NOW);
  await page.goto(`/?${query}`);
}

function writes(page: Page): Promise<PlanningWrite[]> {
  return page.evaluate(() => window.__planningWrites ?? []);
}

function pill(page: Page) {
  return page.getByRole('button', {
    name: /^(Time logged|Next planned|Log time)/,
  });
}

// The Enter an input method sends to accept what it composed, not to submit.
async function composingEnter(field: Locator) {
  await field.evaluate((element) =>
    element.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Enter',
        isComposing: true,
        bubbles: true,
        cancelable: true,
      })
    )
  );
}

async function openPanel(page: Page) {
  await pill(page).click();
  const panel = page.getByRole('dialog', { name: 'Time' });
  await expect(panel).toBeVisible();
  return panel;
}

test.describe('desktop pill and panel', () => {
  test.skip(({ isMobile }) => isMobile, 'desktop only');

  test('without planning, the pill and panel are as before', async ({
    page,
  }) => {
    await open(page, 'surface=desktop&planning=0');
    await expect(pill(page)).toHaveAccessibleName('Time logged: 1h 10m');
    await expect(pill(page)).toHaveText('1h 10m');
    const panel = await openPanel(page);
    const field = panel.getByRole('textbox', { name: 'Length to log' });
    await expect(field).toHaveAttribute('placeholder', 'Log time…');
    await expect(
      panel.getByRole('button', { name: 'Planned session actions' })
    ).toHaveCount(0);
    await field.fill('tue 2pm 1h');
    await expect(panel.getByRole('button', { name: /^Plan / })).toHaveCount(0);
    await snap(page, 'desktop-panel-flag-off');

    await open(page, 'surface=desktop&planning=0&minutes=0');
    await expect(pill(page)).toHaveAccessibleName('Log time');
    await expect(pill(page)).toHaveText('Time');
  });

  test('the app pill plans only with calendar tasks, task start dates and time tracking on', async ({
    page,
  }) => {
    await open(page, 'surface=pill');
    await expect(pill(page)).toHaveAccessibleName(
      /^Time logged: 1h 10m\. Next planned: Fri 10\sAM$/
    );

    for (const flag of [
      'enable-time-tracking',
      'enable-calendar-tasks',
      'enable-task-start-date',
    ]) {
      await open(page, `surface=pill&off=${flag}`);
      await expect(pill(page)).toHaveAccessibleName('Time logged: 1h 10m');
      await expect(pill(page)).toHaveText('1h 10m');
    }
  });

  test('the pill shows the next planned session beside the time logged', async ({
    page,
  }) => {
    await open(page, 'surface=desktop&planning=1');
    await expect(pill(page)).toHaveAccessibleName(
      /^Time logged: 1h 10m\. Next planned: Fri 10\sAM$/
    );
    await expect(pill(page)).toHaveText(/^1h 10m·Fri 10\sAM$/);
    await snap(page, 'desktop-pill-logged-and-planned');

    await open(page, 'surface=desktop&planning=1&minutes=0');
    await expect(pill(page)).toHaveAccessibleName(/^Next planned: Fri 10\sAM$/);
    await expect(pill(page)).toHaveText(/^Fri 10\sAM$/);
    await snap(page, 'desktop-pill-planned-only');

    await open(page, 'surface=desktop&planning=1&minutes=0&sessions=0');
    await expect(pill(page)).toHaveAccessibleName('Log time');
    await expect(pill(page)).toHaveText('Time');
  });

  test('the panel lists planned sessions above logged time, each removable and loggable once started', async ({
    page,
  }) => {
    await open(page, 'surface=desktop&planning=1');
    const panel = await openPanel(page);
    await expect(
      panel.getByRole('textbox', { name: 'Length to log or time to plan' })
    ).toHaveAttribute('placeholder', 'Log or plan time…');

    const headings = await panel.locator('h3').allTextContents();
    expect(headings.slice(0, 2)).toEqual([
      'Today · 1h planned',
      expect.stringMatching(/^Fri.* · 1h planned$/),
    ]);
    await snap(page, 'desktop-panel-planned');

    const actions = panel.getByRole('button', {
      name: 'Planned session actions',
    });
    await expect(actions).toHaveCount(2);

    await actions.nth(1).click();
    await expect(page.getByRole('menuitem', { name: 'Remove' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Log it' })).toHaveCount(0);
    await page.keyboard.press('Escape');

    await actions.nth(0).click();
    await expect(page.getByRole('menuitem', { name: 'Remove' })).toBeVisible();
    await page.getByRole('menuitem', { name: 'Log it' }).click();
    await expect(actions).toHaveCount(1);

    await actions.nth(0).click();
    await page.getByRole('menuitem', { name: 'Remove' }).click();
    await expect(actions).toHaveCount(0);
    expect(await writes(page)).toEqual([
      { kind: 'log', id: 'morning' },
      { kind: 'remove', id: 'friday' },
    ]);
  });

  test('the open panel stays where it opened when the pill rewraps its row', async ({
    page,
  }) => {
    const top = async () => (await pill(page).boundingBox())?.y ?? 0;
    const stays = async (panel: Locator, change: () => Promise<void>) => {
      const pillAt = await top();
      const where = await panel.boundingBox();
      await change();
      await expect.poll(top).not.toBeCloseTo(pillAt, 0);
      // The panel is placed a frame after its anchor moves.
      await page.evaluate(
        () =>
          new Promise((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(resolve))
          )
      );
      const after = await panel.boundingBox();
      expect(after?.x).toBeCloseTo(where?.x ?? 0, 0);
      expect(after?.y).toBeCloseTo(where?.y ?? 0, 0);
    };

    // The pill with its next session is too wide to sit beside the status.
    await open(page, 'surface=desktop&planning=1&row');
    let panel = await openPanel(page);
    await stays(panel, async () => {
      await panel
        .getByRole('button', { name: 'Planned session actions' })
        .nth(1)
        .click();
      await page.getByRole('menuitem', { name: 'Remove' }).click();
      await expect(pill(page)).toHaveAccessibleName('Time logged: 1h 10m');
    });
    await page.keyboard.press('Escape');
    await expect(panel).toBeHidden();

    panel = await openPanel(page);
    await stays(panel, async () => {
      await panel
        .getByRole('textbox', { name: 'Length to log or time to plan' })
        .fill('tue 2pm 1h');
      await page.keyboard.press('Enter');
      await expect(pill(page)).toHaveAccessibleName(/Next planned: Tue 2\sPM$/);
    });
  });

  test('the open panel moves with the pill when its row changes width', async ({
    page,
  }) => {
    await open(page, 'surface=desktop&planning=1&row');
    const panel = await openPanel(page);
    const offset = async () => {
      const [from, to] = await Promise.all([
        pill(page).boundingBox(),
        panel.boundingBox(),
      ]);
      return [(to?.x ?? 0) - (from?.x ?? 0), (to?.y ?? 0) - (from?.y ?? 0)];
    };
    const [x, y] = await offset();
    const pillAt = (await pill(page).boundingBox())?.y ?? 0;

    // A wider row, as a wider window or a closed sidebar leaves it, gives the
    // pill room beside the status.
    await pill(page).evaluate((element) => {
      if (element.parentElement) element.parentElement.style.width = '40rem';
    });
    await expect
      .poll(async () => (await pill(page).boundingBox())?.y ?? 0)
      .not.toBeCloseTo(pillAt, 0);
    await expect.poll(async () => (await offset())[0]).toBeCloseTo(x, 0);
    await expect.poll(async () => (await offset())[1]).toBeCloseTo(y, 0);
  });

  test('the open panel stays where it opened when its row changes width and the pill stays, then rewraps', async ({
    page,
  }) => {
    await open(page, 'surface=desktop&planning=1&row');
    const panel = await openPanel(page);
    const where = await panel.boundingBox();
    const pillAt = (await pill(page).boundingBox())?.y ?? 0;
    const frames = () =>
      page.evaluate(
        () =>
          new Promise((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(resolve))
          )
      );

    // A little wider, still too narrow for the pill with its next session
    // beside the status: nothing moves, so nothing places the panel again.
    await pill(page).evaluate((element) => {
      if (element.parentElement) element.parentElement.style.width = '17rem';
    });
    await frames();
    expect((await pill(page).boundingBox())?.y).toBeCloseTo(pillAt, 0);

    await panel
      .getByRole('button', { name: 'Planned session actions' })
      .nth(1)
      .click();
    await page.getByRole('menuitem', { name: 'Remove' }).click();
    await expect(pill(page)).toHaveAccessibleName('Time logged: 1h 10m');
    await expect
      .poll(async () => (await pill(page).boundingBox())?.y ?? 0)
      .not.toBeCloseTo(pillAt, 0);
    await frames();
    const after = await panel.boundingBox();
    expect(after?.x).toBeCloseTo(where?.x ?? 0, 0);
    expect(after?.y).toBeCloseTo(where?.y ?? 0, 0);
  });

  test("a viewer who can't edit the task removes a planned session but can't log it", async ({
    page,
  }) => {
    await open(page, 'surface=desktop&planning=1&viewer');
    const panel = await openPanel(page);
    const actions = panel.getByRole('button', {
      name: 'Planned session actions',
    });
    await expect(actions).toHaveCount(2);

    await actions.nth(0).click();
    await expect(page.getByRole('menuitem', { name: 'Remove' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Log it' })).toHaveCount(0);
  });

  test('the panel field plans a typed time, and says why a day alone does not', async ({
    page,
  }) => {
    await open(page, 'surface=desktop&planning=1');
    const panel = await openPanel(page);
    const field = panel.getByRole('textbox', {
      name: 'Length to log or time to plan',
    });

    await field.fill('tue');
    await expect(
      panel.getByText('Add a start time, like tue 2pm')
    ).toBeVisible();
    await expect(panel.getByRole('button', { name: /^Plan / })).toHaveCount(0);

    await field.fill('tue 2pm 1h');
    await expect(
      panel.getByRole('button', { name: /^Plan Tue/ })
    ).toBeVisible();
    await snap(page, 'desktop-panel-typed-plan');
    await composingEnter(field);
    await expect(field).toHaveValue('tue 2pm 1h');
    expect(await writes(page)).toEqual([]);
    await field.press('Enter');
    await expect(field).toHaveValue('');
    expect(await writes(page)).toEqual([TUESDAY_2PM]);
    await expect(
      panel.getByRole('button', { name: 'Planned session actions' })
    ).toHaveCount(3);

    await field.fill('45m');
    await expect(panel.getByRole('button', { name: /^Plan / })).toHaveCount(0);
  });
});

test.describe("B's typed line", () => {
  test.skip(({ isMobile }) => isMobile, 'B is a keyboard shortcut');

  test('plans what is typed, with an hour when no length is given', async ({
    page,
  }) => {
    await open(page, 'surface=dialog');
    const input = page.getByRole('combobox', { name: 'When to work on it' });
    await expect(input).toBeFocused({ timeout: 30_000 });
    await expect(page.getByText('Write the brief')).toBeVisible();

    await input.fill('tue');
    await expect(
      page.getByText('Add a start time, like tue 2pm')
    ).toBeVisible();
    await input.press('Enter');
    expect(await writes(page)).toEqual([]);

    await input.fill('fri 3pm');
    await expect(page.getByText('default length')).toBeVisible();
    await snap(page, 'b-dialog-default-length');

    await input.fill('tue 2pm 1h');
    await expect(page.getByRole('option', { name: /Tue/ })).toBeVisible();
    await snap(page, 'b-dialog-typed');
    await composingEnter(input);
    await expect(input).toHaveValue('tue 2pm 1h');
    expect(await writes(page)).toEqual([]);
    await input.press('Enter');
    await expect.poll(() => writes(page)).toEqual([TUESDAY_2PM]);
  });

  test('keeps the keyboard in the line when a plan is refused', async ({
    page,
  }) => {
    await open(page, 'surface=dialog&refuse');
    const input = page.getByRole('combobox', { name: 'When to work on it' });
    await expect(input).toBeFocused({ timeout: 30_000 });
    await input.fill('tue 2pm 1h');
    await input.press('Enter');
    await expect(page.getByRole('alert')).toHaveText(
      'You need edit access to plan time on this task'
    );
    await expect(input).toBeFocused();
    await page.keyboard.type(' 30m');
    await expect(input).toHaveValue('tue 2pm 1h 30m');
  });
});

/** A finger on the row holding `text`, moved by `distance` and let go. */
async function swipe(
  cdp: CDPSession,
  page: Page,
  text: string,
  distance: number
) {
  const box = await page
    .locator('[data-swipe-row]', { hasText: text })
    .boundingBox();
  if (!box) throw new Error(`no row for ${text}`);
  const y = box.y + box.height / 2;
  const startX = distance > 0 ? box.x + 40 : box.x + box.width - 40;
  const touch = (type: 'touchStart' | 'touchMove', x: number) =>
    cdp.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: [{ x, y, id: 1 }],
    });
  await touch('touchStart', startX);
  for (let step = 1; step <= 12; step++)
    await touch('touchMove', startX + (distance * step) / 12);
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
}

async function openSheet(page: Page, query: string) {
  await open(page, query);
  const sheet = page.locator('[data-corvu-drawer-content]');
  await expect(sheet).toBeInViewport({ ratio: 1 });
  await expect(sheet).not.toHaveAttribute('data-transitioning');
  return sheet;
}

test.describe('phone Time sheet', () => {
  test.skip(({ isMobile }) => !isMobile, 'phone only');

  test('without planning, the sheet offers no planning', async ({ page }) => {
    const sheet = await openSheet(page, 'planning=0');
    await expect(sheet.getByText('Ben Example')).toBeVisible();
    await expect(sheet.getByRole('button', { name: 'Plan time…' })).toHaveCount(
      0
    );
    await expect(sheet.getByText(/planned$/)).toHaveCount(0);
  });

  test('Plan time… plans a typed time, filling in the day, start and length', async ({
    page,
  }) => {
    const sheet = await openSheet(page, 'planning=1');
    await expect(sheet.getByText('Today · 1h planned')).toBeVisible();
    await snap(page, 'phone-sheet-planned');
    await sheet.getByRole('button', { name: 'Plan time…' }).click();

    await expect(sheet.getByText('Plan time', { exact: true })).toBeVisible();
    const day = sheet.getByLabel('Day');
    const start = sheet.getByLabel('Start');
    const length = sheet.getByLabel('Length');
    await expect(day).toHaveValue('2026-11-04');
    await expect(start).toHaveValue('11:00');
    await expect(length).toHaveValue('1h');

    const typed = sheet.getByRole('textbox', { name: 'When to work on it' });
    await typed.fill('tue 2pm 1h');
    await expect(day).toHaveValue('2026-11-10');
    await expect(start).toHaveValue('14:00');
    await expect(length).toHaveValue('1h');
    await expect(
      sheet.getByRole('button', { name: /^Plan Tue/ })
    ).toBeVisible();
    await snap(page, 'phone-plan-page-typed');

    await sheet.getByRole('button', { name: 'Plan', exact: true }).click();
    await expect(
      sheet.getByRole('button', { name: 'Plan time…' })
    ).toBeVisible();
    expect(await writes(page)).toEqual([TUESDAY_2PM]);
  });

  test('Plan time… fills the fields in once the reader loads after the typing', async ({
    page,
  }) => {
    let release = () => {};
    const reader = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route(/natural_time_bg.*\.wasm/, async (route) => {
      await reader;
      await route.continue();
    });
    const sheet = await openSheet(page, 'planning=1');
    await sheet.getByRole('button', { name: 'Plan time…' }).click();
    const day = sheet.getByLabel('Day');
    await sheet
      .getByRole('textbox', { name: 'When to work on it' })
      .fill('tue 2pm 1h');
    await expect(day).toHaveValue('2026-11-04');

    release();
    await expect(day).toHaveValue('2026-11-10');
    await expect(sheet.getByLabel('Start')).toHaveValue('14:00');
    await sheet.getByRole('button', { name: 'Plan', exact: true }).click();
    expect(await writes(page)).toEqual([TUESDAY_2PM]);
  });

  test('the day, start and length fields plan without typing, and refuse a passed time', async ({
    page,
  }) => {
    const sheet = await openSheet(page, 'planning=1');
    await sheet.getByRole('button', { name: 'Plan time…' }).click();
    const plan = sheet.getByRole('button', { name: 'Plan', exact: true });

    await sheet.getByLabel('Start').fill('08:00');
    await expect(sheet.getByText('That time has passed')).toBeVisible();
    await expect(plan).toBeDisabled();

    await sheet.getByLabel('Day').fill('2026-11-05');
    await sheet.getByLabel('Start').fill('09:30');
    await sheet.getByLabel('Length').fill('45m');
    await snap(page, 'phone-plan-page-fields');
    await plan.click();
    expect(await writes(page)).toEqual([
      {
        kind: 'plan',
        startsAt: '2026-11-05T14:30:00.000Z',
        endsAt: '2026-11-05T15:15:00.000Z',
      },
    ]);
  });

  test('a refused typed time leaves Plan off until a field is changed', async ({
    page,
  }) => {
    const sheet = await openSheet(page, 'planning=1');
    await sheet.getByRole('button', { name: 'Plan time…' }).click();
    const plan = sheet.getByRole('button', { name: 'Plan', exact: true });

    // "today 2" reads as 2pm on the way to a time that has passed.
    await sheet
      .getByRole('textbox', { name: 'When to work on it' })
      .pressSequentially('today 2-3am');
    await expect(sheet.getByText('That time has passed')).toBeVisible();
    await expect(plan).toBeDisabled();

    await sheet.getByLabel('Start').fill('15:00');
    await sheet.getByLabel('Length').fill('1h');
    await plan.click();
    expect(await writes(page)).toEqual([
      {
        kind: 'plan',
        startsAt: '2026-11-04T20:00:00.000Z',
        endsAt: '2026-11-04T21:00:00.000Z',
      },
    ]);
  });

  test('Back returns to the sheet without planning', async ({ page }) => {
    const sheet = await openSheet(page, 'planning=1');
    await sheet.getByRole('button', { name: 'Plan time…' }).click();
    await sheet.getByRole('button', { name: 'Back' }).click();
    await expect(
      sheet.getByRole('button', { name: 'Plan time…' })
    ).toBeVisible();
    expect(await writes(page)).toEqual([]);
  });

  test("a planned session's menu removes it, and logs it once started", async ({
    page,
  }) => {
    const sheet = await openSheet(page, 'planning=1');
    const actions = sheet.getByRole('button', {
      name: 'Planned session actions',
    });
    await expect(actions).toHaveCount(2);

    await actions.nth(1).click();
    await expect(page.getByRole('menuitem', { name: 'Log it' })).toHaveCount(0);
    await page.getByRole('menuitem', { name: 'Remove' }).click();
    await expect(actions).toHaveCount(1);

    await actions.nth(0).click();
    await page.getByRole('menuitem', { name: 'Log it' }).click();
    await expect(actions).toHaveCount(0);
    expect(await writes(page)).toEqual([
      { kind: 'remove', id: 'friday' },
      { kind: 'log', id: 'morning' },
    ]);
  });

  test('a planned session swipes left to remove, and right to log once started', async ({
    page,
  }) => {
    const sheet = await openSheet(page, 'planning=1');
    const cdp = await page.context().newCDPSession(page);
    await expect(sheet.getByText(/^Fri.* · 1h planned$/)).toBeVisible();

    await swipe(cdp, page, '10:00', 240);
    await expect(sheet.getByText(/^Fri.* · 1h planned$/)).toBeVisible();

    await swipe(cdp, page, '10:00', -240);
    await expect(sheet.getByText(/^Fri.* · 1h planned$/)).toHaveCount(0);

    await swipe(cdp, page, '8:00', 240);
    await expect(sheet.getByText('Today · 1h planned')).toHaveCount(0);
    expect(await writes(page)).toEqual([
      { kind: 'remove', id: 'friday' },
      { kind: 'log', id: 'morning' },
    ]);
  });
});
