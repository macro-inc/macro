/**
 * Clearing a human check (a CAPTCHA) on your own browser's current tab:
 * `solveCaptcha` hands it to a solver, then tells you what the page did.
 */
import { readFile } from 'node:fs/promises';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { TraceSpan } from '../../agent/trace.ts';
import {
  agentTelemetryId,
  telemetryEnvironment,
} from '../../context/telemetry.ts';
import { fill } from '../../prompt/fill.ts';
import { type LaterContext, tellRunningTask } from '../later/index.ts';
import type { StatusContext, StatusPorts } from '../status/context.ts';
import { endRun, type Observed, startRun } from './brain.ts';
import type { CaptchaContext } from './context.ts';
import handOffText from './hand-off.md' with { type: 'text' };
import { withTargetPage } from './page.ts';
import { findChallenge, type Outcome, solveOnPage } from './solve.ts';
import whyNotCleared from './why-not-cleared.md' with { type: 'text' };
import whyPaused from './why-paused.md' with { type: 'text' };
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
 * page says reaches the agent this way.
 */
export type HandOffWhy = 'unsupported' | 'notCleared';

const whyText: Readonly<Record<HandOffWhy, string>> = {
  unsupported: whyUnsupported,
  notCleared: whyNotCleared,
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
  | { readonly outcome: 'browserUnavailable' };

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

/**
 * When nothing more can be done here: a person completes the check in this
 * browser, asked in one message (the agent's blocker or reply) with the
 * screen link. Never retried in the background, and never put as a problem
 * with anyone's Macro sign-in or access: the check is the website's.
 */
const handOff = (result: HandOffOutcome): string => {
  const why =
    result.why !== undefined
      ? fill(whyText[result.why])
      : result.outcome === 'budgetExceeded'
        ? fill(whyPaused, { limit: result.limit })
        : fill(
            whyText[
              result.outcome === 'unsupported' ? 'unsupported' : 'notCleared'
            ]
          );
  return fill(handOffText, { why });
};

/** What `solveCaptcha` tells the agent to do next, for each outcome. */
export const nextStep = (result: SolveCaptchaResult): string => {
  const outcome = result.outcome;
  if (outcome === 'solved') return 'Cleared. Carry on with the page.';
  if (outcome === 'injected')
    return "The token is in the form, but the page hasn't reacted: submit the form, then check the page.";
  if (outcome === 'noChallenge') return 'No human check on this tab.';
  if (outcome === 'ownerDriving')
    return 'Your owner is driving your screen. Do not reach it another way (desktop tools included) until they hand it back, then look before acting.';
  if (outcome === 'busy') return 'Another solve is running. Wait for it.';
  if (outcome === 'browserUnavailable')
    return 'Your browser has no window or tab open: open the page in it, then try again.';
  if (outcome === 'pageChanged')
    return 'The tab moved on during the solve. Look at the page and try again if the check is still there.';
  return handOff(result);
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
 * What clears a check inside the harness's run `runId`. Plain code is the
 * only one: a fallback for pages it can't read (a model driving the page)
 * would be another, with the same run and the same outcomes.
 */
export type Solver = (runId: string) => Promise<RunOutcome>;

/**
 * Solves on the current tab, up to {@link mostAttempts} times: find the
 * widget, have the harness solve it, put the token in and run the widget's
 * callback, look again. Every harness call carries `deadline`.
 */
export const plainSolver =
  (needs: Needs, span: TraceSpan, deadline: AbortSignal): Solver =>
  async (runId) => {
    const relay = await needs.relay();
    const { captcha } = needs;
    const attempt = () =>
      solveOnPage(
        {
          withPage: captcha.withPage,
          withTarget: (targetId, use) =>
            withTargetPage(captcha.browserEndpoint, targetId, use),
          relay,
          fetch: (request) =>
            captcha.fetch(new Request(request, { signal: deadline })),
          trace: needs.trace,
          ownerDriving: async () =>
            (await captcha.driving.driver()).kind === 'owner',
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
 * Runs `solver` until `deadline` aborts, then answers `timeout` without
 * waiting for it: its harness calls carry the same signal, so they stop too.
 */
const withDeadline =
  (solver: Solver, deadline: AbortSignal): Solver =>
  (runId) =>
    Promise.race([
      solver(runId),
      new Promise<RunOutcome>((resolve) => {
        const timedOut = () => resolve({ outcome: 'timeout' });
        if (deadline.aborted) timedOut();
        else deadline.addEventListener('abort', timedOut, { once: true });
      }),
    ]);

/**
 * Clears the human check (CAPTCHA) on your browser's current tab: reCAPTCHA
 * v2 or v3, or Cloudflare Turnstile. A solver solves it and puts the answer
 * in the page; the outcome is what the page did after, so read `next`.
 * Anything else (a Cloudflare "Just a moment…" page, hCaptcha, DataDome,
 * picture puzzles) comes back `unsupported`; that and any failure say to
 * stop and hand the check to a person, with the
 * `screen` link when there is one. `reason` says what you were doing, for
 * the log. Your browser is the solver's until it returns, at most five
 * minutes (`CaptchaConfig.deadlineMs`). Whoever waits on the task you're doing is told, for you, when the
 * solver starts and, unless it goes to a person, how it went: don't say
 * either again.
 */
export const solveCaptcha = (
  needs: Needs,
  { reason }: { readonly reason: string }
): Promise<Answer> =>
  needs.trace('captcha.solve_captcha', async (span) => {
    span.set('captcha.reason_length', reason.length);
    const answer = async (result: SolveCaptchaResult): Promise<Answer> => {
      span.set('captcha.outcome', result.outcome);
      const next = nextStep(result);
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
    let found: Awaited<ReturnType<typeof findChallenge>>;
    try {
      found = await needs.trace('captcha.find', () =>
        needs.captcha.withPage(findChallenge)
      );
    } catch {
      return answer({ outcome: 'browserUnavailable' });
    }
    if (!('challenge' in found)) return answer(found);
    span.set('captcha.kind', found.challenge.kind);

    const leaseId = crypto.randomUUID();
    if (!(await needs.captcha.driving.acquire(leaseId)))
      return answer({ outcome: 'busy' });
    try {
      const place = placeOf(found.url);
      // The harness admits the run (one at a time, per-agent caps) and binds every model call and solve to it.
      const run = await needs.trace('captcha.start_run', async () =>
        startRun({ relay: await needs.relay(), fetch: needs.captcha.fetch })
      );
      // A refused start answers at once: nobody waited, so nothing is said.
      if (run.outcome !== 'started') return await answer(run);

      // The run blocks for minutes: whoever waits on the task hears so first,
      // and how it went after, from here rather than the agent, whose own
      // milestone so soon after would be held back as too frequent.
      await tell(needs, span, 'captcha.start_line', startLine(place));
      span.set('captcha.run_id', run.runId);
      const host = new URL(found.url).hostname;
      needs.status.signal({
        kind: 'captcha',
        phase: 'start',
        ...(host === '' ? {} : { host }),
      });
      let observed: Observed = { outcome: 'solverFailed' };
      try {
        const deadline = AbortSignal.timeout(needs.captcha.config.deadlineMs);
        let result: RunOutcome;
        try {
          result = await withDeadline(
            plainSolver(needs, span, deadline),
            deadline
          )(run.runId);
        } catch {
          // A solver that throws ends as a failure, unless the owner took
          // the screen meanwhile: then it is theirs.
          span.fail?.('solver_threw');
          result =
            (await needs.captcha.driving.driver()).kind === 'owner'
              ? { outcome: 'ownerDriving' }
              : { outcome: 'solverFailed' };
        }
        observed = observedOf(result);
        const line = outcomeLine(result, place);
        if (line === undefined) span.set('captcha.outcome_line', 'handOff');
        else await tell(needs, span, 'captcha.outcome_line', line);
        return await answer(result);
      } finally {
        needs.status.signal({ kind: 'captcha', phase: 'end' });
        // A failure to end it only delays the next run until the run expires.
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
  docs: `When a page in your browser shows a human check ("I'm not a robot", a Cloudflare Turnstile box), call solveCaptcha with what you were doing. Read its \`next\` and do that. Never click, solve or script a check yourself, and never work around one another way (another browser, a different user agent, a proxy).

Use it only for what your owner asked of you. Never to make accounts in bulk, buy tickets automatically, or collect data that isn't public.

Whoever waits on the task you're doing is told, for you, when the solver starts (it can take a minute or two) and, unless the check goes to a person, how it went: don't say either again.

Outcomes: solved (carry on); injected (submit the form); noChallenge; unsupported, unsolvable, timeout, vendorError, budgetExceeded, refused, solverFailed, stillChallenged (stop and don't retry: hand it to your owner in one message, your blocker in a task or your reply in a reply, and say nothing else about it; \`next\` says what goes in it, with \`screen\`); ownerDriving and busy (wait); browserUnavailable (open the page first). None of these means anyone's Macro sign-in or access failed: the check is the website's.`,
  file: import.meta.path,
  functions: { solveCaptcha },
});

export const captchaCapabilities = behavior<
  CaptchaContext &
    Pick<LaterContext, 'jobs' | 'post' | 'clock' | 'agentBoot'> &
    Pick<StatusContext, 'status'>
>().capability(captchaModule);
