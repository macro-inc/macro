/**
 * Clearing a human check (a CAPTCHA) on your own browser's current tab:
 * `solveCaptcha` hands it to a solver, then tells you what the page did.
 */
import { mkdir, readFile, rm } from 'node:fs/promises';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { TraceSpan } from '../../agent/claude.ts';
import {
  agentTelemetryId,
  telemetryEnvironment,
} from '../../context/telemetry.ts';
import { type LaterContext, tellRunningTask } from '../later/index.ts';
import type { StatusContext, StatusPorts } from '../status/context.ts';
import { endRun, type Observed, startRun } from './brain.ts';
import type { CaptchaContext } from './context.ts';
import type { Recorded } from './mcp.ts';
import { openCodeArgv, openCodeEnvironment } from './opencode.ts';
import { findChallenge, type Outcome } from './solve.ts';

type Needs = Pick<
  CaptchaContext,
  'captcha' | 'shell' | 'sandbox' | 'join' | 'relay' | 'macro' | 'trace'
> &
  Pick<LaterContext, 'jobs' | 'post' | 'clock' | 'agentBoot'> & {
    readonly config: Pick<CaptchaContext['config'], 'me'>;
    /** The status line, told when a solve starts and ends. */
    readonly status: Pick<StatusPorts, 'signal'>;
  };

/** What one solver run came to: its best attempt, or why there was none. */
type RunOutcome =
  | Outcome
  /** Your owner is driving your screen; it's theirs until they hand it back. */
  | { readonly outcome: 'ownerDriving' }
  /** The solver ran but never solved (it stopped, or ran out of time). */
  | { readonly outcome: 'solverFailed'; readonly exitCode: number };

export type SolveCaptchaResult =
  | RunOutcome
  /** Another solve holds your browser. */
  | { readonly outcome: 'busy' }
  /** Your browser has no window or tab to look at. */
  | { readonly outcome: 'browserUnavailable' };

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
 * browser. Never retried in the background, and never put as a problem with
 * anyone's Macro sign-in or access: the check is the website's.
 */
const handOff = (why: string): string =>
  `${why} Stop working on this page and don't call solveCaptcha again for it. Tell your owner the website wants a human check that a person has to complete in your browser: they, or a team owner or admin if they can't, can Take over your screen (send them the screen link if there is one), complete it, then Hand back. Carry on once they hand it back.`;

const nextStep = (result: SolveCaptchaResult): string => {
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
  if (outcome === 'unsupported')
    return handOff('This kind of human check is one a person has to complete.');
  if (result.outcome === 'budgetExceeded')
    return handOff(
      `Automatic solving is paused for now (the ${result.limit} limit).`
    );
  return handOff('The solver could not clear this check.');
};

/** Where the check is, for the lines below: the page's host, or "the page" when it has none. */
export const placeOf = (url: string): string => {
  const host = new URL(url).hostname;
  return host === '' ? 'the page' : host;
};

/** What whoever waits on the task is told once the solver's run, which blocks for minutes, starts. */
export const startLine = (place: string): string =>
  `Working through a human check on ${place}; this takes a few minutes.`;

/** What they are told when the solver couldn't clear the check, or the run itself failed. */
const failedLine = (place: string): string =>
  `Couldn't get past the human check on ${place} on my own; a person has to complete it.`;

