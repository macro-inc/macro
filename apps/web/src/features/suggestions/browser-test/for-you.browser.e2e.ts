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

/**
 * Opens a row's dialog: from the text of its agent line while it waits, or
 * from its title (`[data-suggestion-press]`) once it is done.
 */
async function openDialog(
  page: Page,
  scope: Scope,
  from = '[data-suggestion-details]'
) {
  await scope.locator(from).click();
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

/** A row's agent line: what Macro would do for it, and the button that does it. */
const agentLine = (scope: Scope) => scope.locator('[data-suggestion-agent]');

/** Presses `name` on a row's agent line. */
const onLine = (scope: Scope, name: string) =>
  button(agentLine(scope), name).click();

/** Opens a waiting row in place by pressing it. */
async function expand(scope: Scope) {
  await scope.locator('[data-suggestion-press]').click();
  await expect(scope).toHaveAttribute('data-suggestion-expanded', '');
}

/** Every closed row's head is the same height, whatever its state. */
async function expectEqualHeights(page: Page) {
  const heights = await page
    .locator(
      '[data-suggestion]:not([data-suggestion-expanded]) [data-suggestion-head]'
    )
    .evaluateAll((elements) =>
      elements.map((element) => element.getBoundingClientRect().height)
    );
  expect(new Set(heights).size).toBe(1);
  expect(heights[0]).toBe(60);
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
    // What a run will post leads its agent line, before its prompt and Run.
    const run = row(page, 'suggestion-background');
    await expect(run.locator('[data-suggestion-sends]')).toHaveText(
      'Posts the weekly status summary in #ops'
    );
    await expect(agentLine(run)).toContainText(
      'Posts the weekly status summary in #ops · Summarize this week and post it.'
    );
    await expect(button(agentLine(run), 'Run')).toBeVisible();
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
    // Only work Macro would do gets a line: a drafted reply, not a bare one.
    await expect(agentLine(reply)).toHaveCount(0);
    await expect(
      agentLine(row(page, 'suggestion-drafted-reply'))
    ).toContainText(
      'A reply is drafted · The terms are unchanged; only the price moved.'
    );
    // Every row starts closed.
    await expect(page.locator('[data-suggestion-expanded]')).toHaveCount(0);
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
  const doneDialog = await openDialog(page, done, '[data-suggestion-press]');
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
  test(`Today groups rows by how much they matter, each section with its count, in ${theme}`, async ({
    page,
  }, testInfo) => {
    // Topics name the sidebar's links; they don't group Today.
    await page.goto(`/?scenario=topics&theme=${theme}`);

    const groups = page.locator('[data-suggestion-group]');
    await expect(groups).toHaveCount(3);
    await expect(groups.locator('h2')).toHaveText([
      /^High\s*3$/,
      /^Medium\s*4$/,
      /^Low\s*2$/,
    ]);
    // Each section in the server's order.
    await expect(
      page.locator('[data-suggestion-group="high"] [data-suggestion]')
    ).toHaveCount(3);
    await expect(
      page.locator('[data-suggestion-group="high"] [data-suggestion]').first()
    ).toHaveAttribute('data-suggestion', 'suggestion-drafted-reply');
    await expect(
      page.locator(
        '[data-suggestion-group="medium"] [data-suggestion="suggestion-review"]'
      )
    ).toBeVisible();
    await expect(
      page.locator(
        '[data-suggestion-group="low"] [data-suggestion="suggestion-failed"]'
      )
    ).toBeVisible();
    await expectEqualHeights(page);
    await page.screenshot({
      path: testInfo.outputPath(`for-you-priority-${theme}.png`),
    });

    // A section counts what still waits in it, and keeps a row that settled.
    const review = row(page, 'suggestion-review');
    await fromMenu(page, review, 'Dismiss');
    await expect(review).toHaveAttribute('data-suggestion-state', 'dismissed');
    await expect(
      page.locator('[data-suggestion-group="medium"] h2')
    ).toHaveText(/^Medium\s*3$/);
    await expect(
      page.locator('[data-suggestion-group="medium"] [data-suggestion]')
    ).toHaveCount(4);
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

test('a topic keeps its rows while they settle, and its count follows', async ({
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

  // Today keeps it in its section too.
  await sidebarList(page, 'today').click();
  await expect(
    page.locator(
      '[data-suggestion-group="high"] [data-suggestion="suggestion-composer"]'
    )
  ).toHaveAttribute('data-suggestion-state', 'dismissed');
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

test('a linked row that a feed read moves to another section is not scrolled to again', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 260 });
  await page.goto('/?scenario=cached&suggestion=suggestion-quiet');
  const scroller = page.locator('section[aria-label="Today"]');
  const top = () => scroller.evaluate((element) => element.scrollTop);
  await expect.poll(top).toBeGreaterThan(0);
  await scroller.evaluate((element) => element.scrollTo({ top: 0 }));

  await page.getByRole('button', { name: 'Read feed' }).click();
  // The read ranks it higher: it leaves Low for Medium.
  await expect(
    page.locator(
      '[data-suggestion-group="medium"] [data-suggestion="suggestion-quiet"]'
    )
  ).toBeVisible();
  expect(await top()).toBe(0);
});

test('a dialog stays open when a feed read moves its row to another section', async ({
  page,
}) => {
  await page.goto('/?scenario=cached');
  const quiet = row(page, 'suggestion-quiet');
  const dialog = await openDialog(page, quiet);
  // Read the feed under the open dialog: it ranks the row higher.
  await page.evaluate(() => {
    for (const element of document.querySelectorAll('footer button')) {
      if (element.textContent?.trim() === 'Read feed') {
        element.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      }
    }
  });
  await expect(
    page.locator(
      '[data-suggestion-group="medium"] [data-suggestion="suggestion-quiet"]'
    )
  ).toBeVisible();
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('heading', { level: 2 })).toHaveText(
    'Research the vendor before the call'
  );
  await button(dialog, 'Close').click();
  await expect(dialog).toHaveCount(0);
});

test('what a run sends is never cut on its line: in a narrow pane it wraps beside Run', async ({
  page,
}) => {
  await page.setViewportSize({ width: 400, height: 900 });
  await page.goto('/');
  const run = row(page, 'suggestion-background');
  const sends = run.locator('[data-suggestion-sends]');
  await expect(sends).toHaveText('Posts the weekly status summary in #ops');
  const shape = await sends.evaluate((element) => ({
    cut: element.scrollWidth > element.clientWidth,
    height: element.getBoundingClientRect().height,
    lineHeight: Number.parseFloat(getComputedStyle(element).lineHeight),
  }));
  expect(shape.cut).toBe(false);
  // Too long for one line here, so it takes a second.
  expect(shape.height).toBeGreaterThan(shape.lineHeight);
  await expect(button(agentLine(run), 'Run')).toBeInViewport();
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
  // A closed row has no button to open its item: pressing the row opens it
  // in place, and Open is there.
  await expect(button(review, 'Open')).toHaveCount(0);

  await review.hover();
  await expect(actions).toHaveCSS('opacity', '1');
  await expect(review.locator('[data-suggestion-time]')).toHaveCSS(
    'opacity',
    '0'
  );
  expect(await review.boundingBox()).toEqual(before);
  await review.locator('[data-suggestion-menu]').click();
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

test('pressing a waiting row opens it in place, with its summary, what it is about, and Open', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  const press = review.locator('[data-suggestion-press]');
  await expect(press).toHaveAttribute('aria-expanded', 'false');
  await expect(review.locator('[data-suggestion-summary]')).toHaveCount(0);

  await expand(review);
  await expect(press).toHaveAttribute('aria-expanded', 'true');
  await expect(review.locator('[data-suggestion-summary]')).toHaveText(
    'The redlined contract came back and needs a read before signing.'
  );
  await expect(
    review.locator('[data-suggestion-about] [data-suggestion-source]')
  ).toHaveText(['document document-2']);
  // In place: no dialog, and the other rows stay closed.
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.locator('[data-suggestion-expanded]')).toHaveCount(1);
  await page.screenshot({ path: testInfo.outputPath('expanded.png') });

  // What it opened to is text to read and select: pressing it closes nothing.
  await review.locator('[data-suggestion-summary]').click();
  await expect(review).toHaveAttribute('data-suggestion-expanded', '');

  // Open looks at its item; only the tile finishes it.
  await button(review, 'Open').click();
  await expect(requests(page)).toContainText('open document document-2');
  await expect(review).toHaveAttribute('data-suggestion-state', 'open');
  await expect(
    requests(page).getByText('accept suggestion-review')
  ).toHaveCount(0);
  // A pill opens the item it names.
  await review
    .locator('[data-suggestion-about] [data-suggestion-source]')
    .click();
  await expect(
    requests(page).getByText('open document document-2')
  ).toHaveCount(2);

  // The caret closes it, and so does pressing the row again.
  await button(review, 'Show less').click();
  await expect(review.locator('[data-suggestion-summary]')).toHaveCount(0);
  await expect(press).toHaveAttribute('aria-expanded', 'false');
  await button(review, 'Show more').click();
  await expect(review.locator('[data-suggestion-summary]')).toBeVisible();
  await press.click();
  await expect(review.locator('[data-suggestion-summary]')).toHaveCount(0);
});

test('Expand all opens every waiting row, and Collapse all closes them', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const all = page.locator('[data-suggestions-expand-all]');
  const open = page.locator('[data-suggestion-expanded]');
  await expect(all).toHaveText('Expand all');

  await all.click();
  await expect(open).toHaveCount(9);
  await expect(all).toHaveText('Collapse all');
  // A row with work for Macro keeps its line under what opened.
  const posts = row(page, 'suggestion-background');
  await expect(posts.locator('[data-suggestion-summary]')).toHaveText(
    'The team posts one every Friday; this week has none.'
  );
  await expect(button(agentLine(posts), 'Run')).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('expanded-all.png') });

  // One row closed, and it offers to open them all again.
  await button(row(page, 'suggestion-review'), 'Show less').click();
  await expect(open).toHaveCount(8);
  await expect(all).toHaveText('Expand all');
  await all.click();
  await expect(open).toHaveCount(9);

  await all.click();
  await expect(open).toHaveCount(0);
  await expect(all).toHaveText('Expand all');

  // Another list's Expand all and Collapse all leave a row opened here alone.
  const run = row(page, 'suggestion-background');
  await expand(run);
  await sidebarList(page, 'toDo').click();
  await all.click();
  await expect(open).toHaveCount(3);
  await all.click();
  await expect(open).toHaveCount(0);
  await sidebarList(page, 'today').click();
  await expect(open).toHaveCount(1);
  await expect(run).toHaveAttribute('data-suggestion-expanded', '');

  // Done rows have nothing to open, so their list has no Expand all.
  await sidebarList(page, 'done').click();
  await expect(all).toHaveCount(0);
});

