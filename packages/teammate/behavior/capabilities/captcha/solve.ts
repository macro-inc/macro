/**
 * One solve on the current tab, start to finish, and what the page did:
 * detect the challenge, have the harness solve it, put the token in the page,
 * then look again. The outcome is what was observed, never what was hoped.
 */
import type { Trace, TraceSpan } from '../../agent/trace.ts';
import { hostOf } from '../browser/browse.ts';
import { type Refused, requestSolve, type SolveResult } from './brain.ts';
import {
  type Challenge,
  type Detection,
  detect,
  type Puzzle,
  solvePageUrl,
  type UnsupportedProvider,
} from './detect.ts';
import { type Measure, NavigatedAway, unmeasured } from './isolated.ts';
import {
  injectToken,
  type Page,
  type PageRead,
  readFacts,
  readPageFacts,
  settle,
  settleMs,
  targetIdOf,
  watchActivity,
} from './page.ts';
import type { SubmitWatch } from './submit.ts';

/**
 * How the page shows a token took: it moved to another page, or the
 * challenge is gone from this one. The widget's callback running is not
 * evidence: the solver runs it itself.
 */
export type Evidence = 'navigated' | 'challengeGone';

export type Outcome =
  | { readonly outcome: 'solved'; readonly evidence: Evidence }
  /** The token is in the widget's field (and its callback ran, if it names one), but the challenge is still shown: submit the form. */
  | { readonly outcome: 'injected' }
  /** The owner took over the screen during the solve: the solver stopped. */
  | { readonly outcome: 'ownerDriving' }
  /** The token couldn't be placed, or the page showed the challenge again. */
  | { readonly outcome: 'stillChallenged' }
  | { readonly outcome: 'noChallenge' }
  | {
      readonly outcome: 'unsupported';
      readonly provider: UnsupportedProvider;
      /** Set when the check is a picture or slider puzzle, which the fallback may take. */
      readonly puzzle?: Puzzle;
    }
  /** The tab went elsewhere while the harness was solving. */
  | { readonly outcome: 'pageChanged' }
  | Exclude<SolveResult, { readonly outcome: 'solved' }>
  | Refused;

export type SolveNeeds = {
  /** Runs `use` on the agent's current tab. */
  readonly withPage: <Value>(
    use: (page: Page) => Promise<Value>
  ) => Promise<Value>;
  /** Runs `use` on the tab with this DevTools target id; undefined when it is gone. */
  readonly withTarget: <Value>(
    targetId: string,
    use: (page: Page) => Promise<Value>
  ) => Promise<Value | undefined>;
  readonly relay: { readonly url: string; readonly token: string };
  readonly fetch: (request: Request) => Promise<Response>;
  readonly trace: Trace;
  /** Whether the owner has taken over the screen; checked before each step that touches the page. */
  readonly ownerDriving: () => Promise<boolean>;
  /**
   * Starts watching the solved tab for the page's own submit, in the
   * background, under the span `parent` (`submit.ts`). Returns at once.
   */
  readonly watchSubmit: (watch: SubmitWatch, parent?: string) => void;
};

type Found = {
  /** The tab the challenge is on: the token goes to it, not to whichever tab is newest by then. */
  readonly targetId: string;
  readonly url: string;
  readonly pageUrl: string;
  readonly challenge: Challenge;
  readonly callback?: string;
  /** The browser's user agent, for a solve through the agent's own exit. */
  readonly userAgent?: string;
};

const sameChallenge = (detection: Detection, found: Found): boolean =>
  detection.kind === 'supported' &&
  detection.challenge.kind === found.challenge.kind &&
  detection.challenge.siteKey === found.challenge.siteKey;

/** Detects the challenge on the current tab, if any, without touching it. */
export const findChallenge = async (
  page: Page,
  measure: Measure = unmeasured
): Promise<Found | Exclude<Outcome, { outcome: 'solved' }>> => {
  const facts = await readFacts(page, measure);
  const detection = detect(facts);
  if (detection.kind === 'none') return { outcome: 'noChallenge' };
  if (detection.kind === 'unsupported')
    return {
      outcome: 'unsupported',
      provider: detection.provider,
      ...(detection.puzzle === undefined ? {} : { puzzle: detection.puzzle }),
    };
  const pageUrl = solvePageUrl(page.url());
  if (pageUrl === undefined) return { outcome: 'noChallenge' };
  return {
    targetId: await targetIdOf(page),
    url: page.url(),
    pageUrl,
    challenge: detection.challenge,
    ...(detection.callback === undefined
      ? {}
      : { callback: detection.callback }),
    ...(facts.userAgent === undefined ? {} : { userAgent: facts.userAgent }),
  };
};

