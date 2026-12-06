// A thread's state changed back from the list: marked not done from
// Archived, unstarred from its row, brought back from Trash with the toast's
// Undo; and the notices that say a change still waits for the mailbox. Each
// for a Gmail and an Outlook inbox.

import type { Page } from '@playwright/test';
import { graphqlOperation, loadAppSteadily } from './harness/drafts';
import { expect, type Mailbox, test } from './harness/fixtures';
import { emulatorUrl, trashFolder } from './harness/journeys';
import {
  catchUpFinished,
  focusedRowId,
  focusRow,
  openThreadId,
  rowIds,
  watchRowIds,
} from './harness/list';
import { notice } from './harness/send';
import type { Provider } from './harness/stack';
import {
  holdOperation,
  refuseOperation,
  sidebarTab,
} from './harness/states-list';
import { hold } from './harness/states-send1';
import { threadMessages } from './harness/thread';
import { replyAtGmail } from './harness/ways-list-more';
import { titleMenu } from './harness/ways-organise';
import { confirmed, did, saw } from './ledger/record';

const from = 'Grace <grace@example.com>';

/** Whether Mail's list has the keyboard. */
function listHasKeyboard(page: Page) {
  return page.evaluate(() => {
    const active = document.activeElement;
    return (
      active?.getAttribute('role') === 'grid' &&
      active.getAttribute('aria-label') === 'Email'
    );
  });
}

/** The row of a thread in the list. */
function row(page: Page, threadId: string) {
  return page.locator(`[data-soup-entity] [data-entity-id="${threadId}"]`);
}

/** The provider's copy of the message with this subject. */
async function held(mailbox: Mailbox, subject: string) {
  return (await mailbox.providerMessages()).find(
    (message) => message.subject === subject
  );
}

/** The threads the storage service holds as the user's favorites. */
async function favorites(mailbox: Mailbox): Promise<string[]> {
  const response = await mailbox.api('/dss/favorites');
  const body = (await response.json()) as {
    favorites: { entityType: string; entityId: string }[];
  };
  return body.favorites
    .filter(({ entityType }) => entityType === 'email_thread')
    .map(({ entityId }) => entityId);
}

/**
 * Makes the provider answer a route late, so a change Macro has accepted
 * stays unconfirmed for that long.
 */
async function delayProvider(
  mailbox: Mailbox,
  route: string,
  delayMs: number
): Promise<void> {
  const response = await fetch(
    `${emulatorUrl(mailbox, mailbox.inbox.provider)}/_emulator/faults`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ route, delay_ms: delayMs }),
    }
  );
  if (!response.ok) {
    throw new Error(
      `delay refused: ${response.status} ${await response.text()}`
    );
  }
}

const PROVIDERS: Provider[] = ['GMAIL', 'OUTLOOK'];

/**
 * Moves the thread to Trash from the list on screen, waits for the mailbox to
 * hold it there, then presses Undo with the restore held unanswered and
 * reloads, so the list reads its tab from the server, which no longer lists
 * the thread. Returns the held restore and every set of rows shown since.
 */
async function undoConfirmedTrash(
  page: Page,
  mailbox: Mailbox,
  provider: Provider,
  thread: { id: string; subject: string },
  tab?: string
) {
  const threadId = thread.id;
  await focusRow(page, threadId);
  await page.keyboard.press('Shift+Digit3');
  await expect(row(page, threadId)).toHaveCount(0);
  const moved = notice(page, 'Moved to Trash');
  await moved.hover();
  await expect
    .poll(async () =>
      (await mailbox.providerMessages()).some(
        (message) =>
          message.subject === thread.subject &&
          message.labels.includes(trashFolder(provider))
      )
    )
    .toBe(true);
  const restore = await holdOperation(
    page,
    'SetEmailThreadFolderStates',
    (body) => body.includes('"value":false')
  );
  await moved.getByRole('button', { name: 'Undo' }).click();
  did('AL-414');
  await expect.poll(() => rowIds(page)).toContain(threadId);

  await page.reload();
  if (tab) await sidebarTab(page, tab);
  const shown = await watchRowIds(page);
  await expect
    .poll(() => catchUpFinished(page), { timeout: 60_000 })
    .toBe(true);
  await expect.poll(() => rowIds(page)).toContain(threadId);
  expect(restore.count()).toBeGreaterThan(0);
  return { restore, shown };
}

