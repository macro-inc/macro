// Other ways to move the list's cursor and to open a row's menus: the keys
// that jump to the first and the last row, the cursor keys after a click left
// focus on a button, the command menu from the list, the row's context menu
// and its lightning button. Focus and menus only, so the mailbox's provider
// decides nothing: Gmail alone.

import { loadAppSteadily } from './harness/drafts';
import { expect, test } from './harness/fixtures';
import { focusedRowId, focusRow, openThreadId, rowIds } from './harness/list';
import { filterGroup, filterMenu, openFilterMenu } from './harness/ways-list1';
import {
  deliverThreads,
  listShows,
  row,
  rowCheckbox,
  selectedIds,
} from './harness/ways-list2';
import { did } from './ledger/record';

/** Each key that jumps, and the end of the list it jumps to. */
const JUMPS = [
  { keys: ['End'], to: 'last' },
  { keys: ['Home'], to: 'first' },
  { keys: ['Shift+G'], to: 'last' },
  { keys: ['ControlOrMeta+ArrowUp'], to: 'first' },
  { keys: ['ControlOrMeta+ArrowDown'], to: 'last' },
  { keys: ['g', 'g'], to: 'first' },
] as const;

test.describe("other ways to move the list's cursor, in a Gmail inbox", () => {
  test.use({ provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, one of Home, Cmd+ArrowUp, g g (first row) or End,
  // Shift+G, Cmd+ArrowDown (last row) leaves the cursor where it was.
  test('each key that jumps puts the cursor on the first or the last row', async ({
    page,
    mailbox,
  }) => {
    const ids = await deliverThreads(mailbox, [
      'Alpha',
      'Bravo',
      'Charlie',
      'Delta',
    ]);

    await mailbox.open();
    await listShows(page, Object.values(ids));
    const rows = await rowIds(page);
    await expect.poll(() => focusedRowId(page)).toBeDefined();
    for (const { keys, to } of JUMPS) {
      for (const key of keys) await page.keyboard.press(key);
      did('AL-049');
      await expect
        .poll(() => focusedRowId(page), { message: keys.join(' ') })
        .toBe(to === 'first' ? rows[0] : rows[rows.length - 1]);
    }
  });

  // When this fails, j or k leaves the keyboard on the button a click left
  // focused (the sidebar's Inbox item, or the header's Filter once its menu
  // closes), so Enter presses that button instead of opening the row the
  // cursor moved to.
  test('j and k take the keyboard back from a clicked button, so Enter opens the row', async ({
    page,
    mailbox,
  }) => {
    const ids = await deliverThreads(mailbox, ['Alpha', 'Bravo', 'Charlie']);
    const list = page.getByRole('grid', { name: 'Email' });
    const inboxItem = page
      .getByRole('navigation', { name: 'Email tabs' })
      .getByRole('button', { name: 'Inbox' });
    const filter = filterGroup(page).getByRole('button', {
      name: 'Filter email',
    });
    const menu = filterMenu(page);
    const anotherRow = async () => {
      const cursor = await focusedRowId(page);
      const other = (await rowIds(page)).find((id) => id !== cursor);
      if (!other) throw new Error('no row besides the cursor');
      return other;
    };

    await mailbox.open();
    await listShows(page, Object.values(ids));
    await expect.poll(() => focusedRowId(page)).toBeDefined();

    await inboxItem.click();
    did('AL-001');
    await expect(inboxItem).toBeFocused();
    const first = await anotherRow();
    await focusRow(page, first);
    await expect(list).toBeFocused();
    await page.keyboard.press('Enter');
    did('AL-050');
    await expect.poll(() => openThreadId(page)).toBe(first);
    await page.getByText('Reply...').waitFor();

    await page.keyboard.press('Escape');
    did('AL-123');
    await expect.poll(() => openThreadId(page)).toBeUndefined();
    await listShows(page, Object.values(ids));
    await expect.poll(() => focusedRowId(page)).toBe(first);

    await openFilterMenu(page);
    did('AL-018');
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);
    await expect(filter).toBeFocused();
    const second = await anotherRow();
    await focusRow(page, second);
    await expect(list).toBeFocused();
    await page.keyboard.press('Enter');
    did('AL-050');
    await expect.poll(() => openThreadId(page)).toBe(second);
    await expect(menu).toHaveCount(0);
  });

  // When this fails, Cmd+K on the list opens no command menu, a right-click
  // on a row opens no menu of the thread's actions, or the row's lightning
  // button opens no command menu for that thread.
  test('the command menu, the context menu and the lightning button open from a row', async ({
    page,
    mailbox,
  }) => {
    const ids = await deliverThreads(mailbox, ['Agenda', 'Minutes']);
    const search = page.getByRole('textbox', { name: 'Search actions...' });
    const results = page.getByRole('listbox', { name: 'Search results' });

    await mailbox.open();
    await listShows(page, Object.values(ids));

    // Nothing selected: the app's command menu, not a thread's actions.
    await page.keyboard.press('ControlOrMeta+k');
    const palette = page.getByRole('dialog');
    await expect(palette.getByRole('textbox')).toBeFocused();
    await expect(search).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(palette).toHaveCount(0);

    // A row selected: the list's own binding opens that thread's actions,
    // which the app-wide Ctrl+K does not.
    await (await rowCheckbox(page, ids.Minutes)).click();
    expect(await selectedIds(page)).toEqual([ids.Minutes]);
    await page.keyboard.press('ControlOrMeta+k');
    did('AL-402');
    await expect(search).toBeVisible();
    await expect(
      results.getByRole('option', { name: /^Mark done/ })
    ).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(search).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect.poll(() => selectedIds(page)).toEqual([]);

    await row(page, ids.Minutes).click({ button: 'right' });
    did('AL-411');
    const menu = page.getByRole('menu');
    await expect(
      menu.getByRole('menuitem', { name: /^Mark Done/ })
    ).toBeVisible();
    await menu.press('Escape');
    await expect(menu).toHaveCount(0);

    await row(page, ids.Agenda).hover();
    await row(page, ids.Agenda)
      .getByRole('button', { name: 'Open command menu' })
      .click();
    did('AL-077');
    await expect(search).toBeVisible();
    await expect(
      results.getByRole('option', { name: /^Mark done/ })
    ).toBeVisible();
    // It is the menu of the row whose button was pressed.
    await expect(page.getByRole('dialog').getByText('Agenda')).toBeVisible();
  });
});
