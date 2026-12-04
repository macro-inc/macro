import { expect, type Locator, type Page, test } from '@playwright/test';
import { answerCalendar, organizedEvent } from './calendar-routes';
import { openFixture } from './serve-from-node';

const SCREENSHOTS = process.env.CALENDAR_SESSIONS_SCREENSHOT_DIR;

// Thursday 11:00 to 11:30, New York time, over two planned blocks.
const standup = () =>
  organizedEvent({
    id: 'event-standup',
    title: 'Standup',
    startsAt: '2030-01-03T16:00:00Z',
    endsAt: '2030-01-03T16:30:00Z',
  });

async function openSessions(page: Page, query = '') {
  // Wednesday 2 January 2030, noon in New York.
  await page.clock.setFixedTime(new Date('2030-01-02T17:00:00Z'));
  await answerCalendar(page, { events: [standup()] });
  await openFixture(page, `/sessions.html${query}`);
  await expect(page.locator('[data-calendar-session]').first()).toBeVisible();
}

const block = (page: Page, id: string) =>
  page.locator(`.fc-event:has([data-calendar-session="${id}"])`);

const recorded = (page: Page, kind: string) =>
  page.evaluate(
    (key) =>
      (window as unknown as { __sessions: Record<string, unknown[]> })
        .__sessions[key] ?? [],
    kind
  );

/** The middle of a day's column at a time of day in the week's hour grid. */
async function slot(page: Page, date: string, time: string) {
  const column = await page
    .locator(`td.fc-timegrid-col[data-date="${date}"]`)
    .boundingBox();
  const row = page.locator(`td.fc-timegrid-slot-lane[data-time="${time}"]`);
  await row.scrollIntoViewIfNeeded();
  const lane = await row.boundingBox();
  if (!column || !lane) throw new Error(`no slot at ${date} ${time}`);
  return { x: column.x + column.width / 2, y: lane.y + lane.height / 2 };
}

async function dragTo(
  page: Page,
  from: Locator,
  to: { x: number; y: number },
  options: { grabTop?: boolean } = {}
) {
  await from.scrollIntoViewIfNeeded();
  const box = await from.boundingBox();
  if (!box) throw new Error('nothing to drag');
  const start = {
    x: box.x + box.width / 2,
    y: options.grabTop ? box.y + 12 : box.y + box.height / 2,
  };
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(start.x + 10, start.y + 10, { steps: 4 });
  await page.mouse.move(to.x, to.y, { steps: 12 });
  await page.mouse.up();
}

async function shoot(page: Page, name: string) {
  if (SCREENSHOTS)
    await page.screenshot({ path: `${SCREENSHOTS}/${name}.png` });
}

