/**
 * Clearing a human check (a CAPTCHA) on your own browser's current tab:
 * `solveCaptcha` hands it to a solver, then tells you what the page did.
 */
import { readFile } from 'node:fs/promises';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { TraceSpan } from '../../agent/trace.ts';
import { fill } from '../../prompt/fill.ts';
import { type LaterContext, tellRunningTask } from '../later/index.ts';
import type { StatusContext, StatusPorts } from '../status/context.ts';
import { logSeen } from '../work-log/index.ts';
import { endRun, type Observed, startRun } from './brain.ts';
import type { CaptchaContext } from './context.ts';
import { fallbackTrigger, runFallback } from './fallback.ts';
import handOffText from './hand-off.md' with { type: 'text' };
import type { Page } from './page.ts';
import retryText from './retry.md' with { type: 'text' };
import { findChallenge, type Outcome, solveOnPage } from './solve.ts';
import { mostTries, pageOf, type Tries } from './tries.ts';
import whyGaveUp from './why-gave-up.md' with { type: 'text' };
import whyNoVerifyButton from './why-no-verify-button.md' with { type: 'text' };
import whyNotCleared from './why-not-cleared.md' with { type: 'text' };
import whyOutOfTime from './why-out-of-time.md' with { type: 'text' };
import whyPaused from './why-paused.md' with { type: 'text' };
import whyPicturePuzzle from './why-picture-puzzle.md' with { type: 'text' };
import whyTooManyTries from './why-too-many-tries.md' with { type: 'text' };
import whyUnsupported from './why-unsupported.md' with { type: 'text' };

type Needs = Pick<CaptchaContext, 'captcha' | 'relay' | 'macro' | 'trace'> &
  Pick<LaterContext, 'jobs' | 'post' | 'clock' | 'agentBoot'> & {
    readonly config: Pick<CaptchaContext['config'], 'me'>;
    /** The status line, told when a solve starts and ends. */
    readonly status: Pick<StatusPorts, 'signal'>;
  };

/**
 * Why a check goes to a person, as one of our own sentences (`why-*.md`):
 * a solver names one with its hand-off, never its own words, so nothing a
 * page says reaches the agent this way. The fallback names the last four.
 */
export type HandOffWhy =
  | 'unsupported'
  | 'notCleared'
  | 'imageChallenge'
  | 'verifyButtonMissing'
  | 'fallbackOutOfTime'
  | 'fallbackGaveUp';

const whyText: Readonly<Record<HandOffWhy, string>> = {
  unsupported: whyUnsupported,
  notCleared: whyNotCleared,
  imageChallenge: whyPicturePuzzle,
  verifyButtonMissing: whyNoVerifyButton,
  fallbackOutOfTime: whyOutOfTime,
  fallbackGaveUp: whyGaveUp,
};

/** What one solver run came to: its best attempt, or why there was none. */
export type RunOutcome = (
  | Outcome
  /** Your owner is driving your screen; it's theirs until they hand it back. */
  | { readonly outcome: 'ownerDriving' }
  /** The solver threw before any attempt came to an outcome. */
  | { readonly outcome: 'solverFailed' }
  /** The run ran past its deadline (`CaptchaConfig.deadlineMs`). */
  | { readonly outcome: 'timeout' }
) & {
  /** On a hand-off, why, in place of the outcome's own (`HandOffWhy`). */
  readonly why?: HandOffWhy;
};

export type SolveCaptchaResult =
  | RunOutcome
  /** Another solve holds your browser. */
  | { readonly outcome: 'busy' }
  /** Your browser has no window or tab to look at. */
  | { readonly outcome: 'browserUnavailable' }
  /** The solver has had its tries at this page's check lately: a person completes it. */
  | { readonly outcome: 'tooManyTries' };

/** Outcomes the agent goes on from itself; every other one goes to a person. */
const carryOn = [
  'solved',
  'injected',
  'noChallenge',
  'ownerDriving',
  'busy',
  'browserUnavailable',
  'pageChanged',
] as const;
const goesOn: ReadonlySet<string> = new Set(carryOn);