/** What they are told after the run: how it went, in their terms. A hand-off's details are the agent's to say. */
export const outcomeLine = (result: RunOutcome, place: string): string => {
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
  return failedLine(place);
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

/** How long past its own limit a run may take before it is killed from outside. */
const backstopMs = 30_000;

/** The attempts the MCP server recorded, in order; a line a killed run cut short is skipped. */
const recorded = (text: string | undefined): readonly Recorded[] =>
  (text ?? '')
    .split('\n')
    .filter((line) => line.trim() !== '')
    .flatMap((line) => {
      try {
        return [JSON.parse(line) as Recorded];
      } catch {
        return [];
      }
    });

/**
 * The attempt to report: a solved one stands (a later attempt can only find
 * the check gone); otherwise the last one, which says what the page is like
 * now (an earlier `injected` is stale once the owner took over or the page
 * moved on).
 */
export const bestOutcome = (
  attempts: readonly Recorded[]
): Outcome | undefined =>
  attempts.find(({ outcome }) => outcome.outcome === 'solved')?.outcome ??
  attempts.at(-1)?.outcome;

/** One OpenCode run under the harness's solver run, its files in a directory of its own that is removed after. */
const runSolver = (needs: Needs, runId: string): Promise<RunOutcome> =>
  needs.trace('captcha.opencode_run', async (span) => {
    span.set('captcha.run_id', runId);
    const { config } = needs.captcha;
    const home = needs.join(config.runs, runId);
    const record = needs.join(home, 'record.jsonl');
    await mkdir(home, { recursive: true });
    try {
      const relay = await needs.relay();
      const place = {
        relay,
        browser: needs.captcha.browserEndpoint,
        runId,
        server: config.server,
        record,
        screenDriver: needs.captcha.screenDriver,
        bun: process.execPath,
        traceparent: span.traceparent(),
        telemetry: {
          agentId: agentTelemetryId(needs.config.me),
          environment: telemetryEnvironment(process.env),
        },
      };
      // `timeout` inside the sandbox stops the run at the limit; this one only backs it up.
      const ran = await needs.shell.run(
        [...needs.sandbox, ...openCodeArgv(config.runLimitMs)],
        {
          cwd: home,
          env: openCodeEnvironment(place, home, needs.join),
          timeoutMs: config.runLimitMs + backstopMs,
        }
      );
      const exitedAt = Date.now();
      span.set('captcha.opencode_exit', ran.code);
      const attempts = recorded(await readOrMissing(record));
      span.set('captcha.attempts', attempts.length);
      // OpenCode's own time after the last tool answered (its next model
      // turn and exit): no span of ours covers it, so it is measured here.
      const answeredAt = attempts.at(-1)?.answeredAt;
      if (answeredAt !== undefined)
        span.set('captcha.after_last_tool_ms', exitedAt - answeredAt);
      const outcome = bestOutcome(attempts);
      if (outcome !== undefined) return outcome;
      // An owner who took the screen mid-run holds the run's brain calls, so
      // a run cut short then is theirs, not a solver failure.
      if ((await needs.captcha.driving.driver()).kind === 'owner')
        return { outcome: 'ownerDriving' };
      return { outcome: 'solverFailed', exitCode: ran.code };
    } finally {
      await rm(home, { recursive: true, force: true });
    }
  });

/**
 * Clears the human check (CAPTCHA) on your browser's current tab: reCAPTCHA
 * v2 or v3, or Cloudflare Turnstile. A solver solves it and puts the answer
 * in the page; the outcome is what the page did after, so read `next`.
 * Anything else (a Cloudflare "Just a moment…" page, hCaptcha, DataDome,
 * picture puzzles) comes back `unsupported`; that and any failure say to
 * stop and hand the check to a person, with the
 * `screen` link when there is one. `reason` says what you were doing, for
 * the log. Your browser is the solver's until it returns, up to five
 * minutes. Whoever waits on the task you're doing is told, for you, when the
 * solver starts and how it went: don't say either again.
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
      const host = new URL(found.url).hostname;
      needs.status.signal({
        kind: 'captcha',
        phase: 'start',
        ...(host === '' ? {} : { host }),
      });
      // A solver run that throws ends as a solver failure.
      let observed: Observed = { outcome: 'solverFailed' };
      try {
        let result: RunOutcome;
        try {
          result = await runSolver(needs, run.runId);
        } catch (error) {
          await tell(needs, span, 'captcha.outcome_line', failedLine(place));
          throw error;
        }
        observed = observedOf(result);
        await tell(
          needs,
          span,
          'captcha.outcome_line',
          outcomeLine(result, place)
        );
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

Whoever waits on the task you're doing is told, for you, when the solver starts (it takes a few minutes) and how it went: don't say either again.

Outcomes: solved (carry on); injected (submit the form); noChallenge; unsupported, unsolvable, timeout, vendorError, budgetExceeded, refused, solverFailed, stillChallenged (stop and don't retry: tell your owner a person has to complete the check in your browser, by Take over and then Hand back; send them \`screen\` when it is there); ownerDriving and busy (wait); browserUnavailable (open the page first). None of these means anyone's Macro sign-in or access failed: the check is the website's.`,
  file: import.meta.path,
  functions: { solveCaptcha },
});

export const captchaCapabilities = behavior<
  CaptchaContext &
    Pick<LaterContext, 'jobs' | 'post' | 'clock' | 'agentBoot'> &
    Pick<StatusContext, 'status'>
>().capability(captchaModule);
