/**
 * Reading a page where it can't lie: a function run in a DevTools isolated
 * world of one frame, whose built-ins (`querySelectorAll`, `getAttribute`,
 * `textContent`, `document.title`, `RegExp`) are its own, not the page's.
 * The page's DOM is shared, so what it puts in attributes and text is
 * still read, as data. Everything that decides what a check is, or whether
 * it is gone, reads through here; only the page's own callbacks run in its
 * main world.
 */
import type { Page } from './page.ts';

/** The name of the world every reading runs in. */
const worldName = 'captcha-solver';

type Session = Awaited<
  ReturnType<ReturnType<Page['context']>['newCDPSession']>
>;

/**
 * Runs `functionSource` (a self-contained function's source, as
 * `Function.prototype.toString` gives it) with `values` as its arguments
 * in a fresh isolated world of the page's main frame, and answers what it
 * returns, by value. Throws when the page navigated meanwhile, as a page
 * evaluate does (the message says the context was destroyed).
 */
export const inIsolatedWorld = async <Value>(
  page: Page,
  functionSource: string,
  values: readonly unknown[]
): Promise<Value> => {
  const session: Session = await page.context().newCDPSession(page);
  try {
    const { frameTree } = await session.send('Page.getFrameTree');
    const { executionContextId } = await session.send(
      'Page.createIsolatedWorld',
      {
        frameId: frameTree.frame.id,
        worldName,
        grantUniveralAccess: false,
      }
    );
    const { result, exceptionDetails } = await session.send(
      'Runtime.callFunctionOn',
      {
        executionContextId,
        functionDeclaration: functionSource,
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
  } catch (error) {
    // A world whose frame navigated away is a destroyed context, as the page's own would be.
    if (
      error instanceof Error &&
      /Cannot find context|Execution context was destroyed|frame.*(detached|navigat)/i.test(
        error.message
      )
    )
      throw new Error(
        `Execution context was destroyed, most likely because of a navigation: ${error.message}`
      );
    throw error;
  } finally {
    await session.detach().catch(() => undefined);
  }
};