/** An outcome nothing more can be done about here: a person completes the check. */
export type HandOffOutcome = Exclude<
  SolveCaptchaResult,
  { readonly outcome: (typeof carryOn)[number] }
>;

export const isHandOff = (
  result: SolveCaptchaResult
): result is HandOffOutcome => !goesOn.has(result.outcome);

/** What the harness keeps of a run's outcome: its kind, and how a solved page showed it. */
const observedOf = (result: RunOutcome): Observed =>
  result.outcome === 'solved'
    ? { outcome: 'solved', evidence: result.evidence }
    : { outcome: result.outcome };

/** What to do next, for each outcome, with your owner's screen link when it's theirs to do. */
export type Answer = SolveCaptchaResult & {
  readonly next: string;
  /** Your screen in Macro, for your owner to take over, when known. */
  readonly screen?: string;
};

const readOrMissing = (path: string): Promise<string | undefined> =>
  readFile(path, 'utf8').catch(() => undefined);

/** Your owner's link to take over your screen, if the harness has said which computer this is. */
const screenLink = async (needs: Needs): Promise<string | undefined> => {
  const harness = (
    await readOrMissing(needs.captcha.config.harnessIdFile)
  )?.trim();
  if (harness === undefined || !/^[0-9a-f-]{36}$/i.test(harness))
    return undefined;
  const origin = (await needs.macro()).webAppUrl.replace(/\/+$/, '');
  return `${origin}/app/screen/${harness}?mode=drive`;
};

/** Why a check goes to a person, in our own words. */
const whyOf = (result: HandOffOutcome): string =>
  'why' in result && result.why !== undefined
    ? fill(whyText[result.why])
    : result.outcome === 'tooManyTries'
      ? fill(whyTooManyTries)
      : result.outcome === 'budgetExceeded'
        ? fill(whyPaused, { limit: result.limit })
        : fill(
            whyText[
              result.outcome === 'unsupported' ? 'unsupported' : 'notCleared'
            ]
          );

/**
 * When nothing more can be done here: a person completes the check in this
 * browser, asked in one message (the agent's blocker or reply) with the
 * screen link. Never put as a problem with anyone's Macro sign-in or
 * access: the check is the website's.
 */
const handOff = (result: HandOffOutcome): string =>
  fill(handOffText, { why: whyOf(result) });

/**
 * Whether trying a fresh check again may clear it: not for a kind no solver
 * takes, a spending cap, a refused run, or tries already spent.
 */
const retryable = (result: HandOffOutcome): boolean =>
  !(
    result.outcome === 'unsupported' ||
    result.outcome === 'budgetExceeded' ||
    result.outcome === 'refused' ||
    result.outcome === 'tooManyTries' ||
    ('why' in result && result.why === 'unsupported')
  );

/** Whether `next` hands the check to a person: no try left, or none that may help. */
const goesToPerson = (result: SolveCaptchaResult, left: number): boolean =>
  isHandOff(result) && !(left > 0 && retryable(result));

/** How many tries are left, in words. */
const triesLeft = (left: number): string =>
  `${left} more ${left === 1 ? 'try' : 'tries'}`;

/**
 * What `solveCaptcha` tells the agent to do next, for each outcome. With
 * `left` tries left for this page, a check it couldn't clear is tried again
 * on a fresh challenge before it goes to a person.
 */
export const nextStep = (result: SolveCaptchaResult, left = 0): string => {
  const outcome = result.outcome;
  if (outcome === 'solved') return 'Cleared. Carry on with the page.';
  if (outcome === 'injected')
    return left > 0
      ? `The token is in the form, but the page hasn't reacted: submit the form, then check the page. If it still shows the check, or says the check wasn't answered, reload the page for a fresh check and call solveCaptcha again (${triesLeft(left)} for this page).`
      : "The token is in the form, but the page hasn't reacted: submit the form, then check the page. If it still shows the check, don't try again: hand it to your owner in one message with the `screen` link, as for any check you can't clear.";
  if (outcome === 'noChallenge') return 'No human check on this tab.';
  if (outcome === 'ownerDriving')
    return 'Your owner is driving your screen. Do not reach it another way (desktop tools included) until they hand it back, then look before acting.';
  if (outcome === 'busy') return 'Another solve is running. Wait for it.';
  if (outcome === 'browserUnavailable')
    return 'Your browser has no window or tab open: open the page in it, then try again.';
  if (outcome === 'pageChanged')
    return 'The tab moved on during the solve. Look at the page and try again if the check is still there.';
  return isHandOff(result) && !goesToPerson(result, left)
    ? fill(retryText, { why: whyOf(result), left: triesLeft(left) })
    : handOff(result);
};