test('a row’s tile marks done what one press finishes, and dismisses what it can’t', async ({
  page,
}) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  await button(review.locator('[data-suggestion-check]'), 'Mark done').click();
  await expect(review).toHaveAttribute('data-suggestion-state', 'markedDone');
  await expect(requests(page)).toContainText('accept suggestion-review');
  await expect(button(review, 'Undo')).toBeVisible();

  // The server finishes a run only by running it: its tile dismisses it.
  const run = row(page, 'suggestion-background');
  await button(run.locator('[data-suggestion-check]'), 'Dismiss').click();
  await expect(run).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(requests(page)).toContainText('dismiss suggestion-background');
  await expect(
    requests(page).getByText('accept suggestion-background')
  ).toHaveCount(0);
  await expect(agentLine(run)).toHaveCount(0);
  await button(run, 'Undo').click();
  await expect(run).toHaveAttribute('data-suggestion-state', 'open');

  // A reply is done only by replying.
  await expect(
    button(
      row(page, 'suggestion-reply').locator('[data-suggestion-check]'),
      'Dismiss'
    )
  ).toBeVisible();
  // A run under way and a routine idea, which can't come back, keep the tile
  // and have nothing to press on it.
  for (const id of ['suggestion-running', 'suggestion-routine']) {
    const check = row(page, id).locator('[data-suggestion-check]');
    await expect(check.locator('[data-suggestion-tile]')).toBeVisible();
    await expect(check.getByRole('button')).toHaveCount(0);
  }
});