test.describe('planned and logged time on the calendar grid', () => {
  // Class web-cal-session-blocks: when this fails, a task's planned or
  // logged time is missing from the week, drawn as the wrong kind, or the
  // calendar's own events beside it changed.
  test('draws planned, missed and logged time beside the events', async ({
    page,
  }) => {
    await openSessions(page);
    await expect(block(page, 'task-session:s-proposal')).toHaveCount(1);
    await expect(
      page.locator('[data-calendar-session="task-session:s-proposal"]')
    ).toHaveAttribute('data-session-kind', 'planned');
    await expect(
      page.locator('[data-calendar-session="task-session:s-budget"]')
    ).toHaveAttribute('data-session-kind', 'missed');
    await expect(
      page.locator('[data-calendar-session="task-logged:e-login"]')
    ).toHaveAttribute('data-session-kind', 'logged');
    await expect(page.locator('.fc-event', { hasText: 'Standup' })).toHaveCount(
      1
    );
    await expect(block(page, 'task-session:s-budget')).toHaveCSS(
      'border-top-style',
      'dashed'
    );
    await shoot(page, 'week-light');
    await openSessions(page, '?theme=dark');
    await shoot(page, 'week-dark');
  });

  // Class web-cal-session-plan: when this fails, dropping a task from the
  // Tasks list onto the week plans nothing, the wrong hour, or plans on the
  // all-day row; or its row never shows it planned.
  test('a task dragged onto a slot plans an hour there, and not on the all-day row', async ({
    page,
  }) => {
    await openSessions(page);
    const row = page.locator('[data-calendar-task="task-offsite"]');
    await expect(row.locator('[data-calendar-task-planned]')).toHaveCount(0);

    const allDay = await page
      .locator('.fc-timegrid-all-day-cushion, .fc-daygrid-body')
      .first()
      .boundingBox();
    const thursday = await page
      .locator('td.fc-timegrid-col[data-date="2030-01-03"]')
      .boundingBox();
    if (!allDay || !thursday) throw new Error('no all-day row');
    const preview = page.locator('.fc-event', { hasText: 'Plan the offsite' });
    const timed = await slot(page, '2030-01-03', '14:30:00');
    const rowBox = await row.boundingBox();
    if (!rowBox) throw new Error('no task row');
    const grab = {
      x: rowBox.x + rowBox.width / 2,
      y: rowBox.y + rowBox.height / 2,
    };
    await page.mouse.move(grab.x, grab.y);
    await page.mouse.down();
    await page.mouse.move(grab.x + 10, grab.y + 10, { steps: 4 });
    await page.mouse.move(timed.x, timed.y, { steps: 12 });
    await expect(preview).toHaveCount(1);
    await page.mouse.move(
      thursday.x + thursday.width / 2,
      allDay.y + allDay.height / 2,
      { steps: 12 }
    );
    await expect(preview).toHaveCount(0);
    await page.mouse.up();
    expect(await recorded(page, 'planned')).toEqual([]);
    // The refused row slides back to the list before it can be dragged again.
    await expect(page.locator('.fc-event-dragging')).toHaveCount(0);

    await dragTo(page, row, await slot(page, '2030-01-03', '14:30:00'));
    await expect
      .poll(() => recorded(page, 'planned'))
      .toEqual([
        {
          taskId: 'task-offsite',
          start: '2030-01-03T19:30:00.000Z',
          end: '2030-01-03T20:30:00.000Z',
        },
      ]);
    await expect(
      page.locator('.fc-event', { hasText: 'Plan the offsite' })
    ).toHaveCount(1);
    await expect(row.locator('[data-calendar-task-planned]')).toHaveCount(1);
    await shoot(page, 'planned-by-drag');
  });

  // Class web-cal-session-move: when this fails, dragging a planned block
  // does not move it, Option-drag moves instead of copying, or a logged
  // block can be dragged away from when the time was spent.
  test('a block moves by drag and copies with Option; logged time stays put', async ({
    page,
  }) => {
    await openSessions(page);
    await dragTo(
      page,
      block(page, 'task-session:s-proposal'),
      await slot(page, '2030-01-04', '14:00:00'),
      { grabTop: true }
    );
    await expect
      .poll(() => recorded(page, 'moved'))
      .toEqual([
        {
          id: 's-proposal',
          start: '2030-01-04T19:00:00.000Z',
          end: '2030-01-04T20:00:00.000Z',
        },
      ]);

    await page.keyboard.down('Alt');
    await dragTo(
      page,
      block(page, 'task-session:s-proposal'),
      await slot(page, '2030-01-05', '09:00:00'),
      { grabTop: true }
    );
    await page.keyboard.up('Alt');
    await expect
      .poll(() => recorded(page, 'copied'))
      .toEqual([
        {
          id: 's-proposal',
          start: '2030-01-05T14:00:00.000Z',
          end: '2030-01-05T15:00:00.000Z',
        },
      ]);
    await expect(
      page.locator('.fc-event', { hasText: 'Write the proposal' })
    ).toHaveCount(3);

    const logged = block(page, 'task-logged:e-login');
    // Where the block sits in its day, wherever the grid has scrolled.
    const placement = () =>
      logged.evaluate((element) => {
        const column = element.closest('td.fc-timegrid-col');
        return {
          date: column?.getAttribute('data-date'),
          top: Math.round(
            element.getBoundingClientRect().top -
              (column?.getBoundingClientRect().top ?? 0)
          ),
        };
      });
    const before = await placement();
    await dragTo(page, logged, await slot(page, '2030-01-04', '16:00:00'), {
      grabTop: true,
    });
    expect(await recorded(page, 'moved')).toHaveLength(1);
    expect(await placement()).toEqual(before);
  });

  // Class web-cal-session-resize: when this fails, dragging a planned
  // block's edge moves the block or does nothing instead of changing its
  // length, there or right after the block moved.
  test('a block resizes by its edges, also right after it moved', async ({
    page,
  }) => {
    await openSessions(page);
    const proposal = block(page, 'task-session:s-proposal');
    const halfHour = async () => {
      const top = await slot(page, '2030-01-02', '14:00:00');
      const next = await slot(page, '2030-01-02', '14:30:00');
      return next.y - top.y;
    };
    /** Drag an edge of the block by `slots` half hours, down when positive. */
    const pull = async (end: 'start' | 'end', slots: number) => {
      await proposal.scrollIntoViewIfNeeded();
      await proposal.hover();
      const box = await proposal
        .locator(`.fc-event-resizer-${end}`)
        .boundingBox();
      if (!box) throw new Error(`no ${end} edge`);
      const x = box.x + box.width / 2;
      const y = box.y + box.height / 2;
      const dy = slots * (await halfHour());
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x, y + dy / 2, { steps: 4 });
      await page.mouse.move(x, y + dy, { steps: 8 });
      await page.mouse.up();
    };
    const lastMove = async () => (await recorded(page, 'moved')).at(-1);

    await pull('end', 1);
    await expect.poll(lastMove).toEqual({
      id: 's-proposal',
      start: '2030-01-02T19:00:00.000Z',
      end: '2030-01-02T20:30:00.000Z',
    });
    await pull('start', -1);
    await expect.poll(lastMove).toEqual({
      id: 's-proposal',
      start: '2030-01-02T18:30:00.000Z',
      end: '2030-01-02T20:30:00.000Z',
    });

    await dragTo(page, proposal, await slot(page, '2030-01-04', '09:00:00'), {
      grabTop: true,
    });
    await expect.poll(lastMove).toEqual({
      id: 's-proposal',
      start: '2030-01-04T14:00:00.000Z',
      end: '2030-01-04T16:00:00.000Z',
    });
    await pull('end', 1);
    await expect.poll(lastMove).toEqual({
      id: 's-proposal',
      start: '2030-01-04T14:00:00.000Z',
      end: '2030-01-04T16:30:00.000Z',
    });
    expect(await recorded(page, 'moved')).toHaveLength(4);
  });

  // Class web-cal-session-complete: when this fails, ticking a block's
  // circle does not complete its task, or a completed task keeps its future
  // planned time on the calendar, or loses time already started or logged.
  test('ticking a block completes its task: time ahead goes, started and logged time stays', async ({
    page,
  }) => {
    await openSessions(page);
    await block(page, 'task-session:s-proposal').getByRole('checkbox').click();
    expect(await recorded(page, 'completed')).toEqual(['task-proposal']);
    await expect(
      page.locator('.fc-event', { hasText: 'Write the proposal' })
    ).toHaveCount(0);
    expect(await recorded(page, 'selected')).toEqual([]);

    await block(page, 'task-session:s-login').getByRole('checkbox').click();
    await expect(block(page, 'task-session:s-login')).toHaveCount(1);
    await expect(block(page, 'task-logged:e-login')).toHaveCount(1);
  });

  // Class web-cal-session-details: when this fails, a block opens no
  // details, its task or actions are missing, Remove and Log leave the
  // block as it was, or closing them loses the keyboard's place.
  test('a block opens its task, time and actions; a passed block logs in one press', async ({
    page,
  }) => {
    await openSessions(page);
    await block(page, 'task-session:s-proposal').click();
    const details = page.getByRole('dialog');
    await expect(
      details.getByRole('button', { name: 'Write the proposal' })
    ).toBeVisible();
    await expect(details).toContainText('2 – 3pm');
    await expect(
      details.getByRole('button', { name: 'Start timer' })
    ).toBeVisible();
    await expect(details.getByRole('button', { name: /^Log / })).toHaveCount(0);
    await shoot(page, 'details-planned');
    await details.getByRole('button', { name: 'Write the proposal' }).click();
    expect(await recorded(page, 'openedFromBlock')).toEqual(['task-proposal']);
    await expect(details).toHaveCount(0);

    await block(page, 'task-session:s-proposal').click();
    await page
      .getByRole('dialog')
      .getByRole('button', { name: 'Remove' })
      .click();
    await expect(block(page, 'task-session:s-proposal')).toHaveCount(0);

    await block(page, 'task-session:s-budget').click();
    await page
      .getByRole('dialog')
      .getByRole('button', { name: 'Log 1h' })
      .click();
    expect(await recorded(page, 'logged')).toEqual(['s-budget']);
    await expect(block(page, 'task-session:s-budget')).toHaveCount(0);
    await expect(block(page, 'task-logged:e-s-budget')).toHaveCount(1);

    await block(page, 'task-session:s-printer').click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(block(page, 'task-session:s-printer')).toBeFocused();
  });

  // Class web-cal-session-timer: when this fails, a block whose task's
  // timer is running looks like any other, or its details offer Start
  // instead of the running count with Stop.
  test('a block shows the timer running on its task', async ({ page }) => {
    await openSessions(page, '?timer');
    const running = block(page, 'task-session:s-login');
    await expect(running).toContainText('12:34');
    const failure = await page.evaluate(() => {
      const probe = document.createElement('span');
      probe.style.color = 'var(--color-failure)';
      document.body.append(probe);
      const color = getComputedStyle(probe).color;
      probe.remove();
      return color;
    });
    await expect(running).toHaveCSS('border-top-color', failure);
    await expect(block(page, 'task-session:s-proposal')).not.toHaveCSS(
      'border-top-color',
      failure
    );
    // The now line crosses the middle of the block.
    await running.click({ position: { x: 40, y: 8 } });
    await expect(
      page
        .getByRole('dialog')
        .getByRole('button', { name: 'Stop the timer at 0:12:34' })
    ).toBeVisible();
    await shoot(page, 'timer-running');
  });
});

test.describe('planned and logged time on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  // Class web-cal-session-phone: when this fails, a phone's Day view drops
  // planned and logged time, or a tap on a block opens no sheet.
  test('the day shows its blocks, and a tap opens their details in a sheet', async ({
    page,
  }) => {
    await openSessions(page, '?view=day');
    await expect(block(page, 'task-session:s-proposal')).toHaveCount(1);
    await expect(block(page, 'task-logged:e-login')).toHaveCount(1);
    await shoot(page, 'phone-day');
    await block(page, 'task-session:s-proposal').tap();
    const sheet = page.getByRole('dialog');
    for (const name of ['Write the proposal', 'Start timer', 'Remove']) {
      await expect(sheet.getByRole('button', { name })).toBeInViewport({
        ratio: 1,
      });
    }
    await shoot(page, 'phone-details');
  });
});