/**
 * What kind of page shows the check, from its address alone: Google's
 * "unusual traffic" page (`/sorry/`), which blocks the whole page and comes
 * from the exit's reputation, or any other page.
 */
export const pageKind = (url: string): 'google_sorry' | 'other' => {
  if (!URL.canParse(url)) return 'other';
  const { hostname, pathname } = new URL(url);
  return /(^|\.)google\.[a-z.]+$/.test(hostname) &&
    pathname.startsWith('/sorry/')
    ? 'google_sorry'
    : 'other';
};

/** Where the check is, for the lines below: the page's host, or "the page" when it has none. */
export const placeOf = (url: string): string => {
  const host = new URL(url).hostname;
  return host === '' ? 'the page' : host;
};

/** What whoever waits on the task is told once the solver's run, which blocks for minutes, starts. */
export const startLine = (place: string): string =>
  `Working through a human check on ${place}; this can take a minute or two.`;

/**
 * What they are told after the run: how it went, in their terms. Nothing on
 * a hand-off: the agent's one message says it, with the screen link.
 */
export const outcomeLine = (
  result: RunOutcome,
  place: string
): string | undefined => {
  const outcome = result.outcome;
  if (outcome === 'solved') return `Got past the human check on ${place}.`;
  if (outcome === 'injected')
    return `Answered the human check on ${place}; checking that the page took it.`;
  if (outcome === 'noChallenge')
    return `The human check on ${place} was gone by the time I got to it.`;
  if (outcome === 'pageChanged')
    return `The page moved on during the human check on ${place}; looking at it again.`;
  if (outcome === 'ownerDriving')
    return `Paused on the human check on ${place} while my owner uses my screen.`;
  return undefined;
};

/**
 * How often the solver tried this page lately. A ledger that can't be read
 * counts as none, said on the span, so a broken file never blocks a solve.
 */
const triedAt = async (
  tries: Tries,
  page: string,
  span: TraceSpan
): Promise<number> => {
  try {
    return await tries.count(page);
  } catch {
    span.set('captcha.tries_ledger', 'unreadable');
    return 0;
  }
};

/** Says a line to whoever waits on the running task; a line that can't be said never stops the solve. */
const tell = async (
  needs: Needs,
  span: TraceSpan,
  key: string,
  text: string
): Promise<void> => {
  try {
    span.set(key, (await tellRunningTask(needs, text)).delivery);
  } catch {
    span.set(key, 'failed');
  }
};

/** Most attempts one run makes. */
export const mostAttempts = 2;

/** After these an attempt is retried, once: a fresh solve may clear what this one couldn't. */
const retried: ReadonlySet<Outcome['outcome']> = new Set([
  'unsolvable',
  'timeout',
  'stillChallenged',
]);

/**
 * The attempt to report: a solved one stands (a later attempt can only find
 * the check gone); otherwise the last one, which says what the page is like
 * now (an earlier `injected` is stale once the owner took over or the page
 * moved on).
 */
export const bestOutcome = (
  attempts: readonly Outcome[]
): Outcome | undefined =>
  attempts.find(({ outcome }) => outcome === 'solved') ?? attempts.at(-1);

/**
 * What clears a check inside the harness's run `runId`: plain code, then,
 * where that can still help, the fallback (a capped model run driving the
 * page), with the same run and the same outcomes.
 */
export type Solver = (runId: string) => Promise<RunOutcome>;

/** Runs `use` on the one tab a solve is pinned to. */
type OnTab = <Value>(use: (page: Page) => Promise<Value>) => Promise<Value>;

