import { expect, type Page, test } from '@playwright/test';

const pane = (page: Page, name: string) =>
  page.locator(`[data-pane="${name}"]`);

const call = (page: Page, run: string) =>
  page.evaluate(`window.splitFocus.${run}`);

// Focus is in the pane, and the pane is the active split.
async function expectFocused(page: Page, name: string) {
  await expect(pane(page, name)).toHaveAttribute('data-active', 'true');
  await expect
    .poll(() =>
      page.evaluate(
        (paneName) =>
          document
            .querySelector(`[data-pane="${paneName}"]`)
            ?.contains(document.activeElement) ?? false,
        name
      )
    )
    .toBe(true);
}

// Two splits stacked on the left, three on the right.
async function openTwoBesideThree(page: Page, left = 'l2') {
  await page.goto('/');
  await expect(pane(page, 'l1')).toBeVisible();
  await call(page, `open(${JSON.stringify(left)}, 'l1')`);
  await call(page, `open('r1')`);
  await call(page, `open('r2', 'r1')`);
  await call(page, `open('r3', 'r2')`);
  await expect(pane(page, 'r3')).toBeVisible();
}

test('Shift+J/K and Shift+Up/Down move between stacked splits, and back to the one you came from', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await openTwoBesideThree(page);

  await call(page, `activate('r1')`);
  await expectFocused(page, 'r1');

  await page.keyboard.press('Shift+J');
  await expectFocused(page, 'r2');
  await page.keyboard.press('Shift+ArrowDown');
  await expectFocused(page, 'r3');
  await page.keyboard.press('Shift+J');
  await expectFocused(page, 'r1');
  await page.keyboard.press('Shift+K');
  await expectFocused(page, 'r3');
  await page.keyboard.press('Shift+ArrowUp');
  await expectFocused(page, 'r2');

  // The centre of r2 is level with the line between l1 and l2: the upper wins,
  // and going back right returns to r2 rather than r1 beside l1's centre.
  await page.keyboard.press('Shift+H');
  await expectFocused(page, 'l1');
  await page.keyboard.press('Shift+L');
  await expectFocused(page, 'r2');

  // From l2, r2 is beside it and was active last: back there, not to r3 level
  // with l2's centre.
  await call(page, `activate('l2')`);
  await page.keyboard.press('Shift+ArrowRight');
  await expectFocused(page, 'r2');
  await page.keyboard.press('Shift+ArrowDown');
  await expectFocused(page, 'r3');
  await page.keyboard.press('Shift+ArrowLeft');
  await expectFocused(page, 'l2');
  expect(errors).toEqual([]);
});

test('a list keeps Shift+Up/Down for its selection, and Shift+J/K still move splits', async ({
  page,
}) => {
  await openTwoBesideThree(page, 'list');
  const list = pane(page, 'list');
  await call(page, `activate('list')`);
  await list.getByRole('button', { name: 'List row' }).focus();
  await expectFocused(page, 'list');

  await page.keyboard.press('Shift+ArrowDown');
  await expect(list.locator('[data-extended]')).toHaveAttribute(
    'data-extended',
    '1'
  );
  await expectFocused(page, 'list');

  await page.keyboard.press('Shift+K');
  await expectFocused(page, 'l1');
});

test('a database grid keeps Shift+Arrow, and a text field keeps its selection keys', async ({
  page,
}) => {
  await openTwoBesideThree(page, 'grid');
  const grid = page.getByRole('grid');
  await call(page, `activate('grid')`);
  await grid.focus();

  await page.keyboard.press('Shift+ArrowUp');
  await page.keyboard.press('Shift+ArrowRight');
  await expect(grid).toHaveAttribute('data-ranged', '2');
  await expectFocused(page, 'grid');

  await page.keyboard.press('Shift+K');
  await expectFocused(page, 'l1');

  const draft = pane(page, 'l1').getByRole('textbox');
  await draft.fill('one\ntwo');
  await page.keyboard.press('Shift+ArrowUp');
  await page.keyboard.press('Shift+J');
  await expect(draft).toHaveValue('oneJ');
  await expectFocused(page, 'l1');
});