test('a waiting row’s tile shows its glyph, and what a press does once it is pointed at or focused', async ({
  page,
}) => {
  await page.goto('/');
  const review = row(page, 'suggestion-review');
  const tile = review.locator('[data-suggestion-check-action]');
  const glyph = tile.locator('[data-suggestion-tile-glyph]');
  const does = tile.locator('[data-suggestion-tile-does]');
  await expect(glyph).toBeVisible();
  await expect(does).toBeHidden();

  await tile.hover();
  await expect(glyph).toBeHidden();
  await expect(does).toBeVisible();

  // The keyboard reaches it the same way.
  await page.mouse.move(0, 0);
  await expect(does).toBeHidden();
  await review.locator('[data-suggestion-press]').focus();
  await page.keyboard.press('Shift+Tab');
  await expect(tile).toBeFocused();
  await expect(does).toBeVisible();
});

test('a row’s agent line is a strip tucked under its card, narrower than it', async ({
  page,
}) => {
  await page.goto('/');
  const run = row(page, 'suggestion-background');
  await expect(agentLine(run)).toBeVisible();
  // Both boxes in one read, with what is painted where they overlap.
  const { card, line, onTop } = await run.evaluate((element) => {
    const box = (selector: string) => {
      const found = element.querySelector(selector);
      if (!found) throw new Error(`the row has no ${selector}`);
      return found.getBoundingClientRect();
    };
    const card = box('[data-suggestion-card]');
    const line = box('[data-suggestion-agent]');
    const top = document.elementFromPoint(
      line.left + line.width / 2,
      (line.top + card.bottom) / 2
    );

    return {
      card: { left: card.left, right: card.right, bottom: card.bottom },
      line: {
        left: line.left,
        right: line.right,
        top: line.top,
        bottom: line.bottom,
      },
      onTop: top?.closest('[data-suggestion-card]') !== null,
    };
  });

  expect(line.left).toBeGreaterThan(card.left);
  expect(line.right).toBeLessThan(card.right);
  // Its top edge is behind the card, so the two read as one piece.
  expect(line.top).toBeLessThan(card.bottom);
  expect(line.bottom).toBeGreaterThan(card.bottom);
  expect(onTop).toBe(true);
  // What the line says and its button are below the card, in reach.
  await onLine(run, 'Run');
  await expect(requests(page)).toContainText('accept suggestion-background');
});

