import { expect, type Page, test } from '@playwright/test';

const row = (page: Page, id: string) =>
  page.locator(`[data-suggestion="${id}"]`);
const rows = (page: Page) => page.locator('[data-suggestion]');
const title = (page: Page) => page.locator('section header h1');
const requests = (page: Page) => page.getByRole('list', { name: 'Requests' });
const sidebarList = (page: Page, name: string) =>
  page.locator(`[data-for-you-list="${name}"]`);
const button = (scope: ReturnType<Page['locator']>, name: string) =>
  scope.getByRole('button', { name, exact: true });
const finishRuns = (page: Page) =>
  page.getByRole('button', { name: 'Finish runs' }).click();
type Scope = ReturnType<Page['locator']>;

/** Chooses `name` from a row's "…" menu, which shows while the row is pointed at. */
async function fromMenu(page: Page, scope: Scope, name: string) {
  await scope.hover();
  await scope.locator('[data-suggestion-menu]').click();
  await page.getByRole('menuitem', { name, exact: true }).click();
}

/** Opens a row's dialog by pressing the row. */
async function openDialog(page: Page, scope: Scope) {
  await scope.locator('[data-suggestion-press]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  return dialog;
}

/** Presses `name` in a row's dialog, which closes it. */
async function inDialog(page: Page, scope: Scope, name: string) {
  const dialog = await openDialog(page, scope);
  await button(dialog, name).click();
  await expect(dialog).toHaveCount(0);
}

/** Every row on the page is the same height, whatever its state. */
async function expectEqualHeights(page: Page) {
  const heights = await rows(page).evaluateAll((elements) =>
    elements.map((element) => element.getBoundingClientRect().height)
  );
  expect(new Set(heights).size).toBe(1);
  expect(heights[0]).toBe(56);
}

for (const theme of ['dark', 'light']) {
  test(`Today lists every kind and state of suggestion as one row each in ${theme}`, async ({
    page,
  }, testInfo) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(`/?theme=${theme}`);

    await expect(title(page)).toHaveText('Today');
    await expect(rows(page)).toHaveCount(9);
    await expect(row(page, 'suggestion-failed')).toHaveAttribute(
      'data-suggestion-state',
      'failed'
    );
    await expect(row(page, 'suggestion-running')).toHaveAttribute(
      'data-suggestion-state',
      'running'
    );
    // What a run will post is on its row before Run.
    await expect(
      row(page, 'suggestion-background').locator('[data-suggestion-sends]')
    ).toHaveText('Posts the weekly status summary in #ops');
    // A run that sends nothing doesn't say so.
    await expect(
      row(page, 'suggestion-quiet').locator('[data-suggestion-sends]')
    ).toHaveCount(0);
    // A to-do names the item it is about, and how long its sender has waited.
    const reply = row(page, 'suggestion-reply');
    await expect(reply.locator('[data-suggestion-source]')).toHaveText(
      'email_thread thread-1 · Priya Shah'
    );
    await expect(reply.locator('[data-suggestion-time]')).toHaveText('2 days');
    await expect(reply.locator('[data-suggestion-drafted]')).toHaveCount(0);
    await expect(
      row(page, 'suggestion-drafted-reply').locator('[data-suggestion-drafted]')
    ).toHaveText(' · A reply is drafted');
    await expectEqualHeights(page);
    await page.screenshot({
      path: testInfo.outputPath(`for-you-${theme}.png`),
    });
    expect(errors).toEqual([]);
  });
}

test('the sidebar lists Today, To do, Suggestions and Done with their counts, and switches between them', async ({
  page,
}) => {
  await page.goto('/');
  await expect(sidebarList(page, 'today')).toContainText('Today9');
  await expect(sidebarList(page, 'toDo')).toContainText('To do3');
  await expect(sidebarList(page, 'suggestions')).toContainText('Suggestions6');
  await expect(sidebarList(page, 'done')).toContainText('Done1');
  await expect(sidebarList(page, 'today')).toHaveAttribute(
    'aria-current',
    'page'
  );

  await sidebarList(page, 'toDo').click();
  await expect(title(page)).toHaveText('To do');
  await expect(rows(page)).toHaveCount(3);
  await expect(row(page, 'suggestion-reply')).toBeVisible();

  await sidebarList(page, 'suggestions').click();
  await expect(rows(page)).toHaveCount(6);
  await expect(row(page, 'suggestion-routine')).toBeVisible();

  await sidebarList(page, 'done').click();
  await expect(rows(page)).toHaveCount(1);
  const done = row(page, 'suggestion-done');
  await expect(done).toHaveAttribute('data-suggestion-state', 'done');
  await expect(done.locator('[data-suggestion-time]')).toBeVisible();
  // Pressing a done row opens its dialog: what its run did, and Open, which
  // opens what it left.
  const doneDialog = await openDialog(page, done);
  await expect(doneDialog.locator('[data-suggestion-work]')).toContainText(
    'Summarize this week and post it.'
  );
  await expect(doneDialog.locator('[data-suggestion-menu]')).toHaveCount(0);
  await expect(doneDialog.locator('[data-suggestion-away]')).toHaveCount(0);
  await button(doneDialog, 'Open').click();
  await expect(doneDialog).toHaveCount(0);
  await expect(requests(page)).toContainText('open');
});