/** Pins a solve to `targetId`: a tab closed since is an error, never another tab. */
const pinnedTo =
  (needs: Needs, targetId: string): OnTab =>
  async (use) => {
    const answer = await needs.captcha.withTab(targetId, use);
    if (answer === undefined) throw new Error('the tab closed');
    return answer;
  };

/**
 * Solves on the current tab, up to {@link mostAttempts} times: find the
 * widget, have the harness solve it, put the token in and run the widget's
 * callback, look again. Every harness call carries `deadline`.
 */
export const plainSolver =
  (
    needs: Needs,
    span: TraceSpan,
    deadline: AbortSignal,
    withPage: OnTab
  ): Solver =>
  async (runId) => {
    const relay = await needs.relay();
    const { captcha } = needs;
    const attempt = () =>
      solveOnPage(
        {
          withPage,
          withTarget: captcha.withTab,
          relay,
          fetch: (request) =>
            captcha.fetch(new Request(request, { signal: deadline })),
          trace: needs.trace,
          ownerDriving: async () =>
            (await captcha.driving.driver()).kind === 'owner',
          watchSubmit: captcha.watchSubmit,
        },
        { solveId: crypto.randomUUID(), runId }
      );
    span.set('captcha.attempts', 0);
    const first = await attempt();
    span.set('captcha.attempts', 1);
    if (!retried.has(first.outcome) || deadline.aborted) return first;
    let second: Outcome;
    try {
      second = await attempt();
    } catch {
      // A retry that throws leaves the first attempt's outcome standing.
      return first;
    }
    span.set('captcha.attempts', 2);
    return bestOutcome([first, second]) ?? second;
  };

/**
 * The plain solver, then the fallback (`fallback.ts`) when the plain one
 * ended where it may help and the agent has one: its outcome is the run's.
 */
export const withFallback =
  (
    needs: Needs,
    span: TraceSpan,
    deadline: AbortSignal,
    /** The tab the check was found on. */
    targetId: string,
    /** Runs this solve has ended itself: the caller doesn't end them again. */
    ended: Set<string>,
    plain: Solver
  ): Solver =>
  async (runId) => {
    const first = await plain(runId);
    const fallback = needs.captcha.fallback;
    const trigger = fallbackTrigger(first);
    if (fallback === undefined || trigger === undefined || deadline.aborted)
      return first;
    span.set('captcha.fallback', trigger);
    const { captcha } = needs;
    const harness = {
      relay: await needs.relay(),
      fetch: (request: Request) =>
        captcha.fetch(new Request(request, { signal: deadline })),
    };
    // The fallback runs in a run of its own, under the same lease: the
    // harness ends the plain run with its last solve, and each run keeps
    // what its own attempts came to.
    // Ends go out without the deadline: an end the deadline cut off would
    // leave the run holding the agent's one live run until it expires.
    const ending = { relay: harness.relay, fetch: captcha.fetch };
    await needs.trace('captcha.end_run', async () =>
      endRun(ending, runId, observedOf(first))
    );
    ended.add(runId);
    const second = await needs.trace('captcha.start_run', async () =>
      startRun(harness)
    );
    if (second.outcome !== 'started') {
      span.set('captcha.fallback_run', second.outcome);
      return first;
    }
    span.set('captcha.fallback_run_id', second.runId);
    let result: RunOutcome = first;
    try {
      result = await runFallback(
        {
          ...fallback,
          config: captcha.config.fallback,
          // The same pinned tab the plain solve worked on.
          withTarget: captcha.withTab,
          relay: harness.relay,
          fetch: captcha.fetch,
          trace: needs.trace,
          ownerDriving: async () =>
            (await captcha.driving.driver()).kind === 'owner',
        },
        { runId: second.runId, targetId, plain: first, trigger, deadline }
      );
      return result;
    } catch {
      // A fallback that fails leaves the plain outcome standing.
      span.fail?.('fallback_threw');
      return first;
    } finally {
      await needs.trace('captcha.end_run', async () =>
        endRun(ending, second.runId, observedOf(result))
      );
    }
  };