test('pressing a row’s agent line opens its dialog: what it does, what it sends, what it is about, and its actions', async ({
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
  await onLine(run, 'Run');

  await expect(run).toHaveAttribute('data-suggestion-state', 'running');
  await expect(requests(page)).toContainText('accept suggestion-background');
  await expect(agentLine(run)).toContainText(
    'Posts the weekly status summary in #ops · Running…'
  );
  // Its line offers Stop in place of Run, and so does its dialog.
  await expect(button(agentLine(run), 'Stop')).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('running.png') });
  await inDialog(page, run, 'Stop');

  await expect(requests(page)).toContainText('stop suggestion-background');
  await expect(agentLine(run)).toContainText('Stopping…');
  await expect(button(agentLine(run), 'Stop')).toBeDisabled();
  const dialog = await openDialog(page, run);
  await expect(button(dialog, 'Stop')).toBeDisabled();
  await page.keyboard.press('Escape');

  await finishRuns(page);
  await expect(run).toHaveAttribute('data-suggestion-state', 'open');
  await expect(button(agentLine(run), 'Run')).toBeVisible();
  await expect(button(await openDialog(page, run), 'Run')).toBeVisible();
});

test('a run that finishes says what it did in one line, and Open opens its session', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const run = row(page, 'suggestion-background');
  await onLine(run, 'Run');
  await expect(run).toHaveAttribute('data-suggestion-state', 'running');

  await finishRuns(page);
  await expect(run).toHaveAttribute('data-suggestion-state', 'finished');
  await expect(run.locator('[data-suggestion-report]')).toHaveText(
    'Posted the summary in #ops with six confirmed deliveries.'
  );
  // Nothing is left for Macro to do, so its line is gone.
  await expect(agentLine(run)).toHaveCount(0);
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
  await onLine(routine, 'Turn on');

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
  await onLine(row(page, 'suggestion-composer'), 'Open chat');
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
  await onLine(failed, 'Retry');
  await expect(requests(page)).toContainText('accept suggestion-failed');
  await expect(failed).toHaveAttribute('data-suggestion-state', 'running');
});

test('a to-do opens its draft, and one without a draft opens its thread', async ({
  page,
}) => {
  await page.goto('/');
  const drafted = row(page, 'suggestion-drafted-reply');
  await onLine(drafted, 'Open draft');
  await expect(requests(page)).toContainText('draft');

  // With nothing drafted it has no line: opened in place, its Open takes it up.
  const reply = row(page, 'suggestion-reply');
  await expand(reply);
  await button(reply, 'Open').click();
  await expect(requests(page)).toContainText('accept suggestion-reply');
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
  await onLine(suggestion, 'Run');

  // The row says it changed, and Run is one press away, so the line beside
  // it says where the new version posts.
  await expect(suggestion.locator('[data-suggestion-changed]')).toBeVisible();
  await expect(suggestion.locator('[data-suggestion-sends]')).toHaveText(
    'Posts the weekly status summary in #leadership'
  );
  await expect(suggestion).toHaveAttribute('data-suggestion-state', 'open');
  await expectEqualHeights(page);

  await onLine(suggestion, 'Run');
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
  await expect(run.locator('[data-suggestion-changed]')).toBeVisible();
  await expect(run.locator('[data-suggestion-sends]')).toHaveText(
    'Posts the weekly status summary in #leadership'
  );
});