for (const theme of ['dark', 'light']) {
  test(`Today groups rows by section, under the rows in none, in ${theme}`, async ({
    page,
  }, testInfo) => {
    await page.goto(`/?scenario=topics&theme=${theme}`);

    const groups = page.locator('[data-suggestion-group]');
    // In the order of their first rows, a section of one row too.
    await expect(groups.locator('h2')).toHaveText([
      'Customers',
      'Events',
      'Marketing',
    ]);
    await expect(
      page
        .getByRole('group', { name: 'Customers' })
        .locator('[data-suggestion]')
    ).toHaveCount(3);
    await expect(
      page.getByRole('group', { name: 'Events' }).locator('[data-suggestion]')
    ).toHaveCount(2);
    await expect(
      page
        .getByRole('group', { name: 'Marketing' })
        .locator('[data-suggestion="suggestion-review"]')
    ).toBeVisible();
    // The rows in no section come first, under no heading.
    const rest = page.locator('[data-suggestion-group=""]');
    await expect(rest.locator('[data-suggestion]')).toHaveCount(3);
    await expect(rest.locator('h2')).toHaveCount(0);
    await expect(
      page.locator('[data-suggestion-group]').first()
    ).toHaveAttribute('data-suggestion-group', '');
    await expectEqualHeights(page);
    await page.screenshot({
      path: testInfo.outputPath(`for-you-topics-${theme}.png`),
    });
  });
}

test('the sidebar lists topics with their counts, and choosing one shows its rows alone', async ({
  page,
}) => {
  await page.goto('/?scenario=topics');
  const topics = page.locator('[data-for-you-topic]');
  await expect(topics).toHaveText(['Customers3', 'Events2', 'Marketing1']);

  await topics.first().click();
  await expect(title(page)).toHaveText('Customers');
  await expect(rows(page)).toHaveCount(3);
  await expect(page.locator('[data-suggestion-group] h2')).toHaveCount(0);
  await expect(topics.first()).toHaveAttribute('aria-current', 'page');
  await expect(sidebarList(page, 'today')).not.toHaveAttribute(
    'aria-current',
    'page'
  );

  await topics.nth(1).click();
  await expect(title(page)).toHaveText('Events');

  await topics.first().click();
  await expect(title(page)).toHaveText('Customers');
  await page.reload();
  await expect(title(page)).toHaveText('Customers');
  await expect(rows(page)).toHaveCount(3);

  await sidebarList(page, 'toDo').click();
  await expect(title(page)).toHaveText('To do');
  await expect(page.locator('[data-suggestion-group] h2')).toHaveCount(0);
});

test('a topic stays together while its rows settle, and its count follows', async ({
  page,
}) => {
  await page.goto('/?scenario=topics&topic=area:events');
  await expect(rows(page)).toHaveCount(2);
  const composer = row(page, 'suggestion-composer');
  await fromMenu(page, composer, 'Dismiss');
  await expect(composer).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(page.locator('[data-for-you-topic="area:events"]')).toHaveText(
    'Events1'
  );
  await expect(rows(page)).toHaveCount(2);

  await sidebarList(page, 'today').click();
  await expect(
    page.getByRole('group', { name: 'Events' }).locator('[data-suggestion]')
  ).toHaveCount(2);
});

test('a link to a topic that groups nothing shows Today', async ({ page }) => {
  await page.goto('/?scenario=topics&topic=area:legal');
  await expect(title(page)).toHaveText('Today');
  await expect(rows(page)).toHaveCount(9);
});

test('a topic asked for is shown while it groups rows', async ({ page }) => {
  await page.goto('/?scenario=topics&list=done&topic=area:events');
  await expect(title(page)).toHaveText('Events');
  await page.getByRole('button', { name: 'Lose topic' }).click();
  await expect(title(page)).toHaveText('Today');
  await page.getByRole('button', { name: 'Read feed' }).click();
  await expect(title(page)).toHaveText('Events');
});

test('a topic missing from a cached feed is still asked for once it is read again', async ({
  page,
}) => {
  await page.goto('/?scenario=cached&topic=area:customers');
  await expect(title(page)).toHaveText('Today');
  await expect(page).toHaveURL(/topic=area(:|%3A)customers/);

  await page.getByRole('button', { name: 'Read feed' }).click();
  await expect(title(page)).toHaveText('Customers');
  await expect(rows(page)).toHaveCount(3);
  await expect(page).toHaveURL(/topic=area(:|%3A)customers/);
});

test('a linked row that a feed read moves under a topic is not scrolled to again', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 260 });
  await page.goto('/?scenario=cached&suggestion=suggestion-quiet');
  const scroller = page.locator('section[aria-label="Today"]');
  const top = () => scroller.evaluate((element) => element.scrollTop);
  await expect.poll(top).toBeGreaterThan(0);
  await scroller.evaluate((element) => element.scrollTo({ top: 0 }));

  await page.getByRole('button', { name: 'Read feed' }).click();
  await expect(
    page.locator(
      '[data-suggestion-group]:not([data-suggestion-group=""]) [data-suggestion="suggestion-quiet"]'
    )
  ).toBeVisible();
  expect(await top()).toBe(0);
});

test('reading the feed again leaves a topic where it was scrolled to', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 260 });
  await page.goto('/?scenario=topics&topic=area:customers');
  await expect(rows(page)).toHaveCount(3);
  const scroller = page.locator('section[aria-label="Customers"]');
  await scroller.evaluate((element) => element.scrollTo({ top: 60 }));
  await page.getByRole('button', { name: 'Read feed' }).click();
  await expect(rows(page)).toHaveCount(3);
  expect(await scroller.evaluate((element) => element.scrollTop)).toBe(60);

  // Choosing another topic still starts it at its top.
  await page.locator('[data-for-you-topic="area:events"]').click();
  await expect(title(page)).toHaveText('Events');
  expect(
    await page
      .locator('section[aria-label="Events"]')
      .evaluate((element) => element.scrollTop)
  ).toBe(0);
});