/** Answers `outcome` once `signal` aborts (at once if it has). */
const onAbort = (
  signal: AbortSignal,
  outcome: RunOutcome
): Promise<RunOutcome> =>
  new Promise((resolve) => {
    if (signal.aborted) resolve(outcome);
    else
      signal.addEventListener('abort', () => resolve(outcome), { once: true });
  });

/**
 * Runs `solver` until `deadline` aborts, then answers `timeout`, or until
 * the owner takes the screen (`tookOver`), then answers `ownerDriving`,
 * without waiting for it: its harness calls carry both signals, so they
 * stop too.
 */
const withDeadline =
  (solver: Solver, deadline: AbortSignal, tookOver: AbortSignal): Solver =>
  (runId) =>
    Promise.race([
      solver(runId),
      onAbort(tookOver, { outcome: 'ownerDriving' }),
      onAbort(deadline, { outcome: 'timeout' }),
    ]);

/** A running solve's watch for the owner taking the screen. */
export type OwnerWatch = {
  /** Aborts the first time the owner is seen driving. */
  readonly signal: AbortSignal;
  readonly stop: () => void;
};

/**
 * Looks every `everyMs` for the owner driving the screen. A take-over during
 * a solve makes the check theirs: the solve stops waiting on the solver and
 * tries nothing more, even after they hand the screen back (what it would
 * find then is their work, not a check gone by itself). A look that fails
 * counts as not driving.
 */
export const watchOwner = (
  driver: () => Promise<{ readonly kind: string }>,
  everyMs: number
): OwnerWatch => {
  const seen = new AbortController();
  const look = async () => {
    try {
      if ((await driver()).kind === 'owner') seen.abort();
    } catch {
      // Looked again next time.
    }
  };
  const timer = setInterval(() => {
    if (!seen.signal.aborted) look().catch(() => undefined);
  }, everyMs);
  return { signal: seen.signal, stop: () => clearInterval(timer) };
};

/**
 * Clears the human check (CAPTCHA) on your browser's current tab: reCAPTCHA
 * v2 or v3, or Cloudflare Turnstile. A solver solves it and puts the answer
 * in the page; the outcome is what the page did after, so read `next`.
 * Where that leaves the check up (the page wants a click, or the check is
 * the site's own picture or slider puzzle), a short capped model run tries
 * the page itself. Anything else (a Cloudflare "Just a moment…" page,
 * hCaptcha, DataDome) comes back `unsupported`, which goes to a person. A
 * failure says to reload the page and try a fresh check again, up to three
 * tries for one page in half an hour, then to hand it to a person, with the
 * `screen` link when there is one. `ownerAsked`: your owner asked you to try
 * again, which you always do; it starts the page's tries over. `reason`
 * says what you were doing, for
 * the log. Your browser is the solver's until it returns, at most five
 * minutes (`CaptchaConfig.deadlineMs`). Whoever waits on the task you're doing is told, for you, when the
 * solver starts and, unless it goes to a person, how it went: don't say
 * either again.
 */
