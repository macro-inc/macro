// A thread that could not be loaded: the Retry under "Unable to load this
// email" loads it once the service answers again.

import { loadAppSteadily } from './harness/drafts';
import { expect, test } from './harness/fixtures';
import { catchUpFinished } from './harness/list';
import { sidebarTab } from './harness/states-list';
import { deliverEach, row } from './harness/ways-thread';
import { failThreadUntilRetry } from './harness/ways-thread-more';
import { did } from './ledger/record';

// The thread is read from Macro's own store, whichever mailbox it came
// from. Gmail only.
test.describe('a thread that fails to load', () => {
  test.use({ provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, a thread whose load failed stays on its error: Retry
  // does not ask for the thread again.
  test('Retry loads the thread after a failed load', async ({
    page,
    mailbox,
  }) => {
    // Finish startup before delivery and keep live recovery out of this
    // manual-Retry check. The list request brings the fresh thread in.
    await page.routeWebSocket(/\/dss\/items\/soup\/graphql\/ws/, () => {});
    await mailbox.open();
    await expect
      .poll(() => catchUpFinished(page), { timeout: 60_000 })
      .toBe(true);
    const ids = await deliverEach(mailbox, ['Agenda']);
    const retry = await failThreadUntilRetry(page, ids.Agenda);

    await sidebarTab(page, 'All mail');
    await row(page, ids.Agenda).click();
    await expect(page.getByText('Unable to load this email')).toBeVisible({
      timeout: 60_000,
    });
    await expect(page.getByText('About Agenda.')).toHaveCount(0);

    await retry();
    did('AL-191');
    await expect(page.getByText('About Agenda.').first()).toBeVisible();
    await expect(page.getByText('Unable to load this email')).toHaveCount(0);
  });
});