/** Whether the thread, once listed, stayed in every set of rows since. */
async function stayedListed(
  shown: () => Promise<string[][]>,
  threadId: string
): Promise<boolean> {
  const sets = await shown();
  const first = sets.findIndex((rows) => rows.includes(threadId));
  return (
    first >= 0 && sets.slice(first).every((rows) => rows.includes(threadId))
  );
}

/** Three threads in the inbox, the middle one open in the reading pane, its
 * reader showing it (the list's row shows the same text). */
async function openInReadingPane(page: Page, mailbox: Mailbox) {
  const subjects = ['Agenda', 'Minutes', 'Budget'];
  for (const subject of subjects)
    await mailbox.deliver({ from, subject, text: `About ${subject}.` });
  const ids: string[] = [];
  for (const subject of subjects) ids.push((await mailbox.synced(subject)).id);

  await mailbox.open();
  await expect
    .poll(() => catchUpFinished(page), { timeout: 60_000 })
    .toBe(true);
  await page.getByRole('button', { name: 'Show reading pane' }).click();
  const [above, trashed] = (await rowIds(page)).filter((id) =>
    ids.includes(id)
  );
  const subject = subjects[ids.indexOf(trashed)];
  await focusRow(page, trashed);
  await page.keyboard.press('Enter');
  await expect.poll(() => openThreadId(page)).toBe(trashed);
  await expect(
    page
      .getByRole('region', { name: 'Reading pane' })
      .getByText(`About ${subject}.`)
      .first()
  ).toBeVisible();
  return { above, trashed, subject };
}

