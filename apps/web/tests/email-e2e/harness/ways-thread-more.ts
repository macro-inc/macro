// More of what the tests of the other ways into a thread's functions share,
// beside the frozen `ways-thread.ts`: the phone's thread address and header,
// and the reads of a thread still on their way.

import {
  expect,
  type JSHandle,
  type Locator,
  type Page,
  type Request,
} from '@playwright/test';
import { graphqlOperation, isReadMark } from './drafts';

/** The address of a thread opened on a phone, where it opens as a block. */
export function openedOnPhone(threadId: string): RegExp {
  return new RegExp(`/app/email/${threadId}$`);
}

/**
 * Puts the keyboard in the open thread, as a click on its subject does: the
 * thread's container takes focus, inside the split's key scope. A row click
 * leaves the focus on the page body.
 */
export async function keyboardInThread(
  page: Page,
  subject: string
): Promise<void> {
  await page.getByRole('heading', { name: subject, level: 1 }).click();
}

/**
 * The subject in a phone's thread header: the text beside Info ("Show
 * details"), which is no button of its own (its island opens the thread's
 * menu). Back is there only when there is somewhere to go back to.
 */
export function phoneHeaderSubject(page: Page, subject: string): Locator {
  const header = page
    .locator('div')
    .filter({ has: page.getByRole('button', { name: 'Show details' }) })
    .filter({ hasText: subject })
    .last();
  return header.getByText(subject, { exact: true });
}

/**
 * Counts the page's reads of a thread's messages, and its mark-read writes,
 * that are still on their way. An open thread takes a scroll to its top only
 * once those are done: one made while it still reads its messages loads no
 * older ones, and nothing asks again. The count stays above zero for half
 * a second after the last of them, so that the gap between a read and the
 * write that follows it does not read as done.
 */
export function threadReadsInFlight(page: Page): () => number {
  const inFlight = new Set<Request>();
  let last = 0;
  const done = (request: Request) => {
    if (inFlight.delete(request)) last = Date.now();
  };
  page.on('request', (request) => {
    if (request.method() !== 'POST') return;
    const body = request.postData() ?? '';
    if (
      body.includes('"EmailThreadPage"') ||
      isReadMark(graphqlOperation(request))
    )
      inFlight.add(request);
  });
  page.on('requestfinished', done);
  page.on('requestfailed', done);
  return () => inFlight.size || (Date.now() - last < 500 ? 1 : 0);
}

/** Keep a thread unavailable until a real Retry click, then await its read. */
export async function failThreadUntilRetry(
  page: Page,
  threadId: string
): Promise<() => Promise<void>> {
  const reads = threadReadsInFlight(page);
  let click: JSHandle<{ at: number }> | undefined;
  const isThreadRead = (request: Request) =>
    (request.url().includes(threadId) ||
      (request.postData() ?? '').includes(threadId)) &&
    (request.method() === 'GET' ||
      graphqlOperation(request) === 'EmailThreadPage');
  await page.route(/\/graphql(\?|$)|\/email\/threads\//, async (route) => {
    const request = route.request();
    if (!isThreadRead(request)) return route.fallback();
    // Record arrival before awaiting the browser: an already intercepted
    // read must not become the successful retry while that await runs.
    const arrivedAt = Date.now();
    const clickedAt = click && (await click.evaluate((state) => state.at));
    if (clickedAt && arrivedAt >= clickedAt) return route.fallback();
    return route.fulfill({ status: 500, body: 'unavailable' });
  });

  return async () => {
    await expect.poll(reads).toBe(0);
    const retry = page.getByRole('button', { name: 'Retry', exact: true });
    await expect(retry).toBeVisible();
    // Keep automatic recovery from removing Retry during Playwright's
    // actionability checks. Document capture also survives a panel remount.
    click = await page.evaluateHandle(() => {
      const state = { at: 0 };
      const release = (event: MouseEvent) => {
        if (!(event.target instanceof Element)) return;
        const button = event.target.closest('button');
        if (button?.textContent?.trim() !== 'Retry') return;
        if (
          !button
            .closest('[role="status"]')
            ?.textContent?.includes('Unable to load this email')
        )
          return;
        state.at = Date.now();
        document.removeEventListener('click', release, true);
      };
      document.addEventListener('click', release, true);
      return state;
    });
    await Promise.all([
      page.waitForResponse((response) => {
        const request = response.request();
        return response.ok() && isThreadRead(request);
      }),
      retry.click(),
    ]);
  };
}