test('the Routines section links to ideas and saved routines', async ({
  page,
}) => {
  await page.goto('/');
  const ideas = page.locator('[data-for-you-routines="ideas"]');
  await expect(ideas).toContainText('Ideas');
  await expect(ideas).toContainText('3');
  // A routine proposed since the last visit waits in Suggestions.
  await expect(ideas.getByRole('img', { name: 'New idea' })).toBeVisible();
  await expect(
    page.locator('[data-for-you-routines="routines"]')
  ).toContainText('Your routines6');

  await ideas.click();
  await page.locator('[data-for-you-routines="routines"]').click();
  await expect(requests(page).getByText('routines')).toHaveCount(2);
});

test('pointing at a to-do swaps its age for its menu, without moving anything, and the menu holds its actions', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  const before = await review.boundingBox();
  const actions = review.locator('[data-suggestion-hover]');
  await expect(actions).toHaveCSS('opacity', '0');
  // Nothing on a waiting row is a button to take it up: the row opens it.
  await expect(button(review, 'Open')).toHaveCount(0);

  await review.hover();
  await expect(actions).toHaveCSS('opacity', '1');
  await expect(review.locator('[data-suggestion-time]')).toHaveCSS(
    'opacity',
    '0'
  );
  expect(await review.boundingBox()).toEqual(before);
  await review.locator('[data-suggestion-menu]').click();
  // Not its main action: that is in its dialog, beside what it sends.
  await expect(page.getByRole('menuitem')).toHaveText(['Mark done', 'Dismiss']);
  await page.screenshot({ path: testInfo.outputPath('menu.png') });
  // The menu holds the row open while the pointer leaves it.
  await page.mouse.move(0, 0);
  await expect(actions).toHaveCSS('opacity', '1');
  await page.keyboard.press('Escape');

  // Taking a reply up doesn't finish it, so it has no mark done.
  const reply = row(page, 'suggestion-reply');
  await reply.hover();
  await reply.locator('[data-suggestion-menu]').click();
  await expect(page.getByRole('menuitem')).toHaveText(['Dismiss']);
});

test("a row's menu keeps its focused item through a feed read", async ({
  page,
}) => {
  await page.goto('/?scenario=topics');
  const review = row(page, 'suggestion-review');
  await review.locator('[data-suggestion-menu]').press('Enter');
  await page.keyboard.press('End');
  const dismiss = page.getByRole('menuitem', { name: 'Dismiss', exact: true });
  await expect(dismiss).toBeFocused();
  // Read the feed without moving focus out of the menu.
  await page.evaluate(() => {
    for (const element of document.querySelectorAll('footer button')) {
      if (element.textContent?.trim() === 'Read feed') {
        element.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      }
    }
  });
  await expect(dismiss).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(review).toHaveAttribute('data-suggestion-state', 'dismissed');
});

test('a row keeps room for its age, so a cut title never runs into it', async ({
  page,
}) => {
  await page.goto('/');
  const reply = row(page, 'suggestion-reply');
  // The row's end is sized to its controls; an age wider than them must
  // widen it, not spill over the title's column.
  const end = await reply.locator('[data-suggestion-end]').boundingBox();
  const time = await reply.locator('[data-suggestion-time]').boundingBox();
  if (!end || !time) throw new Error('the row has no end or no age');
  expect(time.x).toBeGreaterThanOrEqual(end.x);
});

test('pressing a row opens its dialog: what it does, what it sends, what it is about, and its actions', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const run = row(page, 'suggestion-background');
  const dialog = await openDialog(page, run);
  await expect(dialog.getByRole('heading', { level: 2 })).toHaveText(
    'Post the weekly status summary'
  );
  await expect(dialog.locator('[data-suggestion-sends]')).toHaveText(
    'Posts the weekly status summary in #ops'
  );
  // What it sends heads the card that holds what it will do.
  await expect(
    dialog.locator('[data-suggestion-work] [data-suggestion-sends]')
  ).toBeVisible();
  await expect(button(dialog, 'Run')).toBeVisible();
  // Dismiss is its own button; the rest is in "…".
  await expect(button(dialog, 'Dismiss')).toBeVisible();
  await dialog.locator('[data-suggestion-menu]').click();
  await expect(page.getByRole('menuitem')).toHaveText(['Edit in chat']);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await page.screenshot({ path: testInfo.outputPath('dialog-run.png') });
  await button(dialog, 'Close').click();
  await expect(dialog).toHaveCount(0);
  // Opening it took nothing up.
  await expect(
    requests(page).getByText('accept suggestion-background')
  ).toHaveCount(0);

  const reply = await openDialog(page, row(page, 'suggestion-drafted-reply'));
  // The draft is a card headed by who it answers, its thread beside it.
  await expect(reply.locator('[data-suggestion-work]')).toContainText(
    'Reply to Priya Shah'
  );
  await expect(reply.locator('[data-suggestion-work]')).toContainText(
    'The terms are unchanged; only the price moved.'
  );
  await expect(reply.locator('[data-suggestion-source]')).toHaveCount(1);
  await page.screenshot({ path: testInfo.outputPath('dialog-reply.png') });
  await reply.locator('[data-suggestion-source]').click();
  await expect(reply).toHaveCount(0);
  await expect(requests(page)).toContainText('open email_thread');
});