test('Mark done takes the version its dialog showed, even if the feed rewrites it as the dialog closes', async ({
  page,
}) => {
  await page.goto('/');
  const chat = row(page, 'suggestion-composer');
  const dialog = await openDialog(page, chat);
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
            if (button.textContent?.trim() === 'Rewrite chat') {
              button.dispatchEvent(new MouseEvent('click', { bubbles: true }));
            }
          }
        }),
      { once: true, capture: true }
    );
  });
  await markDone.click();
  await expect(dialog).toHaveCount(0);
  await expect(requests(page)).toContainText('refused suggestion-composer');
  await expect(chat).toHaveAttribute('data-suggestion-state', 'open');
  await expect(chat.locator('[data-suggestion-press]')).toContainText(
    'Prepare a different, newly scheduled review'
  );
});

test("closing a row's dialog leaves focus the person already moved to another row", async ({
  page,
}) => {
  await page.goto('/');
  await openDialog(page, row(page, 'suggestion-composer'));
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
  await openDialog(page, row(page, 'suggestion-composer'));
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
  await onLine(failed, 'Run');
  const line = failed.getByRole('alert');
  await expect(line).toContainText('That didn’t work.');
  const color = () =>
    line.evaluate((element) => getComputedStyle(element).color);
  const atRest = await color();
  await failed.hover();
  await expect(failed.locator('[data-suggestion-menu]')).toBeVisible();
  expect(await color()).toBe(atRest);
});

test("closing a row's dialog hands focus back to what opened it", async ({
  page,
}) => {
  await page.goto('/');
  const chat = row(page, 'suggestion-composer');
  const line = chat.locator('[data-suggestion-details]');
  const dialog = await openDialog(page, chat);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(line).toBeFocused();
  await page.mouse.click(5, 5);

  await button(await openDialog(page, chat), 'Close').click();
  await expect(line).toBeFocused();

  // A done row has no line: its title opened the dialog, and takes focus back.
  await sidebarList(page, 'done').click();
  const done = row(page, 'suggestion-done');
  await openDialog(page, done, '[data-suggestion-press]');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(done.locator('[data-suggestion-press]')).toBeFocused();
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

test('a refused Run says so on its row, and its line still says what the run sends', async ({
  page,
}) => {
  await page.goto('/?scenario=accept-refused');
  const suggestion = row(page, 'suggestion-background');
  await onLine(suggestion, 'Run');

  await expect(suggestion.getByRole('alert')).toHaveText(
    'That didn’t work. Try again.'
  );
  await expect(button(agentLine(suggestion), 'Run')).toBeEnabled();
  await expect(suggestion.locator('[data-suggestion-sends]')).toHaveText(
    'Posts the weekly status summary in #ops'
  );
});

test('marking done or dismissing from the keyboard leaves focus on Undo', async ({
  page,
}) => {
  await page.goto('/');
  // From the row's tile, which leaves the row with what it did.
  const review = row(page, 'suggestion-review');
  await button(review.locator('[data-suggestion-check]'), 'Mark done').press(
    'Enter'
  );
  await expect(review).toHaveAttribute('data-suggestion-state', 'markedDone');
  await expect(button(review, 'Undo')).toBeFocused();

  const composer = row(page, 'suggestion-composer');
  await composer.locator('[data-suggestion-menu]').press('Enter');
  await page.getByRole('menuitem', { name: 'Dismiss' }).press('Enter');
  await expect(composer).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(button(composer, 'Undo')).toBeFocused();

  const quiet = row(page, 'suggestion-quiet');
  await button(quiet.locator('[data-suggestion-check]'), 'Dismiss').press(
    'Enter'
  );
  await expect(quiet).toHaveAttribute('data-suggestion-state', 'dismissed');
  await expect(button(quiet, 'Undo')).toBeFocused();

  // From the dialog's Dismiss too, once the dialog has closed.
  const reply = row(page, 'suggestion-drafted-reply');
  await reply.locator('[data-suggestion-details]').press('Enter');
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
