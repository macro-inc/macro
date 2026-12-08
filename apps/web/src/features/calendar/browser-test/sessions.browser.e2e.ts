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
  // A lane is half an hour and the grid snaps to quarter hours: aim at the
  // middle of the lane's first quarter hour.
  return { x: column.x + column.width / 2, y: lane.y + lane.height / 4 };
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

/** The question a task dropped on a time asks. */
const dropQuestion = (page: Page) => page.locator('[data-calendar-task-drop]');

/** The faded flag where a drop would set a due date. */
const dueFlagPreview = (page: Page) =>
  page.locator('.fc-event.calendar-task-drop-due');

/** A task's due flag on the grid. */
const dueFlag = (page: Page, taskId: string) =>
  page.locator(`[data-calendar-task-due="${taskId}"]`);

/** The day whose all-day row holds the faded flag. */
const previewDay = (page: Page) =>
  dueFlagPreview(page).evaluate((element) =>
    element.closest('[data-date]')?.getAttribute('data-date')
  );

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

  // Class web-cal-session-plan: when this fails, a task dropped from the
  // Tasks list on a time plans nothing, the wrong hour, or plans without
  // asking; or its row never shows it planned.
  test('a task dropped on a time asks first, and Enter plans an hour there', async ({
    page,
  }) => {
    await openSessions(page);
    const row = page.locator('[data-calendar-task="task-offsite"]');
    await expect(row.locator('[data-calendar-task-planned]')).toHaveCount(0);
    await dragTo(page, row, await slot(page, '2030-01-03', '14:30:00'));

    const question = dropQuestion(page);
    await expect(question.getByRole('heading')).toHaveText('Plan the offsite');
    const plan = question.getByRole('radio', { name: 'Plan time' });
    await expect(plan).toBeChecked();
    await expect(plan).toBeFocused();
    await expect(question).toContainText('Thu, Jan 3, 2:30 – 3:30pm');
    // The hour it would plan stays drawn while the question waits.
    await expect(
      page.locator('.fc-event', { hasText: 'Plan the offsite' })
    ).toHaveCount(1);
    expect(await recorded(page, 'planned')).toEqual([]);
    await shoot(page, 'drop-question-plan');

    await page.keyboard.press('Enter');
    await expect(question).toHaveCount(0);
    await expect
      .poll(() => recorded(page, 'planned'))
      .toEqual([
        {
          taskId: 'task-offsite',
          start: '2030-01-03T19:30:00.000Z',
          end: '2030-01-03T20:30:00.000Z',
        },
      ]);
    expect(await recorded(page, 'due')).toEqual([]);
    await expect(
      page.locator('.fc-event', { hasText: 'Plan the offsite' })
    ).toHaveCount(1);
    await expect(row.locator('[data-calendar-task-planned]')).toHaveCount(1);
    await expect(page.locator('.calendar-view-host')).toBeFocused();
    await shoot(page, 'planned-by-drag');
  });

  // Class web-cal-task-drop-due: when this fails, choosing Due date on a
  // dropped task plans it instead, sets the wrong time, previews nothing in
  // the day's all-day row, or the arrows take the keyboard off the choices.
  test('Due date sets the due date and time of the drop, by keyboard and by mouse', async ({
    page,
  }) => {
    await openSessions(page);
    const row = page.locator('[data-calendar-task="task-offsite"]');
    await dragTo(page, row, await slot(page, '2030-01-03', '14:30:00'));
    const question = dropQuestion(page);
    const plan = question.getByRole('radio', { name: 'Plan time' });
    const due = question.getByRole('radio', { name: 'Due date' });
    await expect(plan).toBeFocused();

    await page.keyboard.press('ArrowRight');
    await expect(due).toBeChecked();
    await expect(due).toBeFocused();
    await expect(question).toContainText('Thu, Jan 3, 2:30pm');
    await expect(
      question.getByRole('button', { name: 'Set due date' })
    ).toBeVisible();
    // A faded flag in Thursday's all-day row stands in for the hour block.
    await expect(dueFlagPreview(page)).toHaveCount(1);
    expect(await previewDay(page)).toBe('2030-01-03');
    await expect(
      page.locator('.fc-timegrid-event', { hasText: 'Plan the offsite' })
    ).toHaveCount(0);
    await shoot(page, 'drop-question-due');

    await page.keyboard.press('ArrowLeft');
    await expect(plan).toBeChecked();
    await expect(plan).toBeFocused();
    await expect(dueFlagPreview(page)).toHaveCount(0);
    await expect(
      page.locator('.fc-timegrid-event', { hasText: 'Plan the offsite' })
    ).toHaveCount(1);

    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('Enter');
    await expect(question).toHaveCount(0);
    expect(await recorded(page, 'due')).toEqual([
      { taskId: 'task-offsite', at: '2030-01-03T19:30:00.000Z', allDay: false },
    ]);
    expect(await recorded(page, 'planned')).toEqual([]);
    await expect(dueFlag(page, 'task-offsite')).toHaveCount(1);
    await expect(dueFlagPreview(page)).toHaveCount(0);

    // The same by mouse, on another task.
    await dragTo(
      page,
      page.locator('[data-calendar-task="task-budget"]'),
      await slot(page, '2030-01-04', '10:00:00')
    );
    await expect(plan).toBeChecked();
    await question.getByText('Due date', { exact: true }).click();
    await expect(due).toBeChecked();
    await question.getByRole('button', { name: 'Set due date' }).click();
    await expect(question).toHaveCount(0);
    expect((await recorded(page, 'due')).at(-1)).toEqual({
      taskId: 'task-budget',
      at: '2030-01-04T15:00:00.000Z',
      allDay: false,
    });
    expect(await recorded(page, 'planned')).toEqual([]);
  });

  // Class web-cal-task-drop-cancel: when this fails, closing the question a
  // drop asks still plans the task or sets its due date, leaves its preview
  // on the grid, or the press outside also starts a new event.
  test('Escape, Cancel, the close button or a press outside leave the task as it was', async ({
    page,
  }) => {
    await openSessions(page);
    const row = page.locator('[data-calendar-task="task-offsite"]');
    const question = dropQuestion(page);
    const preview = page.locator('.fc-event', { hasText: 'Plan the offsite' });
    const dismissals: [string, () => Promise<void>][] = [
      ['Escape', () => page.keyboard.press('Escape')],
      [
        'Cancel',
        () => question.getByRole('button', { name: 'Cancel' }).click(),
      ],
      ['Close', () => question.getByRole('button', { name: 'Close' }).click()],
      [
        'a press outside',
        async () => {
          const outside = await slot(page, '2030-01-05', '16:00:00');
          await page.mouse.click(outside.x, outside.y);
        },
      ],
    ];
    for (const [name, dismiss] of dismissals) {
      await dragTo(page, row, await slot(page, '2030-01-03', '14:30:00'));
      await expect(
        question.getByRole('radio', { name: 'Plan time' }),
        name
      ).toBeFocused();
      await page.keyboard.press('ArrowRight');
      await expect(dueFlagPreview(page), name).toHaveCount(1);
      await dismiss();
      await expect(question, name).toHaveCount(0);
      await expect(preview, name).toHaveCount(0);
      await expect(dueFlagPreview(page), name).toHaveCount(0);
    }
    expect(await recorded(page, 'planned')).toEqual([]);
    expect(await recorded(page, 'due')).toEqual([]);
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });

  // Class web-cal-task-drop-past: when this fails, a task dropped on a time
  // that has passed offers to plan it there, or opens without saying why it
  // can't.
  test('a time that has passed opens on Due date, with Plan time off', async ({
    page,
  }) => {
    await openSessions(page);
    await dragTo(
      page,
      page.locator('[data-calendar-task="task-offsite"]'),
      await slot(page, '2030-01-02', '09:00:00')
    );
    const question = dropQuestion(page);
    await expect(
      question.getByRole('radio', { name: 'Plan time' })
    ).toBeDisabled();
    const due = question.getByRole('radio', { name: 'Due date' });
    await expect(due).toBeChecked();
    await expect(due).toBeFocused();
    await expect(question).toContainText('That time has passed');
    await shoot(page, 'drop-question-past');
    await page.keyboard.press('ArrowLeft');
    await expect(due).toBeChecked();
    await page.keyboard.press('Enter');
    await expect(question).toHaveCount(0);
    expect(await recorded(page, 'due')).toEqual([
      { taskId: 'task-offsite', at: '2030-01-02T14:00:00.000Z', allDay: false },
    ]);
    expect(await recorded(page, 'planned')).toEqual([]);
  });

  test('a cancelled or superseded task read cannot reopen the drop question', async ({
    page,
  }) => {
    await openSessions(page, '?holdTaskReads');
    const offsite = page.locator('[data-calendar-task="task-offsite"]');
    const budget = page.locator('[data-calendar-task="task-budget"]');
    const target = await slot(page, '2030-01-03', '14:30:00');
    const releaseRead = () =>
      page.evaluate(() =>
        (
          window as unknown as { __releaseTaskRead: () => void }
        ).__releaseTaskRead()
      );

    await dragTo(page, offsite, target);
    await expect
      .poll(() => recorded(page, 'readTask'))
      .toEqual(['task-offsite']);
    await page.keyboard.press('Escape');
    await releaseRead();
    await expect
      .poll(() => recorded(page, 'readTaskFinished'))
      .toEqual(['task-offsite']);
    await expect(dropQuestion(page)).toHaveCount(0);

    await dragTo(page, offsite, target);
    await dragTo(page, budget, target);
    await expect.poll(() => recorded(page, 'readTask')).toHaveLength(3);
    await releaseRead();
    await expect.poll(() => recorded(page, 'readTaskFinished')).toHaveLength(2);
    await expect(dropQuestion(page)).toHaveCount(0);
    await releaseRead();
    await expect(dropQuestion(page).getByRole('heading')).toHaveText(
      'Review the budget'
    );
    await page.keyboard.press('Escape');
    expect(await recorded(page, 'planned')).toEqual([]);
    expect(await recorded(page, 'due')).toEqual([]);
  });

  test('a failed planned-session read still allows timed and all-day due drops', async ({
    page,
  }) => {
    await openSessions(page, '?sessionsUnavailable');
    const row = page.locator('[data-calendar-task="task-offsite"]');
    await dragTo(page, row, await slot(page, '2030-01-03', '14:30:00'));
    await expect(
      dropQuestion(page).getByRole('radio', { name: 'Plan time' })
    ).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('Enter');
    await expect(dropQuestion(page)).toHaveCount(0);

    const day = page.locator('td.fc-daygrid-day[data-date="2030-01-04"]');
    const target = await day.boundingBox();
    if (!target) throw new Error('no all-day target');
    await dragTo(page, row, {
      x: target.x + target.width / 2,
      y: target.y + target.height / 2,
    });
    await expect
      .poll(() => recorded(page, 'due'))
      .toEqual([
        {
          taskId: 'task-offsite',
          at: '2030-01-03T19:30:00.000Z',
          allDay: false,
        },
        {
          taskId: 'task-offsite',
          at: '2030-01-04T05:00:00.000Z',
          allDay: true,
        },
      ]);
    expect(await recorded(page, 'planned')).toEqual([]);
    await expect(dropQuestion(page)).toHaveCount(0);
  });

  // Class web-cal-task-drop-replace: when this fails, a task that already
  // has a due date hides which date it replaces, or keeps its old flag once
  // the new one is set.
  test('a due date it replaces is struck through, and its flag moves', async ({
    page,
  }) => {
    await openSessions(page);
    const friday = dueFlag(page, 'task-printer');
    await expect(friday).toHaveCount(1);
    await dragTo(
      page,
      page.locator('[data-calendar-task="task-printer"]'),
      await slot(page, '2030-01-03', '14:30:00')
    );
    const question = dropQuestion(page);
    await expect(
      question.getByRole('radio', { name: 'Plan time' })
    ).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(question.locator('s')).toHaveText('Fri, Jan 4');
    await expect(question).toContainText('Was due Fri, Jan 4');
    await expect(question).toContainText('Thu, Jan 3, 2:30pm');
    await expect(
      page.locator('.fc-event.calendar-task-due-replaced')
    ).toHaveCount(1);
    await expect(dueFlagPreview(page)).toHaveCount(1);
    await shoot(page, 'drop-question-replaces');

    await page.keyboard.press('Enter');
    expect(await recorded(page, 'due')).toEqual([
      { taskId: 'task-printer', at: '2030-01-03T19:30:00.000Z', allDay: false },
    ]);
    await expect(friday).toHaveCount(1);
    expect(
      await friday.evaluate((element) =>
        element.closest('[data-date]')?.getAttribute('data-date')
      )
    ).toBe('2030-01-03');
    await expect(
      page.locator('.fc-event.calendar-task-due-replaced')
    ).toHaveCount(0);
  });

  // Class web-cal-task-drop-failed: when this fails, a plan the server
  // refuses closes the question as if it had landed, or says nothing.
  test('a refused plan keeps the question open and says why', async ({
    page,
  }) => {
    await openSessions(page, '?planFails');
    await dragTo(
      page,
      page.locator('[data-calendar-task="task-offsite"]'),
      await slot(page, '2030-01-03', '14:30:00')
    );
    const question = dropQuestion(page);
    await expect(
      question.getByRole('radio', { name: 'Plan time' })
    ).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(question.getByRole('alert')).toHaveText(
      'Couldn’t plan this time'
    );
    await expect(
      question.getByRole('radio', { name: 'Plan time' })
    ).toBeEnabled();
    await page.keyboard.press('Escape');
    await expect(question).toHaveCount(0);
    expect(await recorded(page, 'due')).toEqual([]);
  });

  // Class web-cal-task-drop-again: when this fails, a task that already has
  // planned time can't be planned again by a drop.
  test('a planned task dropped again gets another hour', async ({ page }) => {
    await openSessions(page);
    const blocks = page.locator('.fc-event', { hasText: 'Write the proposal' });
    await expect(blocks).toHaveCount(2);
    await dragTo(
      page,
      page.locator('[data-calendar-task="task-proposal"]'),
      await slot(page, '2030-01-04', '16:00:00')
    );
    await expect(
      dropQuestion(page).getByRole('radio', { name: 'Plan time' })
    ).toBeChecked();
    await page.keyboard.press('Enter');
    await expect
      .poll(() => recorded(page, 'planned'))
      .toEqual([
        {
          taskId: 'task-proposal',
          start: '2030-01-04T21:00:00.000Z',
          end: '2030-01-04T22:00:00.000Z',
        },
      ]);
    await expect(blocks).toHaveCount(3);
  });

  // Class web-cal-task-drop-day: when this fails, a task dropped on a day
  // (the all-day row, or a day in Month) asks a question, plans time, or
  // sets no due date; or dragging over a day previews a timed block there.
  test('a task dropped on a day sets that day as its due date, without asking', async ({
    page,
  }) => {
    await openSessions(page);
    const row = page.locator('[data-calendar-task="task-offsite"]');
    const allDay = await page
      .locator('.fc-timegrid-all-day-cushion, .fc-daygrid-body')
      .first()
      .boundingBox();
    const thursday = await page
      .locator('td.fc-timegrid-col[data-date="2030-01-03"]')
      .boundingBox();
    if (!allDay || !thursday) throw new Error('no all-day row');
    const rowBox = await row.boundingBox();
    if (!rowBox) throw new Error('no task row');
    const grab = {
      x: rowBox.x + rowBox.width / 2,
      y: rowBox.y + rowBox.height / 2,
    };
    await page.mouse.move(grab.x, grab.y);
    await page.mouse.down();
    await page.mouse.move(grab.x + 10, grab.y + 10, { steps: 4 });
    await page.mouse.move(
      thursday.x + thursday.width / 2,
      allDay.y + allDay.height / 2,
      { steps: 12 }
    );
    // Over the all-day row the drag shows the flag it would set.
    await expect(dueFlagPreview(page)).toHaveCount(1);
    await expect(dueFlagPreview(page)).toContainText('Plan the offsite');
    await shoot(page, 'drag-over-all-day');
    await page.mouse.up();
    await expect(dropQuestion(page)).toHaveCount(0);
    await expect
      .poll(() => recorded(page, 'due'))
      .toEqual([
        {
          taskId: 'task-offsite',
          at: '2030-01-03T05:00:00.000Z',
          allDay: true,
        },
      ]);
    expect(await recorded(page, 'planned')).toEqual([]);
    await expect(dueFlag(page, 'task-offsite')).toHaveCount(1);
    await expect(page.locator('.fc-event-dragging')).toHaveCount(0);

    await openSessions(page, '?view=month');
    const day = await page
      .locator('td.fc-daygrid-day[data-date="2030-01-10"]')
      .boundingBox();
    if (!day) throw new Error('no day in the month');
    await dragTo(page, page.locator('[data-calendar-task="task-budget"]'), {
      x: day.x + day.width / 2,
      y: day.y + day.height / 2,
    });
    await expect(dropQuestion(page)).toHaveCount(0);
    await expect
      .poll(() => recorded(page, 'due'))
      .toEqual([
        {
          taskId: 'task-budget',
          at: '2030-01-10T05:00:00.000Z',
          allDay: true,
        },
      ]);
    expect(await recorded(page, 'planned')).toEqual([]);
    await expect(dueFlag(page, 'task-budget')).toHaveCount(1);
    await shoot(page, 'due-by-month-drop');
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

test('a newly added undated sidebar task still asks Plan time or Due date when dragged', async ({
  page,
}) => {
  await openSessions(page, '?addTask');
  const row = page.locator('[data-calendar-task="task-offsite"]');
  await expect(row).toHaveCount(0);
  await page.getByRole('button', { name: 'Add a task', exact: true }).click();
  await page.getByRole('combobox', { name: 'Search tasks' }).fill('offsite');
  await page
    .getByRole('option', { name: 'Plan the offsite', exact: true })
    .click();
  await expect(row).toBeVisible();
  expect(await recorded(page, 'planned')).toEqual([]);
  expect(await recorded(page, 'due')).toEqual([]);
  await dragTo(page, row, await slot(page, '2030-01-03', '14:30:00'));
  await expect(
    dropQuestion(page).getByRole('radio', { name: 'Plan time' })
  ).toBeChecked();
  await expect(
    dropQuestion(page).getByRole('radio', { name: 'Due date' })
  ).toBeVisible();
  expect(await recorded(page, 'planned')).toEqual([]);
  expect(await recorded(page, 'due')).toEqual([]);
  await page.keyboard.press('Escape');
});