test('a draft with no text still names who it goes to, and keeps a cited message', async ({
  page,
}) => {
  await page.goto('/?scenario=bare-draft');
  const reply = await openDialog(page, row(page, 'suggestion-drafted-reply'));
  await expect(reply.locator('[data-suggestion-work]')).toHaveText(
    /Reply to Priya Shah/
  );
  // The thread beside the card, and the one message it cites under About.
  await expect(
    reply.locator('[data-suggestion-work] [data-suggestion-source]')
  ).toHaveCount(1);
  await expect(reply.getByText('About')).toBeVisible();
  await expect(reply.locator('[data-suggestion-source]')).toHaveCount(2);
  await expect(button(reply, 'Open draft')).toBeVisible();
});

test('a chat and a routine show what they open or turn on in the dialog’s card', async ({
  page,
}) => {
  await page.goto('/');
  const chat = await openDialog(page, row(page, 'suggestion-composer'));
  const chatCard = chat.locator('[data-suggestion-work]');
  await expect(chatCard).toContainText('Opens a chat with');
  await expect(chatCard).toContainText(
    'Draft a one-page brief for the budget review.'
  );
  await expect(button(chat, 'Open chat')).toBeVisible();
  await button(chat, 'Close').click();
  await expect(chat).toHaveCount(0);

  await sidebarList(page, 'suggestions').click();
  const routine = await openDialog(page, row(page, 'suggestion-routine'));
  const routineCard = routine.locator('[data-suggestion-work]');
  await expect(routineCard).toContainText('Runs Fridays at 9:00 AM');
  await expect(routineCard).toContainText(
    'list the deliveries vendors confirmed this week'
  );
  await expect(button(routine, 'Turn on')).toBeVisible();
  await expect(button(routine, 'Dismiss')).toBeVisible();
});

test('marking a to-do done keeps it in place, struck through, with Undo there and in a toast', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  await fromMenu(page, review, 'Mark done');

  await expect(review).toHaveAttribute('data-suggestion-state', 'markedDone');
  await expect(review).toContainText(
    'Done just now · Stays here until you leave this page'
  );
  await expect(review.locator('#suggestion-title-suggestion-review')).toHaveCSS(
    'text-decoration-line',
    'line-through'
  );
  await expect(requests(page)).toContainText('accept suggestion-review');
  await expect(sidebarList(page, 'today')).toContainText('Today8');
  await expect(sidebarList(page, 'toDo')).toContainText('To do2');
  const toast = page.getByText('Marked done', { exact: true });
  await expect(toast).toBeVisible();
  await expectEqualHeights(page);
  await page.screenshot({ path: testInfo.outputPath('marked-done.png') });

  await button(review, 'Undo').click();
  await expect(review).toHaveAttribute('data-suggestion-state', 'open');
  await expect(requests(page)).toContainText('restore suggestion-review');
  await expect(sidebarList(page, 'today')).toContainText('Today9');
});

test('the toast’s Undo opens a marked-done to-do again', async ({ page }) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  await fromMenu(page, review, 'Mark done');
  await expect(review).toHaveAttribute('data-suggestion-state', 'markedDone');

  await page
    .locator('[data-sonner-toast], [role="status"], li')
    .filter({ hasText: 'Marked done' })
    .getByRole('button', { name: 'Undo' })
    .first()
    .click();
  await expect(review).toHaveAttribute('data-suggestion-state', 'open');
});

test('a run can be stopped: it says it is stopping, then is open again', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const run = row(page, 'suggestion-background');
  await inDialog(page, run, 'Run');

  await expect(run).toHaveAttribute('data-suggestion-state', 'running');
  await expect(run).toContainText(
    'Posts the weekly status summary in #ops · Running…'
  );
  await page.screenshot({ path: testInfo.outputPath('running.png') });
  // A running row's dialog offers Stop in place of Run.
  await inDialog(page, run, 'Stop');

  await expect(requests(page)).toContainText('stop suggestion-background');
  await expect(run).toContainText('Stopping…');
  const dialog = await openDialog(page, run);
  await expect(button(dialog, 'Stop')).toBeDisabled();
  await page.keyboard.press('Escape');

  await finishRuns(page);
  await expect(run).toHaveAttribute('data-suggestion-state', 'open');
  await expect(button(await openDialog(page, run), 'Run')).toBeVisible();
});

test('a run that finishes says what it did in one line, and Open opens its session', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const run = row(page, 'suggestion-background');
  await inDialog(page, run, 'Run');
  await expect(run).toHaveAttribute('data-suggestion-state', 'running');

  await finishRuns(page);
  await expect(run).toHaveAttribute('data-suggestion-state', 'finished');
  await expect(run.locator('[data-suggestion-report]')).toHaveText(
    'Posted the summary in #ops with six confirmed deliveries.'
  );
  // It stays in place for the visit, and is no longer counted.
  await expect(sidebarList(page, 'today')).toContainText('Today7');
  await expectEqualHeights(page);
  await page.screenshot({ path: testInfo.outputPath('finished.png') });

  await button(run, 'Open').click();
  await expect(requests(page)).toContainText(
    'open agent_session session-suggestion-background'
  );
});

