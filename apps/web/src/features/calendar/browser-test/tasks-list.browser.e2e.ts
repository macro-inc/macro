import { expect, type Page, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

async function openList(page: Page, tasks?: number | string) {
  await serveFromNode(page);
  const search = typeof tasks === 'number' ? `?tasks=${tasks}` : (tasks ?? '');
  await openFixture(page, `/tasks-list.html${search}`);
}

const check = (page: Page, title: string) =>
  page.getByRole('checkbox', { name: new RegExp(`^(Complete )?${title}`) });

const land = (page: Page) => page.evaluate(() => window.tasksFixture.land());

test.describe('completing a task from the calendar Tasks list', () => {
  // Class web-cal-tasks-list-tick: when this fails, pressing a row's checkbox
  // shows nothing until the list drops the row about a second later.
  test('the checkbox ticks at once and the row leaves when the list lets it go', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Book the venue').click();

    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'true'
    );
    await expect(check(page, 'Book the venue')).toHaveAccessibleName(
      'Book the venue, completed'
    );
    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-disabled',
      'true'
    );

    await land(page);
    await expect(check(page, 'Book the venue')).toHaveCount(0);
    await expect(page.getByRole('checkbox')).toHaveCount(2);
  });

  test('a refused completion takes the tick back', async ({ page }) => {
    await openList(page);

    await check(page, 'Book the venue').click();
    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'true'
    );
    await page.evaluate(() => window.tasksFixture.refuse());

    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'false'
    );
    await expect(check(page, 'Book the venue')).not.toHaveAttribute(
      'aria-disabled',
      'true'
    );
  });

  // Class web-cal-tasks-list-focus: when these fail, the keyboard falls to
  // the page body once a row completed with Space leaves the list.
  test('Space moves the keyboard to the next row once the row leaves', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Send the invoice').focus();
    await page.keyboard.press('Space');
    await expect(check(page, 'Send the invoice')).toHaveAttribute(
      'aria-checked',
      'true'
    );
    await land(page);

    await expect(check(page, 'Book the venue')).toBeFocused();
    await page.keyboard.press('Space');
    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'true'
    );
  });

  test('the last row hands the keyboard to the row before it', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Pay the deposit').focus();
    await page.keyboard.press('Space');
    await land(page);

    await expect(check(page, 'Book the venue')).toBeFocused();
  });

  test('a mouse completion leaves no hidden focus on the next row', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Send the invoice').click();
    await land(page);

    await expect(check(page, 'Send the invoice')).toHaveCount(0);
    await expect(check(page, 'Book the venue')).not.toBeFocused();
  });

  test('the only row hands the keyboard to the heading', async ({ page }) => {
    await openList(page, 1);

    await check(page, 'Send the invoice').focus();
    await page.keyboard.press('Space');
    await land(page);

    await expect(page.getByText('No open tasks')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Tasks' })).toBeFocused();
  });
});