export const solveCaptcha = (
  needs: Needs,
  {
    reason,
    ownerAsked = false,
  }: {
    readonly reason: string;
    /** Your owner asked you to try this check again: always honoured, and the page's tries start over. */
    readonly ownerAsked?: boolean;
  }
): Promise<Answer> =>
  needs.trace('captcha.solve_captcha', async (span) => {
    span.set('captcha.reason_length', reason.length);
    span.set('captcha.owner_asked', ownerAsked);
    /** Tries left for this page after this one; none until the page is known. */
    let left = 0;
    const answer = async (result: SolveCaptchaResult): Promise<Answer> => {
      span.set('captcha.outcome', result.outcome);
      const next = nextStep(result, left);
      // Asked of a person: the hand-back's wake says the agent asked for it.
      if (goesToPerson(result, left))
        await needs.captcha.askTakeOver().catch(() => undefined);
      const screen =
        result.outcome === 'solved' || result.outcome === 'noChallenge'
          ? undefined
          : await screenLink(needs);
      return { ...result, next, ...(screen === undefined ? {} : { screen }) };
    };

    const driver = await needs.captcha.driving.driver();
    if (driver.kind === 'owner') return answer({ outcome: 'ownerDriving' });
    if (driver.kind === 'solver') return answer({ outcome: 'busy' });

    // Nothing to solve, or nothing the solver takes: say so without starting it.
    // The tab the agent is working in, pinned for the whole solve.
    let found: Awaited<ReturnType<typeof findChallenge>>;
    let onTab: OnTab;
    let targetId: string;
    try {
      targetId = await needs.captcha.currentTab();
      onTab = pinnedTo(needs, targetId);
      found = await needs.trace('captcha.find', () => onTab(findChallenge));
    } catch {
      return answer({ outcome: 'browserUnavailable' });
    }
    // A picture puzzle goes on to the fallback, when the agent has one.
    const puzzle =
      !('challenge' in found) && found.outcome === 'unsupported'
        ? found.puzzle
        : undefined;
    if (
      !('challenge' in found) &&
      (puzzle === undefined || needs.captcha.fallback === undefined)
    )
      return answer(found);
    if ('challenge' in found) span.set('captcha.kind', found.challenge.kind);
    if (puzzle !== undefined) span.set('captcha.puzzle', puzzle);
    let url: string;
    try {
      url =
        'challenge' in found
          ? found.url
          : await onTab(async (page) => page.url());
    } catch {
      return answer({ outcome: 'browserUnavailable' });
    }
    span.set('captcha.page_kind', pageKind(url));
    // Which network met the check: a reputation check shows on one, not the other.
    const network = await needs.captcha.exit().catch(() => undefined);
    if (network !== undefined) span.set('browser.exit', network);
    if ('challenge' in found)
      span.set(
        'captcha.data_s',
        found.challenge.kind === 'recaptchaV2' &&
          found.challenge.dataS !== undefined
      );
    // The work log shows each token check met and how it came out; written
    // by this code, never the model. A failed write is logged by the work log
    // and never changes the answer. A picture puzzle isn't one of the
    // challenges the work log takes (`crates/ai/teammates/teammate_work_log`), so it is
    // answered without a row.
    const kind = 'challenge' in found ? found.challenge.kind : undefined;
    const answered = async (result: SolveCaptchaResult): Promise<Answer> => {
      const given = await answer(result);
      if (kind === undefined) return given;
      await logSeen(needs.captcha.workLog, {
        kind: 'captcha',
        summary: `Met a human check (${kind}): ${result.outcome}`,
        detail: { challenge: kind, outcome: result.outcome },
      });
      return given;
    };

    // The solver's own tries at this page are bounded; the owner's ask
    // starts them over once its run has started. `ownerAsked` is the
    // agent's word for it: the prompts, not this code, keep it honest.
    const page = pageOf(url);
    const { tries } = needs.captcha;
    const tried = ownerAsked ? 0 : await triedAt(tries, page, span);
    span.set('captcha.tries_before', tried);
    if (tried >= mostTries) return answered({ outcome: 'tooManyTries' });
    left = mostTries - tried - 1;

    const leaseId = crypto.randomUUID();
    if (!(await needs.captcha.driving.acquire(leaseId)))
      return answered({ outcome: 'busy' });
    try {
      const place = placeOf(url);
      // The harness admits the run (one at a time, per-agent caps) and binds every model call and solve to it.
      const run = await needs.trace('captcha.start_run', async () =>
        startRun({ relay: await needs.relay(), fetch: needs.captcha.fetch })
      );
      // A refused start answers at once: nobody waited, so nothing is said.
      if (run.outcome !== 'started') return await answered(run);
      // A try that can't be written still runs: the count only undercounts.
      await (ownerAsked ? tries.restart(page) : tries.record(page)).catch(() =>
        span.set('captcha.tries_ledger', 'unwritten')
      );

      // The run blocks for minutes: whoever waits on the task hears so first,
      // and how it went after, from here rather than the agent, whose own
      // milestone so soon after would be held back as too frequent.
      await tell(needs, span, 'captcha.start_line', startLine(place));
      span.set('captcha.run_id', run.runId);
      const host = new URL(url).hostname;
      needs.status.signal({
        kind: 'captcha',
        phase: 'start',
        ...(host === '' ? {} : { host }),
      });
      let observed: Observed = { outcome: 'solverFailed' };
      const ended = new Set<string>();
      const owner = watchOwner(
        needs.captcha.driving.driver,
        needs.captcha.config.ownerPollMs
      );
      try {
        const deadline = AbortSignal.timeout(needs.captcha.config.deadlineMs);
        // The solver's harness calls stop at the deadline or the take-over.
        const stop = AbortSignal.any([deadline, owner.signal]);
        let result: RunOutcome;
        try {
          result = await needs.captcha.busy.hold(() =>
            withDeadline(
              withFallback(
                needs,
                span,
                stop,
                targetId,
                ended,
                plainSolver(needs, span, stop, onTab)
              ),
              deadline,
              owner.signal
            )(run.runId)
          );
        } catch {
          // A solver that throws ends as a failure, unless the owner took
          // the screen meanwhile: then it is theirs.
          span.fail?.('solver_threw');
          result =
            owner.signal.aborted ||
            (await needs.captcha.driving.driver()).kind === 'owner'
              ? { outcome: 'ownerDriving' }
              : { outcome: 'solverFailed' };
        }
        // Whatever an attempt said, a take-over during the run makes the
        // check the owner's: not a check that went away by itself.
        if (owner.signal.aborted && result.outcome !== 'solved')
          result = { outcome: 'ownerDriving' };
        observed = observedOf(result);
        if (result.outcome === 'solved')
          await tries
            .clear(page)
            .catch(() => span.set('captcha.tries_ledger', 'unwritten'));
        const line = outcomeLine(result, place);
        if (line === undefined) span.set('captcha.outcome_line', 'handOff');
        else await tell(needs, span, 'captcha.outcome_line', line);
        return await answered(result);
      } finally {
        owner.stop();
        span.set('captcha.owner_took_over', owner.signal.aborted);
        needs.status.signal({ kind: 'captcha', phase: 'end' });
        // A failure to end it only delays the next run until the run expires.
        if (!ended.has(run.runId))
          await needs.trace('captcha.end_run', async () =>
            endRun(
              { relay: await needs.relay(), fetch: needs.captcha.fetch },
              run.runId,
              observed
            )
          );
      }
    } finally {
      await needs.captcha.driving.release(leaseId);
    }
  });