const isFound = (value: Found | Outcome): value is Found =>
  'challenge' in value;

/** A page that navigated mid-read throws; that is the page moving on, not a failure. */
export const contextDestroyed = (error: unknown): boolean =>
  error instanceof NavigatedAway ||
  (error instanceof Error &&
    /context was destroyed|navigat/i.test(error.message));

/** The frames of `urls` that are a check's own, as `detect` knows them. */
const checkFrames = (urls: readonly string[]): readonly string[] =>
  urls.filter(
    (url) =>
      detect({
        url: '',
        title: '',
        widgets: [],
        frames: [url],
        scripts: [],
        markers: [],
      }).kind === 'supported'
  );

/** What applying a token came to, and when it went in (unless it never got that far). */
type Applied = { readonly outcome: Outcome; readonly injectedAt?: number };

/**
 * Puts the token in, waits for the page, and says what it saw. "Navigated"
 * is a change of origin or path from right before the token went in, so a
 * hash or query change during the solve doesn't count.
 */
const apply = async (
  page: Page,
  found: Found,
  token: string,
  ownerDriving: () => Promise<boolean>,
  measure: Measure,
  span: TraceSpan
): Promise<Applied> => {
  const before = page.url();
  if (solvePageUrl(before) !== found.pageUrl)
    return { outcome: { outcome: 'pageChanged' } };
  // The page may have swapped its widget while the harness solved: the token is for the old one.
  const ahead = await readPageFacts(page, measure, 'before');
  if (!sameChallenge(detect(ahead.facts), found))
    return { outcome: { outcome: 'pageChanged' } };
  // Checked again on the tab itself: the owner may have taken over while we attached.
  if (await ownerDriving()) return { outcome: { outcome: 'ownerDriving' } };
  // The check's own frames, as the browser lists them: a widget whose frame is still there isn't gone.
  const framesBefore = checkFrames(ahead.facts.frames);

  // Watched from before the token goes in: the callback may start a request at once.
  const activity = watchActivity(page);
  const injectedAt = Date.now();
  let injected: Awaited<ReturnType<typeof injectToken>> | undefined;
  try {
    injected = await injectToken(
      page,
      {
        challenge: found.challenge,
        token,
        ...(found.callback === undefined ? {} : { callback: found.callback }),
      },
      measure
    );
  } catch (error) {
    activity.stop();
    if (!contextDestroyed(error)) throw error;
  }
  if (found.challenge.kind !== 'turnstile')
    span.set('captcha.enterprise', found.challenge.enterprise);
  if (injected === undefined) span.set('captcha.injected', 'navigatedAway');
  else {
    span.set('captcha.fields_filled', injected.filled);
    span.set('captcha.callback', injected.callback);
    span.set('captcha.callback_from', injected.callbackFrom);
    span.set('captcha.callbacks_found', injected.callbacksFound);
    span.set('captcha.execute_answered', injected.executeAnswered);
    span.set('captcha.callback_timer_ms', injected.timerMs);
  }
  // A page whose callback ran has reacted, or started to, by now: looked at
  // soon (or once the callback's own timers are due) unless still busy. Without one, it may yet react through its own
  // listeners, so it gets the whole wait.
  try {
    await settle(
      page,
      before,
      settleMs,
      injected?.callback === 'ran' ? activity : undefined,
      injected?.timerMs
    );
  } finally {
    activity.stop();
  }

  const applied = (outcome: Outcome): Applied => ({ outcome, injectedAt });
  let afterRead: PageRead;
  try {
    afterRead = await readPageFacts(page, measure, 'after');
  } catch (error) {
    if (!contextDestroyed(error)) throw error;
    await settle(page, page.url());
    afterRead = await readPageFacts(page, measure, 'after');
  }
  const after = detect(afterRead.facts);
  // Moved on: a new document loaded (never a `pushState`).
  const moved = afterRead.loaderId !== ahead.loaderId;
  const framesRemain = checkFrames(afterRead.facts.frames).some((frame) =>
    framesBefore.includes(frame)
  );
  if (after.kind === 'none' && !framesRemain)
    return applied({
      outcome: 'solved',
      evidence: moved ? 'navigated' : 'challengeGone',
    });
  if (
    !moved &&
    (sameChallenge(after, found) || after.kind === 'none') &&
    injected !== undefined &&
    (injected.filled > 0 ||
      injected.executeAnswered ||
      injected.callback === 'ran')
  )
    return applied({ outcome: 'injected' });
  return applied({ outcome: 'stillChallenged' });
};

