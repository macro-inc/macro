/**
 * Reading a page where its scripts can't answer for it: a function run in
 * a DevTools isolated world of the page's main frame, whose built-ins
 * (`querySelectorAll`, `getAttribute`, `value`, `document.title`) are its
 * own. The DOM is shared, so what the page puts there is still read, as
 * data. Every reading that decides an outcome goes through here; only the
 * page's own callbacks run in its world.
 */
import type { CDPSession } from 'playwright-core';
import type { Page } from './page.ts';

/** The name of the world every reading (and every judgment of the fallback's `controls.ts`) runs in. */
const worldName = 'captcha-solver';

/** The page navigated (or closed) while it was being read: it moved on. */
export class NavigatedAway extends Error {}

/** DevTools' ways of saying the frame or its context went away mid-call. */
const goneMidCall =
  /Cannot find context|Execution context was destroyed|No frame for given id|Could not create isolated world|Inspected target navigated|Target closed|frame.*(detached|navigat)/i;

/** A page that navigated mid-call throws; that is the page moving on, not a failure. */
export const navigatedAway = (error: unknown): boolean =>
  error instanceof NavigatedAway ||
  (error instanceof Error &&
    /context was destroyed|navigat/i.test(error.message));

/** What a reading is for, on its span. */
export type ReadOf = 'find' | 'before' | 'fields' | 'after';

/** Times one reading, for its span; `unmeasured` when nobody asks. */
export type Measure = <Value>(
  of: ReadOf,
  read: () => Promise<Value>
) => Promise<Value>;
export const unmeasured: Measure = (_of, read) => read();

/** What a reading answered, and the page load it read. */
export type Read<Value> = {
  readonly value: Value;
  /** The main frame's loader: it changes only when a new document loads, never on `pushState`. */
  readonly loaderId: string;
};

/** A fresh isolated world in frame `frameId`, reached over `session`: its execution context's id. */
export const isolatedWorld = async (
  session: CDPSession,
  frameId: string
): Promise<number> =>
  (
    await session.send('Page.createIsolatedWorld', {
      frameId,
      worldName,
      grantUniveralAccess: false,
    })
  ).executionContextId;

/**
 * Calls `functionDeclaration` (a self-contained function's source) in the
 * world `executionContextId`, with plain `values`, and answers what it
 * returns, by value.
 */
export const callInWorld = async <Value>(
  session: CDPSession,
  executionContextId: number,
  functionDeclaration: string,
  values: readonly unknown[]
): Promise<Value> => {
  const { result, exceptionDetails } = await session.send(
    'Runtime.callFunctionOn',
    {
      executionContextId,
      functionDeclaration,
      arguments: values.map((value) => ({ value })),
      returnByValue: true,
      awaitPromise: true,
    }
  );
  if (exceptionDetails !== undefined)
    throw new Error(
      `isolated world: ${exceptionDetails.exception?.description ?? exceptionDetails.text}`
    );
  return result.value as Value;
};

/**
 * Runs `read` (self-contained: it is sent as its source) with `values` in
 * a fresh isolated world of the page's main frame, and answers what it
 * returns, by value, with the loader of the document it read. Throws
 * {@link NavigatedAway} when the page moved on meanwhile.
 */
export const inIsolatedWorld = async <Values extends readonly unknown[], Value>(
  page: Page,
  read: (...values: Values) => Value,
  values: Values
): Promise<Read<Value>> => {
  const session: CDPSession = await page.context().newCDPSession(page);
  try {
    const { frameTree } = await session.send('Page.getFrameTree');
    const executionContextId = await isolatedWorld(session, frameTree.frame.id);
    return {
      value: await callInWorld<Value>(
        session,
        executionContextId,
        read.toString(),
        values
      ),
      loaderId: frameTree.frame.loaderId,
    };
  } catch (error) {
    if (error instanceof Error && goneMidCall.test(error.message))
      throw new NavigatedAway(error.message);
    throw error;
  } finally {
    await session.detach().catch(() => undefined);
  }
};