export const captchaModule = module({
  name: 'captcha',
  summary:
    'Clear a human check (CAPTCHA) on your browser’s current tab, or learn it is one for your owner.',
  docs: `When a page in your browser shows a human check ("I'm not a robot", a Cloudflare Turnstile box), call solveCaptcha with what you were doing. Read its \`next\` and do that. Never click, solve or script a CAPTCHA yourself, and don't try to bypass one on your own with another browser, user agent, or proxy (if your owner explicitly directs a network, proxy, or browser change to troubleshoot a site, follow their instruction while still using solveCaptcha for any human check that appears).

Use it only for what your owner asked of you. Never to make accounts in bulk, buy tickets automatically, or collect data that isn't public.

Whoever waits on the task you're doing is told, for you, when the solver starts (it can take a minute or two) and, unless the check goes to a person, how it went: don't say either again.

Outcomes: solved (carry on); injected (submit the form); noChallenge; unsupported, unsolvable, timeout, vendorError, budgetExceeded, refused, solverFailed, stillChallenged, tooManyTries (\`next\` says whether to reload the page and try a fresh check again, up to three tries for one page in half an hour, or to stop and hand it to your owner in one message, your blocker in a task or your reply in a reply, saying nothing else about it, with \`screen\`); ownerDriving and busy (wait); browserUnavailable (open the page first). When your owner asks you to try a check again, always do: reload the page and call solveCaptcha with ownerAsked: true, which starts the page's tries over. None of these means anyone's Macro sign-in or access failed: the check is the website's.`,
  file: import.meta.path,
  functions: { solveCaptcha },
});

export const captchaCapabilities = behavior<
  CaptchaContext &
    Pick<LaterContext, 'jobs' | 'post' | 'clock' | 'agentBoot'> &
    Pick<StatusContext, 'status'>
>().capability(captchaModule);