test('Turn on saves a routine suggestion switched on, in one click, with its switch and Edit', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const routine = row(page, 'suggestion-routine');
  await inDialog(page, routine, 'Turn on');

  await expect(requests(page)).toContainText('turn-on routine-draft-1');
  await expect(routine).toHaveAttribute('data-suggestion-state', 'routineOn');
  await expect(routine).toContainText('Weekly vendor digest is on');
  await expect(routine).toContainText('Runs Fridays at 9:00 AM');
  const toggle = routine.getByRole('switch', {
    name: 'Run “Weekly vendor digest”',
  });
  await expect(toggle).toBeChecked();
  await expect(
    page.getByText('Routine turned on', { exact: true })
  ).toBeVisible();
  await expectEqualHeights(page);
  await page.screenshot({ path: testInfo.outputPath('routine-on.png') });

  await toggle.click({ force: true });
  await expect(requests(page)).toContainText('routine routine-1 off');
  await expect(toggle).not.toBeChecked();
  // Off, the row stops saying it is on and when it runs.
  await expect(routine).toContainText('Weekly vendor digest is off');
  await expect(routine).toContainText('Won’t run until you turn it back on');
  await expect(routine).not.toContainText('Runs Fridays');
  await expectEqualHeights(page);

  await button(routine, 'Edit').click();
  await expect(requests(page)).toContainText('open scheduled_action routine-1');
});

test('a dismissal is sent at once, and the row stays in place with Undo', async ({
  page,
}) => {
  await page.goto('/');
  const composer = row(page, 'suggestion-composer');
  await fromMenu(page, composer, 'Dismiss');

  await expect(composer).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(composer).toContainText('Dismissed');
  await expect(requests(page)).toContainText('dismiss suggestion-composer');
  await expect(sidebarList(page, 'today')).toContainText('Today8');
  await expectEqualHeights(page);

  await button(composer, 'Undo').click();
  await expect(composer).toHaveAttribute('data-suggestion-state', 'open');
  await expect(requests(page)).toContainText('restore suggestion-composer');
});

test('dismissing a running suggestion says its run is stopped', async ({
  page,
}) => {
  await page.goto('/');
  const running = row(page, 'suggestion-running');
  await fromMenu(page, running, 'Stop the run and dismiss');

  await expect(running).toContainText('Dismissed, and its run was stopped');
});

test('a refused dismissal leaves the row and says it didn’t work', async ({
  page,
}) => {
  await page.goto('/?scenario=dismiss-refused');
  const composer = row(page, 'suggestion-composer');
  await fromMenu(page, composer, 'Dismiss');

  await expect(composer).toHaveAttribute('data-suggestion-state', 'open');
  await expect(composer.getByRole('alert')).toHaveText(
    'That didn’t work. Try again.'
  );
  await expectEqualHeights(page);
});

test('an Undo the server refuses keeps the row and says it may be too late', async ({
  page,
}) => {
  await page.goto('/?scenario=restore-refused');
  const composer = row(page, 'suggestion-composer');
  await fromMenu(page, composer, 'Dismiss');
  await button(composer, 'Undo').click();

  await expect(composer).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(composer.getByRole('alert')).toContainText('It may be too late');
});

test('Open chat opens the composer, and Edit in chat looks at a run without starting it', async ({
  page,
}) => {
  await page.goto('/');
  await inDialog(page, row(page, 'suggestion-composer'), 'Open chat');
  await expect(requests(page)).toContainText('composer');

  const quiet = row(page, 'suggestion-quiet');
  await fromMenu(page, quiet, 'Edit in chat');
  await expect(quiet).toHaveAttribute('data-suggestion-state', 'open');
  await expect(requests(page).getByText('accept suggestion-quiet')).toHaveCount(
    0
  );
});

test('a failed run says so and Retry runs it again', async ({ page }) => {
  await page.goto('/');
  const failed = row(page, 'suggestion-failed');
  await expect(failed).toContainText('The run didn’t finish');
  await inDialog(page, failed, 'Retry');
  await expect(requests(page)).toContainText('accept suggestion-failed');
  await expect(failed).toHaveAttribute('data-suggestion-state', 'running');
});

test('a to-do opens its draft, and one without a draft opens its thread', async ({
  page,
}) => {
  await page.goto('/');
  const drafted = row(page, 'suggestion-drafted-reply');
  await inDialog(page, drafted, 'Open draft');
  await expect(requests(page)).toContainText('draft');

  const reply = row(page, 'suggestion-reply');
  await inDialog(page, reply, 'Open');
  await expect(requests(page)).toContainText('open email_thread thread-1');
  // Opening the thread isn't replying: the row stays open.
  await expect(reply).toHaveAttribute('data-suggestion-state', 'open');

  await page.getByRole('button', { name: 'Send replies' }).click();
  await expect(reply).toHaveAttribute('data-suggestion-state', 'markedDone');
});

for (const theme of ['dark', 'light']) {
  test(`with nothing waiting, Today says you’re all caught up in ${theme}`, async ({
    page,
  }, testInfo) => {
    await page.goto(`/?theme=${theme}&scenario=done`);
    const caughtUp = page.locator('[data-suggestions-caught-up]');
    await expect(caughtUp).toContainText('You’re all caught up');
    await expect(caughtUp).toContainText('1 thing done today.');
    await expect(page.locator('[data-suggestions-date]')).toContainText(
      '· Nothing needs you right now'
    );
    await page.screenshot({
      path: testInfo.outputPath(`caught-up-${theme}.png`),
    });

    await button(caughtUp, 'Browse routines').click();
    await expect(requests(page)).toContainText('routines');
    await button(caughtUp, 'See what’s done').click();
    await expect(title(page)).toHaveText('Done');
    await expect(rows(page)).toHaveCount(1);
  });
}