/** A solve the page took without leaving: the agent submits it next, and that answer is worth seeing. */
const staysOnPage = (outcome: Outcome): boolean =>
  outcome.outcome === 'injected' ||
  (outcome.outcome === 'solved' && outcome.evidence === 'challengeGone');

/**
 * The whole solve. The tab is let go while the harness solves (up to two
 * minutes) and taken again to apply the token, after checking it is still on
 * the page the challenge was on.
 */
export const solveOnPage = (
  needs: SolveNeeds,
  { solveId, runId }: { readonly solveId: string; readonly runId: string }
): Promise<Outcome> =>
  needs.trace('captcha.solve', async (span) => {
    // Each reading of the page in its isolated world is a span of its own, and counted.
    let reads = 0;
    const measure: Measure = (of, read) =>
      needs.trace('captcha.read', async (reading) => {
        reading.set('captcha.read_of', of);
        const started = performance.now();
        try {
          return await read();
        } catch (error) {
          // The page moving on mid-read is expected, but this reading failed.
          if (error instanceof NavigatedAway) reading.fail?.('navigatedAway');
          throw error;
        } finally {
          reads += 1;
          span.set('captcha.reads', reads);
          reading.set(
            'captcha.read_ms',
            Math.round((performance.now() - started) * 10) / 10
          );
        }
      });
    if (await needs.ownerDriving()) {
      span.set('captcha.outcome', 'ownerDriving');
      return { outcome: 'ownerDriving' };
    }
    const found = await needs.trace('captcha.find', () =>
      needs.withPage((page) => findChallenge(page, measure))
    );
    if (!isFound(found)) {
      span.set('captcha.outcome', found.outcome);
      return found;
    }
    span.set('captcha.kind', found.challenge.kind);
    span.set('captcha.solve_id', solveId);
    span.set('browser.host', hostOf(found.url));

    // The harness polls CapSolver for up to two minutes: its own span, joined by the harness's.
    const solved = await needs.trace('captcha.harness_solve', async (call) => {
      const result = await requestSolve(needs, {
        runId,
        solveId,
        pageUrl: found.pageUrl,
        challenge: found.challenge,
        ...(found.userAgent === undefined
          ? {}
          : { userAgent: found.userAgent }),
        traceparent: call.traceparent(),
      });
      call.set('captcha.outcome', result.outcome);
      return result;
    });
    if (solved.outcome !== 'solved') {
      span.set('captcha.outcome', solved.outcome);
      return solved;
    }
    span.set('captcha.task_id', solved.taskId);

    // The owner may have taken over while the harness was solving: their screen, not ours.
    if (await needs.ownerDriving()) {
      span.set('captcha.outcome', 'ownerDriving');
      return { outcome: 'ownerDriving' };
    }
    const applied = await needs.trace('captcha.apply', (applying) =>
      needs.withTarget(found.targetId, (page) =>
        apply(page, found, solved.token, needs.ownerDriving, measure, applying)
      )
    );
    const outcome = applied?.outcome ?? ({ outcome: 'pageChanged' } as const);
    span.set('captcha.outcome', outcome.outcome);
    if (applied?.injectedAt !== undefined && staysOnPage(outcome)) {
      try {
        needs.watchSubmit(
          {
            targetId: found.targetId,
            runId,
            solveId,
            injectedAt: applied.injectedAt,
          },
          span.traceparent()
        );
        span.set('captcha.submit_watch', 'started');
      } catch {
        // The watch is only for the record: it never fails the solve.
        span.set('captcha.submit_watch', 'failed');
      }
    }
    if (outcome.outcome === 'solved')
      span.set('captcha.evidence', outcome.evidence);
    return outcome;
  });