for (const provider of PROVIDERS) {
  test.describe(`a thread's state in ${provider === 'GMAIL' ? 'a Gmail' : 'an Outlook'} inbox`, () => {
    test.use({ provider });
    test.beforeEach(({ page }) => loadAppSteadily(page));

    // When this fails, Unarchive on a done thread shows its notice (or
    // nothing) and the thread stays out of the inbox, in Macro or at the
    // provider.
    test('a done thread marked not done is back in the inbox', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
      const agenda = await mailbox.synced('Agenda');
      await mailbox.synced('Minutes');
      const library = page.getByRole('navigation', { name: 'Email library' });
      const tabs = page.getByRole('navigation', { name: 'Email tabs' });

      await mailbox.open();
      await focusRow(page, agenda.id);
      await page.keyboard.press('e');
      await expect(row(page, agenda.id)).toHaveCount(0);
      await expect
        .poll(async () => (await held(mailbox, 'Agenda'))?.inInbox)
        .toBe(false);

      await library.getByRole('button', { name: 'Archived' }).click();
      await expect(page).toHaveURL(/tab=archived/);
      await expect.poll(() => rowIds(page)).toEqual([agenda.id]);
      await row(page, agenda.id).hover();
      await expect(
        row(page, agenda.id).getByRole('button', { name: 'Unarchive email' })
      ).toBeEnabled();
      saw('STL-037', 'F-072');
      await row(page, agenda.id)
        .getByRole('button', { name: 'Unarchive email' })
        .click();
      did('AL-063');
      // No notice: the row leaving Archived shows it went through.
      await expect(row(page, agenda.id)).toHaveCount(0);
      saw('STL-042');

      await tabs.getByRole('button', { name: 'Inbox' }).click();
      await expect(page).not.toHaveURL(/tab=archived/);
      await expect.poll(() => rowIds(page)).toContain(agenda.id);
      saw('STL-954');
      await expect
        .poll(async () => (await held(mailbox, 'Agenda'))?.inInbox)
        .toBe(true);
      confirmed('F-072');
    });

    // When this fails, the star stays on the row, or comes off the row while
    // the thread is still one of the user's favorites.
    test('unstarring a row takes the thread out of the favorites', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
      const agenda = await mailbox.synced('Agenda');
      await mailbox.synced('Minutes');

      await mailbox.open();
      await focusRow(page, agenda.id);
      await page.keyboard.press('s');
      await expect.poll(() => favorites(mailbox)).toEqual([agenda.id]);

      const star = row(page, agenda.id).getByRole('button', {
        name: 'Unstar email',
      });
      await row(page, agenda.id).hover();
      await expect(star).toBeEnabled();
      await star.click();
      did('AL-060', 'F-074');
      await expect(
        row(page, agenda.id).getByRole('button', { name: 'Star email' })
      ).toBeVisible();
      await expect(star).toHaveCount(0);
      saw('STL-036', 'F-074');
      // The star is a Macro favorite: the storage service holds it.
      await expect.poll(() => favorites(mailbox)).toEqual([]);
      confirmed('F-074');
    });

    // When this fails, Undo in the "Moved to Trash" notice does nothing (the
    // thread stays in the provider's trash and out of the list), or it leaves
    // the keyboard off the list, so the list's keys do nothing until a click.
    test('Undo in the Trash notice brings the thread back', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
      const agenda = await mailbox.synced('Agenda');
      await mailbox.synced('Minutes');

      await mailbox.open();
      await focusRow(page, agenda.id);
      // '#' as a keyboard types it: Shift with the 3 key.
      await page.keyboard.press('Shift+Digit3');
      await expect(row(page, agenda.id)).toHaveCount(0);
      // The notice stays for as long as the pointer is on it: the provider
      // can take longer over the move than the notice otherwise lasts.
      const moved = notice(page, 'Moved to Trash');
      await moved.hover();
      await expect
        .poll(async () => (await held(mailbox, 'Agenda'))?.labels)
        .toContain(trashFolder(provider));

      await moved.getByRole('button', { name: 'Undo' }).click();
      did('AL-414');
      // No notice: the row coming back shows the Undo went through.
      await expect.poll(() => rowIds(page)).toContain(agenda.id);
      saw('STL-408');
      await expect
        .poll(async () => (await held(mailbox, 'Agenda'))?.labels)
        .not.toContain(trashFolder(provider));
      expect((await held(mailbox, 'Agenda'))?.inInbox).toBe(true);
      // Back on the restored row, the list's keys work without a click.
      await expect.poll(() => focusedRowId(page)).toBe(agenda.id);
      await page.keyboard.press('Shift+Digit3');
      await expect(row(page, agenda.id)).toHaveCount(0);
      confirmed('F-083');
    });

    test('a restore completing during Mail search leaves its cursor alone', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({
        from,
        subject: 'Agenda',
        text: 'Meeting agenda.',
      });
      await mailbox.deliver({
        from,
        subject: 'Minutes',
        text: 'Meeting minutes.',
      });
      const agenda = await mailbox.synced('Agenda');
      const minutes = await mailbox.synced('Minutes');
      const now = Date.now();
      // The stack has no search service. Return both threads so the restored
      // one is a valid cursor target in the new search as well.
      await page.route(/\/dss\/search(\?|$)/, (route) =>
        route.fulfill({
          json: {
            results: [agenda, minutes].map(({ id, name }) => ({
              type: 'email',
              thread_id: id,
              name: `Meeting result: ${name}`,
              owner_id: mailbox.user.macroUserId,
              link_id: mailbox.inbox.linkId,
              created_at: now,
              updated_at: now,
              viewed_at: null,
              is_read: false,
              is_important: true,
              is_draft: false,
              inbox_visible: true,
              participants: [],
              snippet: 'Meeting',
              properties: [],
              email_message_search_results: [],
            })),
            next_cursor: null,
          },
        })
      );

      await mailbox.open();
      await focusRow(page, agenda.id);
      await page.keyboard.press('Shift+Digit3');
      await expect(row(page, agenda.id)).toHaveCount(0);
      const restore = await hold(
        page,
        (request) =>
          graphqlOperation(request) === 'SetEmailThreadFolderStates' &&
          Boolean(request.postData()?.includes('"value":false'))
      );
      await notice(page, 'Moved to Trash')
        .getByRole('button', { name: 'Undo' })
        .click();
      await restore.arrived;

      const grid = page.getByRole('grid', { name: 'Email' });
      const originalGrid = await grid.elementHandle();
      await page.keyboard.press('ControlOrMeta+f');
      const search = page.getByRole('searchbox', { name: 'Search email' });
      await expect(search).toBeFocused();
      await search.fill('meeting');
      await expect(row(page, minutes.id)).toContainText(
        'Meeting result: Minutes'
      );
      await expect(row(page, agenda.id)).toContainText(
        'Meeting result: Agenda'
      );
      await grid.focus();
      await focusRow(page, minutes.id);

      await restore.release();
      await expect(notice(page, 'Restored from Trash')).toBeVisible();
      await expect(row(page, agenda.id)).toContainText(
        'Meeting result: Agenda'
      );
      expect(
        await grid.evaluate(
          (element, original) => element === original,
          originalGrid
        )
      ).toBe(true);
      await expect(grid).toBeFocused();
      await expect.poll(() => focusedRowId(page)).toBe(minutes.id);
    });

    // When this fails, Undo of a Trash made in the open thread, whose view
    // the Trash closes, leaves the keyboard on the page or the list's cursor
    // on another thread, so the list's keys miss the restored one.
    test('Undo of a Trash from the open thread returns the list to its row', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
      const agenda = await mailbox.synced('Agenda');
      await mailbox.synced('Minutes');

      await mailbox.open();
      await expect
        .poll(() => catchUpFinished(page), { timeout: 60_000 })
        .toBe(true);
      await focusRow(page, agenda.id);
      await page.keyboard.press('Enter');
      await expect.poll(() => openThreadId(page)).toBe(agenda.id);
      await expect(page.getByText('About Agenda.').first()).toBeVisible();
      await page.keyboard.press('Shift+Digit3');
      await expect.poll(() => openThreadId(page)).toBeUndefined();
      await expect(row(page, agenda.id)).toHaveCount(0);

      // Undo from the keyboard: its button takes the focus it presses with.
      const undo = notice(page, 'Moved to Trash').getByRole('button', {
        name: 'Undo',
      });
      await undo.focus();
      await page.keyboard.press('Enter');
      did('AL-414');
      await expect.poll(() => rowIds(page)).toContain(agenda.id);
      await expect.poll(() => focusedRowId(page)).toBe(agenda.id);
      await page.keyboard.press('Shift+Digit3');
      await expect(row(page, agenda.id)).toHaveCount(0);
    });

    // When this fails, a Trash from the thread in the reading pane leaves the
    // keyboard on the page, so the list's keys do nothing until a click, or
    // its Undo leaves the list's cursor on another thread.
    test('a Trash from the reading pane leaves the keyboard in the list, and its Undo the cursor on the thread', async ({
      page,
      mailbox,
    }) => {
      const { above, trashed } = await openInReadingPane(page, mailbox);
      await page.keyboard.press('Shift+Digit3');
      await expect.poll(() => openThreadId(page)).toBeUndefined();
      await expect(row(page, trashed)).toHaveCount(0);
      await expect.poll(() => listHasKeyboard(page)).toBe(true);

      const moved = notice(page, 'Moved to Trash');
      await moved.hover();
      await moved.getByRole('button', { name: 'Undo' }).click();
      did('AL-414');
      await expect.poll(() => rowIds(page)).toContain(trashed);
      await expect.poll(() => focusedRowId(page)).toBe(trashed);
      await page.keyboard.press('k');
      await expect.poll(() => focusedRowId(page)).toBe(above);
    });

    // When this fails, Delete in the menu after the subject of the thread in
    // the reading pane leaves the keyboard on the page, or its Undo takes the
    // list's cursor off a thread opened since.
    test('Delete in the reading pane leaves the keyboard in the list, and its Undo a thread opened since', async ({
      page,
      mailbox,
    }) => {
      const { above, trashed, subject } = await openInReadingPane(
        page,
        mailbox
      );
      await titleMenu(page, subject, /^Delete/);
      await expect.poll(() => openThreadId(page)).toBeUndefined();
      await expect(row(page, trashed)).toHaveCount(0);
      await expect.poll(() => listHasKeyboard(page)).toBe(true);
      await expect.poll(() => focusedRowId(page)).toBeDefined();
      await page.keyboard.press('k');
      await expect.poll(() => focusedRowId(page)).toBe(above);
      await expect.poll(() => openThreadId(page)).toBe(above);

      const moved = notice(page, 'Moved to Trash');
      await moved.hover();
      await moved.getByRole('button', { name: 'Undo' }).click();
      await expect.poll(() => rowIds(page)).toContain(trashed);
      await expect.poll(() => openThreadId(page)).toBe(above);
      await expect.poll(() => focusedRowId(page)).toBe(above);
    });

    // When this fails, Undo in the "Moved to Trash" notice leaves the thread
    // out of the list until the Trash and its restore are answered, or a
    // restore the service refuses leaves it in the list without saying so.
    test('Undo in the Trash notice shows the thread before the Trash is answered', async ({
      page,
      mailbox,
    }) => {
      const TRASH = (body: string) => body.includes('"value":true');
      const RESTORE = (body: string) => body.includes('"value":false');
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      const agenda = await mailbox.synced('Agenda');
      await refuseOperation(page, 'SetEmailThreadFolderStates', RESTORE);

      await mailbox.open();
      // Undo puts back what the cache held before the Trash, and the first
      // page shows before the cache has written it.
      await expect
        .poll(() => catchUpFinished(page), { timeout: 60_000 })
        .toBe(true);
      const trash = await holdOperation(
        page,
        'SetEmailThreadFolderStates',
        TRASH
      );
      await focusRow(page, agenda.id);
      await page.keyboard.press('Shift+Digit3');
      await expect(row(page, agenda.id)).toHaveCount(0);
      const moved = notice(page, 'Moved to Trash');
      await moved.hover();
      await expect.poll(() => trash.count()).toBe(1);

      await moved.getByRole('button', { name: 'Undo' }).click();
      did('AL-414');
      await expect.poll(() => rowIds(page)).toContain(agenda.id);
      saw('STL-408');
      expect(trash.count()).toBe(1);

      // The restore goes out after the Trash, and the service refuses it.
      await trash.release();
      await expect(notice(page, 'Failed to restore from Trash')).toBeVisible();
      saw('STL-408');
      await expect.poll(() => rowIds(page)).not.toContain(agenda.id);
    });

    // When this fails, Undo of a Trash made before the cache held the thread
    // (right after opening Mail) shows the thread from the list's page, then
    // takes it away again when the list reads the cache, until the restore is
    // answered.
    test('Undo of a Trash the cache could not read yet brings the thread back once', async ({
      page,
      mailbox,
    }) => {
      const RESTORE = (body: string) => body.includes('"value":false');
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
      const agenda = await mailbox.synced('Agenda');
      await mailbox.synced('Minutes');
      const restore = await holdOperation(
        page,
        'SetEmailThreadFolderStates',
        RESTORE
      );

      // Trashed as soon as it is listed, before the cache has stored it.
      await mailbox.open();
      await focusRow(page, agenda.id);
      await page.keyboard.press('Shift+Digit3');
      await expect(row(page, agenda.id)).toHaveCount(0);
      const moved = notice(page, 'Moved to Trash');
      const shown = await watchRowIds(page);
      await moved.getByRole('button', { name: 'Undo' }).click();
      did('AL-414');
      await expect.poll(() => restore.count()).toBe(1);
      await expect
        .poll(() => catchUpFinished(page), { timeout: 60_000 })
        .toBe(true);
      // Until the restore is answered the thread either stays out of the
      // list or, predicted back, stays in it: never in and then out.
      const listed = (await shown()).map((rows) => rows.includes(agenda.id));
      const first = listed.indexOf(true);
      expect(first < 0 ? [] : listed.slice(first)).not.toContain(false);
      await restore.release();
      await expect.poll(() => rowIds(page)).toContain(agenda.id);
    });

    // When this fails, Undo of a Trash the mailbox has already confirmed lists
    // the thread only while a server page still does, so a fresh read of
    // Inbox takes it away again until the restore is answered.
    test('Undo of a confirmed Trash keeps the thread listed through a fresh read of Inbox', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
      const agenda = await mailbox.synced('Agenda');
      await mailbox.synced('Minutes');

      await mailbox.open();
      await expect
        .poll(() => catchUpFinished(page), { timeout: 60_000 })
        .toBe(true);
      const { restore, shown } = await undoConfirmedTrash(
        page,
        mailbox,
        provider,
        { id: agenda.id, subject: 'Agenda' }
      );
      expect(await stayedListed(shown, agenda.id)).toBe(true);
      await restore.release();
      await expect
        .poll(async () => (await held(mailbox, 'Agenda'))?.inInbox)
        .toBe(true);
    });

    // When this fails, Undo of a Trash from All mail of a thread out of the
    // inbox lists it only while a server page still does.
    test('Undo of a confirmed Trash keeps an archived thread in All mail through a fresh read', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
      const agenda = await mailbox.synced('Agenda');
      await mailbox.synced('Minutes');

      await mailbox.open();
      await expect
        .poll(() => catchUpFinished(page), { timeout: 60_000 })
        .toBe(true);
      await focusRow(page, agenda.id);
      await page.keyboard.press('e');
      await expect
        .poll(async () => (await held(mailbox, 'Agenda'))?.inInbox)
        .toBe(false);
      await sidebarTab(page, 'All mail');
      const { restore, shown } = await undoConfirmedTrash(
        page,
        mailbox,
        provider,
        { id: agenda.id, subject: 'Agenda' },
        'All mail'
      );
      expect(await stayedListed(shown, agenda.id)).toBe(true);
      await restore.release();
    });

    // When this fails, a block the mailbox has not confirmed yet looks
    // finished: Settings › Email says nothing about the change in progress.
    test('Settings names a sender block that waits for the mailbox', async ({
      page,
      mailbox,
    }) => {
      await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
      const agenda = await mailbox.synced('Agenda');
      // The block is a filter at Gmail and an inbox rule at Outlook.
      await delayProvider(
        mailbox,
        provider === 'GMAIL' ? 'settings.filters.create' : 'rules.create',
        30_000
      );
      const waiting = async () => {
        const response = await mailbox.api('/email/email/settings/operations');
        return (
          (await response.json()) as {
            kind: string;
            resource: string;
            enabled: boolean;
            needs_attention: boolean;
          }[]
        ).map(({ kind, resource, enabled, needs_attention }) => ({
          kind,
          resource,
          enabled,
          needs_attention,
        }));
      };

      await mailbox.open();
      await row(page, agenda.id).click({ button: 'right' });
      await page.getByRole('menuitem', { name: 'Block Sender' }).click();
      await expect(notice(page, 'Sender block queued')).toBeVisible();

      await mailbox.open('/app/mail/~/settings/email');
      await expect(
        page.getByText(
          'Block grace@example.com: Waiting for mailbox confirmation.'
        )
      ).toBeVisible();
      saw('STX-019');
      // Waiting for the mailbox, not for a retry.
      expect(await waiting()).toEqual([
        {
          kind: 'sender_block',
          resource: 'grace@example.com',
          enabled: true,
          needs_attention: false,
        },
      ]);
      confirmed('F-180');
    });
  });
}