test('finishing the last thing in Today shows all caught up above what was finished', async ({
  page,
}) => {
  await page.goto('/?scenario=empty');
  await expect(page.locator('[data-suggestions-caught-up]')).toContainText(
    'New suggestions show up here'
  );
  await sidebarList(page, 'toDo').click();
  await expect(page.locator('[data-suggestions-empty]')).toHaveText(
    'Nothing is waiting on you.'
  );
});

test('the suggestion a link names is scrolled to, in its place', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 420 });
  await page.goto('/?suggestion=suggestion-failed');

  await expect(row(page, 'suggestion-failed')).toBeInViewport();
  await expect(rows(page).first()).toHaveAttribute(
    'data-suggestion',
    'suggestion-drafted-reply'
  );
  await expect(
    row(page, 'suggestion-failed').locator('[data-suggestion-press]')
  ).toBeFocused();
});

test('a link to a suggestion For you already shows scrolls to it', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 420 });
  await page.goto('/');
  await expect(rows(page).first()).toBeInViewport();
  await expect(row(page, 'suggestion-failed')).not.toBeInViewport();

  // As the app's link does with For you open in another split: the same
  // view, now naming one suggestion.
  await page.evaluate(() => {
    history.pushState(null, '', '/?suggestion=suggestion-failed');
    dispatchEvent(new PopStateEvent('popstate'));
  });

  await expect(row(page, 'suggestion-failed')).toBeInViewport();
});

/** Show `id` as the app's link does with For you open in another split. */
const linkTo = (page: Page, id: string) =>
  page.evaluate((id) => {
    history.pushState(null, '', `/?suggestion=${id}`);
    dispatchEvent(new PopStateEvent('popstate'));
  }, id);

test('a link to a suggestion gives its row the keyboard, and the arrow keys go on from there', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 420 });
  await page.goto('/');
  await expect(rows(page).first()).toBeInViewport();
  // The keyboard is outside For you, as on the thread the link is in.
  await page.getByRole('button', { name: 'Finish runs' }).focus();

  await linkTo(page, 'suggestion-failed');

  const press = row(page, 'suggestion-failed').locator(
    '[data-suggestion-press]'
  );
  await expect(press).toBeFocused();
  const scroller = row(page, 'suggestion-failed').locator(
    'xpath=ancestor::section[1]'
  );
  const top = await scroller.evaluate((element) => element.scrollTop);
  expect(top).toBeGreaterThan(0);
  await page.keyboard.press('ArrowUp');
  await expect
    .poll(() => scroller.evaluate((element) => element.scrollTop))
    .toBeLessThan(top);
});

test('a link to a suggestion in a split that is not active gives its row the keyboard once the split is', async ({
  page,
}) => {
  await page.goto('/?inactive&suggestion=suggestion-failed');
  await expect(row(page, 'suggestion-failed')).toBeInViewport();
  const press = row(page, 'suggestion-failed').locator(
    '[data-suggestion-press]'
  );
  await expect(press).not.toBeFocused();

  await page.getByRole('button', { name: 'Activate split' }).click();

  await expect(press).toBeFocused();
});

test('a link to a suggestion gives its row the keyboard from the split it opened in, and from a feed that loads after', async ({
  page,
}) => {
  await page.goto('/?scenario=loading');
  const split = page.locator('[data-for-you-split]');
  // The split focus tracker gives an opened split the keyboard on itself.
  await split.focus();

  await linkTo(page, 'suggestion-failed');
  await page.getByRole('button', { name: 'Read feed' }).dispatchEvent('click');

  await expect(
    row(page, 'suggestion-failed').locator('[data-suggestion-press]')
  ).toBeFocused();
});

test('a link to a suggestion leaves a field outside every split its keyboard', async ({
  page,
}) => {
  await page.goto('/?scenario=loading');
  const search = page.getByRole('textbox', { name: 'App search' });
  await search.focus();

  await linkTo(page, 'suggestion-failed');
  await page.getByRole('button', { name: 'Read feed' }).dispatchEvent('click');

  await expect(row(page, 'suggestion-failed')).toBeVisible();
  await expect(search).toBeFocused();
});

test('a link to a suggestion leaves the keyboard where the person put it in For you', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 420 });
  await page.goto('/');
  await expect(rows(page).first()).toBeInViewport();
  const today = sidebarList(page, 'today');
  await today.focus();

  await linkTo(page, 'suggestion-failed');

  await expect(row(page, 'suggestion-failed')).toBeInViewport();
  await expect(today).toBeFocused();
});

test('Run on a suggestion that changed shows the new text and starts nothing until pressed again', async ({
  page,
}) => {
  await page.goto('/?scenario=changed');
  const suggestion = row(page, 'suggestion-background');
  await inDialog(page, suggestion, 'Run');

  // Where the new version posts comes first, before the note.
  await expect(suggestion.locator('[data-suggestion-changed]')).toHaveText(
    /^Posts the weekly status summary in #leadership · /
  );
  // Run is one press away, so where the new version posts is still said.
  await expect(suggestion.locator('[data-suggestion-sends]')).toHaveText(
    'Posts the weekly status summary in #leadership'
  );
  await expect(suggestion).toHaveAttribute('data-suggestion-state', 'open');
  await expectEqualHeights(page);

  await inDialog(page, suggestion, 'Run');
  await expect(suggestion).toHaveAttribute('data-suggestion-state', 'running');
  await expect(suggestion.locator('[data-suggestion-changed]')).toHaveCount(0);
});

