/**
 * Clearing a human check (a CAPTCHA) on your own browser's current tab:
 * `solveCaptcha` hands it to a solver, then tells you what the page did.
 */
import { mkdir, readFile, rm } from 'node:fs/promises';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import {
  agentTelemetryId,
  telemetryEnvironment,
} from '../../context/telemetry.ts';
import { spans as computerSpans } from '../computer/config.ts';
import { tellRunning } from '../computer/notify.ts';
import type { SteerPorts } from '../steer/context.ts';
import { endRun, startRun } from './brain.ts';
import type { CaptchaContext } from './context.ts';
import type { Recorded } from './mcp.ts';
import { openCodeArgv, openCodeEnvironment } from './opencode.ts';
import { findChallenge, type Outcome } from './solve.ts';

type Needs = Pick<
  CaptchaContext,
  'captcha' | 'shell' | 'sandbox' | 'join' | 'relay' | 'macro' | 'trace'
> & {
  readonly config: Pick<CaptchaContext['config'], 'me'>;
  /** The other runs working now, told while the solver has the browser. */
  readonly steer: Pick<SteerPorts, 'running' | 'notes' | 'wakeId'>;
  readonly clock: { readonly now: () => Temporal.Instant };
};

/** Tells every other run working now that the solver took or gave back the browser; never fails a solve. */
const tellOthers = (
  needs: Needs,
  event:
    | { readonly name: 'computer.solver.started'; readonly solveId: string }
    | {
        readonly name: 'computer.solver.ended';
        readonly solveId: string;
        readonly outcome: string;
      }
): Promise<void> =>
  needs
    .trace(computerSpans.solver, async (span) => {
      span.set('agent.computer.event', event.name);
      const except = needs.steer.wakeId();
      const traceparent = span.traceparent();
      const { told, failed } = await tellRunning(
        needs.steer,
        { ...event, at: needs.clock.now().toString() },
        {
          ...(except === undefined ? {} : { except }),
          ...(traceparent === undefined ? {} : { traceparent }),
        }
      );
      span.set('agent.computer.told', told);
      if (failed > 0) span.set('agent.computer.not_told', failed);
    })
    .catch(() => undefined);

export type SolveCaptchaResult =
  | Outcome
  /** Your owner is driving your screen; it's theirs until they hand it back. */
  | { readonly outcome: 'ownerDriving' }
  /** Another solve holds your browser. */
  | { readonly outcome: 'busy' }
  /** The solver ran but never solved (it stopped, or ran out of time). */
  | { readonly outcome: 'solverFailed'; readonly exitCode: number }
  /** Your browser has no window or tab to look at. */
  | { readonly outcome: 'browserUnavailable' };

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
const runSolver = (needs: Needs, runId: string): Promise<SolveCaptchaResult> =>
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
      span.set('captcha.opencode_exit', ran.code);
      const attempts = recorded(await readOrMissing(record));
      span.set('captcha.attempts', attempts.length);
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
 * minutes.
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
    await tellOthers(needs, {
      name: 'computer.solver.started',
      solveId: leaseId,
    });
    let outcome = 'failed';
    try {
      // The harness admits the run (one at a time, per-agent caps) and binds every model call and solve to it.
      const run = await needs.trace('captcha.start_run', async () =>
        startRun({ relay: await needs.relay(), fetch: needs.captcha.fetch })
      );
      if (run.outcome !== 'started') {
        outcome = run.outcome;
        return await answer(run);
      }
      try {
        const solved = await answer(await runSolver(needs, run.runId));
        outcome = solved.outcome;
        return solved;
      } finally {
        // A failure to end it only delays the next run until the run expires.
        await needs.trace('captcha.end_run', async () =>
          endRun(
            { relay: await needs.relay(), fetch: needs.captcha.fetch },
            run.runId
          )
        );
      }
    } finally {
      await needs.captcha.driving.release(leaseId);
      await tellOthers(needs, {
        name: 'computer.solver.ended',
        solveId: leaseId,
        outcome,
      });
    }
  });

export const captchaModule = module({
  name: 'captcha',
  summary:
    'Clear a human check (CAPTCHA) on your browser’s current tab, or learn it is one for your owner.',
  docs: `When a page in your browser shows a human check ("I'm not a robot", a Cloudflare Turnstile box), call solveCaptcha with what you were doing. Read its \`next\` and do that. Never click, solve or script a check yourself, and never work around one another way (another browser, a different user agent, a proxy).

Use it only for what your owner asked of you. Never to make accounts in bulk, buy tickets automatically, or collect data that isn't public.

Outcomes: solved (carry on); injected (submit the form); noChallenge; unsupported, unsolvable, timeout, vendorError, budgetExceeded, refused, solverFailed, stillChallenged (stop and don't retry: tell your owner a person has to complete the check in your browser, by Take over and then Hand back; send them \`screen\` when it is there); ownerDriving and busy (wait); browserUnavailable (open the page first). None of these means anyone's Macro sign-in or access failed: the check is the website's.`,
  file: import.meta.path,
  functions: { solveCaptcha },
});

export const captchaCapabilities = behavior<
  CaptchaContext & { readonly steer: SteerPorts }
>().capability(captchaModule);