test.describe('a thread the owner replied to, in a Gmail inbox', () => {
  test.use({ provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, Undo of a confirmed Trash of a thread the owner replied
  // to lists it in Sent only while a server page still does.
  test('Undo of a confirmed Trash keeps a replied thread in Sent through a fresh read', async ({
    page,
    mailbox,
  }) => {
    await mailbox.deliver({
      from,
      subject: 'Agenda',
      text: 'About Agenda.',
      messageId: 'agenda-1@example.com',
    });
    await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
    const agenda = await mailbox.synced('Agenda');
    await mailbox.synced('Minutes');
    await replyAtGmail(mailbox, {
      inReplyTo: 'agenda-1@example.com',
      to: 'grace@example.com',
      subject: 'Re: Agenda',
      text: 'Thanks.',
    });
    await expect
      .poll(async () =>
        (await threadMessages(mailbox, agenda.id)).map(({ is_sent }) => is_sent)
      )
      .toEqual([false, true]);

    await mailbox.open();
    await expect
      .poll(() => catchUpFinished(page), { timeout: 60_000 })
      .toBe(true);
    await sidebarTab(page, 'Sent');
    await expect.poll(() => rowIds(page)).toContain(agenda.id);
    const { restore, shown } = await undoConfirmedTrash(
      page,
      mailbox,
      'GMAIL',
      { id: agenda.id, subject: 'Agenda' },
      'Sent'
    );
    expect(await stayedListed(shown, agenda.id)).toBe(true);
    await restore.release();
  });
});

test.describe('a change the Outlook mailbox has not confirmed', () => {
  test.use({ provider: 'OUTLOOK' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // Only an Outlook mailbox takes its changes as operations that the thread
  // can list. When this fails, a thread marked unread says nothing while
  // Outlook still holds it as read.
  test('the open thread says its unread mark waits for the mailbox', async ({
    page,
    mailbox,
  }) => {
    await mailbox.deliver({ from, subject: 'Agenda', text: 'About Agenda.' });
    await mailbox.deliver({ from, subject: 'Minutes', text: 'Attached.' });
    const agenda = await mailbox.synced('Agenda');
    await mailbox.synced('Minutes');
    const operations = async () => {
      const response = await mailbox.api(
        `/email/email/threads/${agenda.id}/operations`
      );
      return (
        (await response.json()) as {
          action: { kind: string; value: unknown };
          state: string;
        }[]
      ).map(({ action, state }) => ({ ...action, state }));
    };

    await page.setViewportSize({ width: 1600, height: 900 });
    await mailbox.open();
    await expect.poll(() => rowIds(page)).toContain(agenda.id);
    await page.getByRole('button', { name: 'Show reading pane' }).click();
    await row(page, agenda.id).click();
    await expect.poll(() => openThreadId(page)).toBe(agenda.id);
    await expect(page.getByText('About Agenda.')).toBeVisible();
    // Opening it marked it read; that is done before the unread is asked.
    await expect
      .poll(operations)
      .toEqual([{ kind: 'read', value: true, state: 'applied' }]);

    await delayProvider(mailbox, 'messages.update', 8_000);
    await page.keyboard.press('u');
    await expect(
      page.getByText('Mark as unread: Waiting for mailbox confirmation.')
    ).toBeVisible();
    saw('STL-080');
    saw('STL-082');
    expect(await operations()).toEqual([
      { kind: 'read', value: false, state: 'pending' },
    ]);
    confirmed('F-180');

    // Confirmed in the end: the notice goes and Outlook holds it unread.
    await expect
      .poll(async () => (await held(mailbox, 'Agenda'))?.read, {
        timeout: 40_000,
      })
      .toBe(false);
    await expect(
      page.getByText('Mark as unread: Waiting for mailbox confirmation.')
    ).toBeHidden();
  });
});