test('Run takes up the version its dialog showed, even if the feed rewrites it as the dialog closes', async ({
  page,
}) => {
  await page.goto('/');
  const run = row(page, 'suggestion-background');
  const dialog = await openDialog(page, run);
  await expect(dialog.locator('[data-suggestion-sends]')).toHaveText(
    'Posts the weekly status summary in #ops'
  );
  // Run, and in the same task a rewrite reaches the feed: the run would post
  // somewhere the dialog never said.
  await page.evaluate(() => {
    document
      .querySelector<HTMLButtonElement>('[data-suggestion-primary]')
      ?.click();
    for (const element of document.querySelectorAll('footer button')) {
      if (element.textContent?.trim() === 'Rewrite run') {
        element.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      }
    }
  });
  await expect(dialog).toHaveCount(0);
  await expect(requests(page)).toContainText('refused suggestion-background');
  await expect(run).toHaveAttribute('data-suggestion-state', 'open');
  await expect(run.locator('[data-suggestion-changed]')).toHaveText(
    /^Posts the weekly status summary in #leadership · /
  );
});

test('Mark done takes the version its dialog showed, even if the feed rewrites it as the dialog closes', async ({
  page,
}) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  const dialog = await openDialog(page, review);
  await dialog.locator('[data-suggestion-menu]').click();
  const markDone = page.getByRole('menuitem', { name: 'Mark done' });
  // Mark done, and in the same task a rewrite reaches the feed: it would mark
  // done a suggestion the dialog never showed.
  await markDone.evaluate((element) => {
    element.addEventListener(
      'click',
      () =>
        queueMicrotask(() => {
          for (const button of document.querySelectorAll('footer button')) {
            if (button.textContent?.trim() === 'Rewrite review') {
              button.dispatchEvent(new MouseEvent('click', { bubbles: true }));
            }
          }
        }),
      { once: true, capture: true }
    );
  });
  await markDone.click();
  await expect(dialog).toHaveCount(0);
  await expect(requests(page)).toContainText('refused suggestion-review');
  await expect(review).toHaveAttribute('data-suggestion-state', 'open');
  await expect(review.locator('[data-suggestion-press]')).toContainText(
    'Review a different, newly assigned decision'
  );
});

test("closing a row's dialog leaves focus the person already moved to another row", async ({
  page,
}) => {
  await page.goto('/');
  await openDialog(page, row(page, 'suggestion-review'));
  const other = row(page, 'suggestion-background').locator(
    '[data-suggestion-press]'
  );
  // Close, and in the same task focus moves to another row's title.
  await page.evaluate(() => {
    document
      .querySelector<HTMLButtonElement>(
        '[data-suggestion-dialog] button[aria-label="Close"]'
      )
      ?.click();
    document
      .querySelector<HTMLElement>(
        '[data-suggestion="suggestion-background"] [data-suggestion-press]'
      )
      ?.focus();
  });
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(other).toBeFocused();
});

test("closing a row's dialog leaves focus another dialog took", async ({
  page,
}) => {
  await page.goto('/');
  await openDialog(page, row(page, 'suggestion-review'));
  // Close, and in the same task another dialog opens and takes focus.
  await page.evaluate(() => {
    document
      .querySelector<HTMLButtonElement>(
        '[data-suggestion-dialog] button[aria-label="Close"]'
      )
      ?.click();
    const other = document.createElement('div');
    other.setAttribute('role', 'dialog');
    other.dataset.otherDialog = '';
    const button = document.createElement('button');
    button.textContent = 'Other';
    other.append(button);
    document.body.append(other);
    button.focus();
  });
  await expect(page.locator('[data-suggestion-dialog]')).toHaveCount(0);
  await expect(page.locator('[data-other-dialog] button')).toBeFocused();
});

test('pointing at a row keeps a failure line in its own colour', async ({
  page,
}) => {
  await page.goto('/?scenario=accept-refused');
  const failed = row(page, 'suggestion-background');
  await inDialog(page, failed, 'Run');
  const line = failed.getByRole('alert');
  await expect(line).toContainText('That didn’t work.');
  const color = () =>
    line.evaluate((element) => getComputedStyle(element).color);
  const atRest = await color();
  await failed.hover();
  await expect(failed.locator('[data-suggestion-menu]')).toBeVisible();
  expect(await color()).toBe(atRest);
});

test("closing a row's dialog hands focus to its title, however the row was pressed", async ({
  page,
}) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  const title = review.locator('[data-suggestion-press]');
  for (const part of ['[data-suggestion-press]', '[data-suggestion-tile]']) {
    await review.locator(part).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(title).toBeFocused();
    await page.mouse.click(5, 5);
  }
  await openDialog(page, review);
  await button(page.getByRole('dialog'), 'Close').click();
  await expect(title).toBeFocused();
});

test('leaving the page records that the feed was viewed', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Leave page' }).click();
  await expect(requests(page)).toContainText('viewed');
});

test('loading, and failure with retry', async ({ page }) => {
  await page.goto('/?scenario=loading');
  await expect(
    page.getByRole('status', { name: 'Loading your suggestions' })
  ).toBeVisible();
  await expect(rows(page)).toHaveCount(0);

  await page.goto('/?scenario=error');
  await expect(page.getByRole('alert')).toContainText(
    'Your suggestions couldn’t be loaded.'
  );
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(rows(page)).toHaveCount(9);
});