for (const words of [
  {
    locale: 'de-DE',
    complete: 'Send the invoice abschließen',
    untitled: 'Aufgabe ohne Titel',
    completeUntitled: 'Aufgabe ohne Titel abschließen',
    none: 'Keine offenen Aufgaben',
    retry: 'Aufgaben konnten nicht geladen werden. Erneut versuchen',
  },
  {
    locale: 'ja-JP',
    complete: 'Send the invoiceを完了',
    untitled: '無題のタスク',
    completeUntitled: '無題のタスクを完了',
    none: '未完了のタスクはありません',
    retry: 'タスクを読み込めませんでした。もう一度お試しください',
  },
]) {
  test.describe(`the calendar Tasks list in ${words.locale}`, () => {
    test.use({ locale: words.locale });

    test('names its rows in the interface language', async ({ page }) => {
      await openList(page, '?tasks=1&untitled');
      await expect(
        page.getByRole('checkbox', { name: words.complete, exact: true })
      ).toBeVisible();
      await expect(
        page.getByText(words.untitled, { exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('checkbox', {
          name: words.completeUntitled,
          exact: true,
        })
      ).toBeVisible();
    });

    test('says it has no open tasks in the interface language', async ({
      page,
    }) => {
      await openList(page, 0);
      await expect(page.getByText(words.none, { exact: true })).toBeVisible();
    });

    test('offers to load again in the interface language', async ({ page }) => {
      await openList(page, '?tasks=0&failed');
      await expect(
        page.getByRole('button', { name: words.retry, exact: true })
      ).toBeVisible();
    });
  });
}

test.describe('dated and added calendar sidebar tasks', () => {
  test('lists dated and planned tasks, and expands past five rows', async ({
    page,
  }) => {
    await openList(page, '?sidebar');
    await expect(page.locator('[data-calendar-task]')).toHaveCount(5);
    await expect(page.getByText('Open task 8', { exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: /Show.*more|More tasks/ }).click();
    await expect(page.locator('[data-calendar-task]')).toHaveCount(8);
    await expect(
      page.locator('[data-calendar-task="task-8"] [data-calendar-task-planned]')
    ).toBeVisible();
    await page.getByRole('button', { name: 'Show less', exact: true }).click();
    await expect(page.locator('[data-calendar-task]')).toHaveCount(5);
  });

  test('searches beyond the first page, adds without time, persists, and removes', async ({
    page,
  }) => {
    await openList(page, '?sidebar');
    const add = page.getByRole('button', { name: 'Add a task', exact: true });
    await add.click();
    const search = page.getByRole('combobox', { name: 'Search tasks' });
    await expect(search).toBeFocused();
    await expect(page.getByRole('option')).toHaveCount(8);
    await search.fill('Open task 28');
    await page
      .getByRole('option', { name: 'Open task 28', exact: true })
      .click();
    const row = page.locator('[data-calendar-task="task-27"]');
    await expect(row).toBeVisible();
    await expect(row).not.toContainText(/Jan|planned/i);
    await expect(row.locator('[data-calendar-task-planned]')).toHaveCount(0);
    await expect(add).toBeFocused();
    await page.reload();
    await expect(page.locator('[data-calendar-task]')).toHaveCount(5);
    await page.getByRole('button', { name: /Show.*more|More tasks/ }).click();
    await expect(row).toBeVisible();
    await row.hover();
    await page.evaluate(() => {
      document.body.dataset.removePresses = '0';
      for (const type of ['pointerdown', 'mousedown'])
        document.body.addEventListener(type, () => {
          document.body.dataset.removePresses = String(
            Number(document.body.dataset.removePresses) + 1
          );
        });
    });
    await row
      .getByRole('button', { name: 'Remove Open task 28 from list' })
      .click();
    await expect(row).toHaveCount(0);
    await expect(page.locator('body')).toHaveAttribute(
      'data-remove-presses',
      '0'
    );
    await add.click();
    await search.fill('Open task 28');
    await expect(
      page.getByRole('option', { name: 'Open task 28', exact: true })
    ).toBeVisible();
  });

  test('supports arrows, Enter and Escape and hides completed additions', async ({
    page,
  }) => {
    await openList(page, '?sidebar');
    const add = page.getByRole('button', { name: 'Add a task', exact: true });
    await add.focus();
    await page.keyboard.press('Enter');
    const search = page.getByRole('combobox', { name: 'Search tasks' });
    await expect(search).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('Escape');
    await expect(search).toHaveCount(0);
    await expect(add).toBeFocused();
    await add.click();
    await search.fill('Open task 28');
    await expect(
      page.getByRole('option', { name: 'Open task 28', exact: true })
    ).toBeVisible();
    await search.dispatchEvent('keydown', {
      key: 'Enter',
      code: 'Enter',
      keyCode: 229,
      isComposing: false,
      bubbles: true,
    });
    await expect(search).toBeVisible();
    await expect(page.locator('[data-calendar-task="task-27"]')).toHaveCount(0);
    await page.keyboard.press('Enter');
    const row = page.locator('[data-calendar-task="task-27"]');
    await expect(row).toBeVisible();
    await check(page, 'Open task 28').click();
    await expect(row).toHaveCount(0);
  });

  test('opens the same searchable picker as a phone sheet', async ({
    browser,
  }) => {
    const context = await browser.newContext({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
      reducedMotion: 'reduce',
    });
    const page = await context.newPage();
    await openList(page, '?sidebar&phone');
    await page.getByRole('button', { name: /Tasks Assigned to me/ }).tap();
    const search = page.getByRole('combobox', { name: 'Search tasks' });
    await expect(search).toBeVisible();
    await search.fill('Open task 28');
    await page.getByRole('option', { name: 'Open task 28', exact: true }).tap();
    const row = page.locator('[data-calendar-task="task-27"]');
    await expect(row).toBeVisible();
    await row
      .getByRole('button', { name: 'Remove Open task 28 from list' })
      .tap();
    await expect(row).toHaveCount(0);
    await context.close();
  });
});

// The picker reads existing recents in their order; it never browses the whole account.
test('offers eight eligible recent tasks before typing and uses search when typed', async ({
  page,
}) => {
  await openList(page, '?sidebar');
  await page.getByRole('button', { name: 'Add a task', exact: true }).click();
  const search = page.getByRole('combobox', { name: 'Search tasks' });
  await expect(page.getByRole('option')).toHaveText([
    'Open task 19',
    'Open task 11',
    'Open task 27',
    'Open task 15',
    'Open task 21',
    'Open task 23',
    'Open task 10',
    'Open task 16',
  ]);
  await search.fill('Open task 28');
  await expect(page.getByRole('option')).toHaveText(['Open task 28']);
  await search.fill('');
  await page.getByRole('option', { name: 'Open task 19', exact: true }).click();
  await page.getByRole('button', { name: 'Add a task', exact: true }).click();
  await expect(
    page.getByRole('option', { name: 'Open task 19', exact: true })
  ).toHaveCount(0);
  await expect(page.getByRole('option')).toHaveCount(8);
  await openList(page, '?sidebar&noRecents');
  await page.getByRole('button', { name: 'Add a task', exact: true }).click();
  await expect(page.getByRole('option')).toHaveCount(0);
  await expect(page.getByText('No tasks match', { exact: true })).toHaveCount(
    0
  );
  await search.fill('Open task 28');
  await expect(page.getByRole('option')).toHaveText(['Open task 28']);
});

test('prepends additions without expanding and preserves order on reload and refetch', async ({
  page,
}) => {
  await openList(page, '?sidebar');
  const rows = page.locator('[data-calendar-task]');
  const ids = () =>
    rows.evaluateAll((elements) =>
      elements.map((element) => element.getAttribute('data-calendar-task'))
    );
  const add = async (title: string) => {
    await page.getByRole('button', { name: 'Add a task', exact: true }).click();
    await page.getByRole('combobox', { name: 'Search tasks' }).fill(title);
    await page.getByRole('option', { name: title, exact: true }).click();
  };
  await expect
    .poll(ids)
    .toEqual(['task-0', 'task-1', 'task-2', 'task-3', 'task-4']);
  await add('Open task 28');
  await expect
    .poll(ids)
    .toEqual(['task-27', 'task-0', 'task-1', 'task-2', 'task-3']);
  await expect(
    page.getByRole('button', { name: 'Show less', exact: true })
  ).toHaveCount(0);
  await add('Open task 27');
  const collapsed = ['task-26', 'task-27', 'task-0', 'task-1', 'task-2'];
  await expect.poll(ids).toEqual(collapsed);
  await page
    .getByRole('button', { name: 'Refresh task data', exact: true })
    .click();
  await expect.poll(ids).toEqual(collapsed);
  await page.reload();
  await expect.poll(ids).toEqual(collapsed);
  await page.getByRole('button', { name: 'Show more', exact: true }).click();
  await expect(rows).toHaveCount(10);
  const expanded = await ids();
  await add('Open task 26');
  await expect.poll(ids).toEqual(['task-25', ...expanded]);
  await expect(
    page.getByRole('button', { name: 'Show less', exact: true })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Refresh task data', exact: true })
    .click();
  await expect.poll(ids).toEqual(['task-25', ...expanded]);
});