test('a press on a row whose item another split shows gives that split the keyboard', async ({
  page,
}) => {
  await openTwoBesideThree(page, 'list');
  const list = pane(page, 'list');

  for (const name of ['Open r1 on press', 'Open r1 on click']) {
    await call(page, `activate('list')`);
    await list.getByRole('button', { name: 'List row' }).focus();
    await expectFocused(page, 'list');

    // A real press: the browser focuses the pressed row after its handler.
    await list.getByRole('button', { name }).click();
    await expectFocused(page, 'r1');
    // Still there once the split focus tracker has settled.
    await page.waitForTimeout(200);
    await expectFocused(page, 'r1');
  }
});

test('a click in another split on a row that opens in place makes that split active', async ({
  page,
}) => {
  await page.clock.install();
  await openTwoBesideThree(page, 'list');
  const list = pane(page, 'list');
  await call(page, `activate('r1')`);
  await pane(page, 'r1').getByRole('textbox', { name: 'r1 draft' }).focus();
  await expectFocused(page, 'r1');

  // The press focuses the row and the open removes it, so focus falls to
  // the page before the split focus tracker acts on the row. Time stands
  // still through the click, so the tracker can't act on the row however
  // slowly the click is delivered.
  await page.clock.pauseAt(Date.now() + 60_000);
  await list.getByRole('button', { name: 'Open in place' }).click();
  await expect(list.getByText('Opened in place')).toBeVisible();
  await page.clock.runFor(200);
  await expect(list).toHaveAttribute('data-active', 'true');
  await expect(pane(page, 'r1')).toHaveAttribute('data-active', 'false');
});

// Without room for another column the open goes through the thread's pane;
// with room, asking for a new split would update the open For you without
// bringing it up.
for (const [layout, width] of [
  ['no room for another column', 1200],
  ['room for another column', 1800],
] as const) {
  test(`Drafted by Macro gives an already-open For you split the keyboard, from a click, Enter or Shift-click, with ${layout}`, async ({
    page,
  }) => {
    await page.goto(`/?width=${width}`);
    await expect(pane(page, 'l1')).toBeVisible();
    // The draft's thread below l1, For you beside them.
    await call(page, `open('thread', 'l1')`);
    await call(page, `openForYou()`);
    await expect(pane(page, 'thread')).toBeVisible();
    await expect(pane(page, 'for-you')).toBeVisible();
    const thread = pane(page, 'thread');
    const footer = thread.getByRole('button', { name: 'Drafted by Macro' });

    // Each press opens the next suggestion, which For you then shows first.
    const presses: [string, () => Promise<void>][] = [
      ['click', () => footer.click()],
      ['Enter', () => footer.press('Enter')],
      ['Shift-click', () => footer.click({ modifiers: ['Shift'] })],
    ];
    for (const [index, [name, press]] of presses.entries()) {
      await test.step(name, async () => {
        await call(page, `activate('thread')`);
        await footer.focus();
        await expectFocused(page, 'thread');

        await press();
        await expectFocused(page, 'for-you');
        await expect
          .poll(() => call(page, 'url()'))
          .toContain(`suggestion-${index + 1}`);
        // Still there once the split focus tracker has settled, in the one
        // For you split.
        await page.waitForTimeout(200);
        await expectFocused(page, 'for-you');
        await expect(pane(page, 'for-you')).toHaveCount(1);
        await expect(page.locator('[data-pane]')).toHaveCount(3);
      });
    }

    await test.step('For you closed', async () => {
      await call(page, `close('for-you')`);
      await expect(pane(page, 'for-you')).toHaveCount(0);
      await call(page, `activate('thread')`);
      await footer.click();
      await expectFocused(page, 'for-you');
      await expect.poll(() => call(page, 'url()')).toContain('suggestion-4');
      await expect(page.locator('[data-pane]')).toHaveCount(3);
    });
  });
}