test('a row keeps its place and focus when the feed updates under it', async ({
  page,
}) => {
  await page.goto('/');
  const action = row(page, 'suggestion-composer').locator(
    '[data-suggestion-press]'
  );
  await action.focus();

  // The server's next answer finishes the running suggestion; nothing here
  // touches the focused row.
  await page.evaluate(() => {
    const finish = [...document.querySelectorAll('button')].find(
      (element) => element.textContent?.trim() === 'Finish runs'
    );
    finish?.click();
  });
  await expect(row(page, 'suggestion-running')).toHaveAttribute(
    'data-suggestion-state',
    'finished'
  );

  await expect(action).toBeFocused();
});

test('a refused Run still says what the run sends beside the failure', async ({
  page,
}) => {
  await page.goto('/?scenario=accept-refused');
  const suggestion = row(page, 'suggestion-background');
  await inDialog(page, suggestion, 'Run');

  await expect(suggestion.getByRole('alert')).toHaveText(
    'Posts the weekly status summary in #ops · That didn’t work. Try again.'
  );
  await expect(suggestion.locator('[data-suggestion-sends]')).toHaveText(
    'Posts the weekly status summary in #ops'
  );
});

test('marking done or dismissing from the keyboard leaves focus on Undo', async ({
  page,
}) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  await review.locator('[data-suggestion-menu]').press('Enter');
  await page.getByRole('menuitem', { name: 'Mark done' }).press('Enter');
  await expect(review).toHaveAttribute('data-suggestion-state', 'markedDone');
  await expect(button(review, 'Undo')).toBeFocused();

  const composer = row(page, 'suggestion-composer');
  await composer.locator('[data-suggestion-menu]').press('Enter');
  await page.getByRole('menuitem', { name: 'Dismiss' }).press('Enter');
  await expect(composer).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(button(composer, 'Undo')).toBeFocused();

  // From the dialog's Dismiss too, once the dialog has closed.
  const reply = row(page, 'suggestion-drafted-reply');
  await reply.locator('[data-suggestion-press]').press('Enter');
  const dialog = page.getByRole('dialog');
  // A dialog closed while it is still animating open stays mounted (shared
  // Dialog), so press once it has finished opening, as a person would.
  await dialog.evaluate((element) =>
    Promise.all(
      element
        .getAnimations({ subtree: true })
        .map((animation) => animation.finished)
    )
  );
  await button(dialog, 'Dismiss').press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(reply).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(button(reply, 'Undo')).toBeFocused();
});

test('a dismissed routine idea offers no Undo, which the server would refuse', async ({
  page,
}) => {
  await page.goto('/');
  const routine = row(page, 'suggestion-routine');
  await fromMenu(page, routine, 'Dismiss');

  await expect(routine).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(routine).toContainText('Dismissed');
  await expect(button(routine, 'Undo')).toHaveCount(0);
  await expectEqualHeights(page);
});

test('each list opens at its top, wherever the last one was scrolled', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 420 });
  await page.goto('/');
  const scroller = page.locator('section[aria-label="Today"]');
  await scroller.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  expect(
    await scroller.evaluate((element) => element.scrollTop)
  ).toBeGreaterThan(0);

  await sidebarList(page, 'suggestions').click();
  await expect(title(page)).toHaveText('Suggestions');
  expect(
    await page
      .locator('section[aria-label="Suggestions"]')
      .evaluate((element) => element.scrollTop)
  ).toBe(0);
});

test('choosing the list already shown starts it at its top', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 420 });
  await page.goto('/');
  const today = page.locator('section[aria-label="Today"]');
  await today.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  expect(await today.evaluate((element) => element.scrollTop)).toBeGreaterThan(
    0
  );

  await sidebarList(page, 'today').click();
  await expect
    .poll(() => today.evaluate((element) => element.scrollTop))
    .toBe(0);
});

test('a list changed by Back opens at its top too', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 420 });
  await page.goto('/');
  await sidebarList(page, 'suggestions').click();
  await expect(title(page)).toHaveText('Suggestions');
  await page
    .locator('section[aria-label="Suggestions"]')
    .evaluate((element) => {
      element.scrollTop = element.scrollHeight;
    });

  await page.goBack();
  await expect(title(page)).toHaveText('Today');
  expect(
    await page
      .locator('section[aria-label="Today"]')
      .evaluate((element) => element.scrollTop)
  ).toBe(0);
});

test('Undo leaves focus where the person moved it while marking done was sent', async ({
  page,
}) => {
  await page.goto('/?scenario=slow-accept');
  const review = row(page, 'suggestion-review');
  await review.locator('[data-suggestion-menu]').press('Enter');
  await page.getByRole('menuitem', { name: 'Mark done' }).press('Enter');
  // The person clicks elsewhere on the page before the server answers.
  await page.locator('section[aria-label="Today"] h1').click();

  await expect(review).toHaveAttribute('data-suggestion-state', 'markedDone');
  // Undo takes focus only once it can be pressed and is in the page, which
  // the browser reports a frame later: wait for both before looking.
  await expect(button(review, 'Undo')).toBeEnabled();
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      )
  );
  await expect(button(review, 'Undo')).not.toBeFocused();
});

test.describe('in a 24-hour locale', () => {
  test.use({ locale: 'en-GB', timezoneId: 'UTC' });

  test('a done row says when, as the interface language writes times', async ({
    page,
  }) => {
    await page.goto('/?list=done');
    await expect(
      row(page, 'suggestion-done').locator('[data-suggestion-time]')
    ).toHaveText('08:05');
  });
});
