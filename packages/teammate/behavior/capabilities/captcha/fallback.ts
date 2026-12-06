/**
 * The fallback: when the plain solve ends where a short look at the page
 * could still help (the token went in but the page wants a click, or the
 * check is a picture puzzle), a capped model run drives the same tab with a
 * few typed tools, in the same harness run and under the same driver lease.
 * Its words decide nothing: what the page shows after decides the outcome,
 * as it does for the plain solve.
 */
import type { ImageContent, TextContent } from '@earendil-works/pi-ai';
import {
  defineTool,
  type ToolDefinition,
} from '@earendil-works/pi-coding-agent';
import { match, P } from 'ts-pattern';
import { Type } from 'typebox';
import { z } from 'zod';
import type { ModelRole } from '../../agent/roles.ts';
import type { TraceSpan } from '../../agent/trace.ts';
import type { SideRun, SideRunEnd } from '../../context/side.ts';
import { type RecognizeTask, requestRecognize, requestSolve } from './brain.ts';
import {
  type Acted,
  type Controls,
  controlsOf,
  refPattern,
} from './controls.ts';
import { type Detection, detect, solvePageUrl } from './detect.ts';
import type { HandOffWhy, RunOutcome } from './index.ts';
import {
  injectToken,
  type Page,
  readFacts,
  responseFields,
  settle,
  settleMs,
} from './page.ts';
import { navigatedAway } from './isolated.ts';
import type { SolveNeeds } from './solve.ts';

export type FallbackConfig = {
  /** The role whose model the run is on (`agent/roles.ts`): `vision`, as it reads screenshots. */
  readonly role: ModelRole;
  /** Most wall time, tools included. */
  readonly timeoutMs: number;
  /** Most model calls. */
  readonly maxTurns: number;
  /** Most tokens one answer may have, and one request may send: with the turn cap and the model's price, the run's worst case, which the day must have room for. */
  readonly maxOutputTokens: number;
  readonly inputCeilingTokens: number;
};

/**
 * Hands one subgoal (e.g. "select the tiles with a boat, then Verify") to
 * the fast browser loop's `runSubgoal`, which hasn't landed yet. Not wired:
 * the fallback offers it as a tool only when it is given.
 */
export type Clicker = (subgoal: {
  readonly goal: string;
  readonly signal: AbortSignal;
  /** The clicker's only way to click: it clicks a point only when what is there is one of the check's own controls. */
  readonly clickAt: Controls['clickAt'];
}) => Promise<{ readonly outcome: 'done' | 'failed' }>;
// A clicker's own model spend is outside the fallback's budget check.

export type FallbackPorts = {
  readonly run: SideRun;
  readonly clicker?: Clicker;
};

export type FallbackNeeds = Pick<
  SolveNeeds,
  'withTarget' | 'relay' | 'fetch' | 'trace' | 'ownerDriving'
> &
  FallbackPorts & { readonly config: FallbackConfig };

/** The plain outcomes the fallback takes over from. */
export type Trigger =
  | 'stillChallenged'
  | 'injected'
  | 'unsupported'
  | 'tokenFailed';

/**
 * Whether the plain solve ended where the fallback may help: the token is
 * in but the page didn't react, the check is still shown, it is a picture
 * or slider puzzle, or the solver got no token at all (it gave up, timed
 * out, or failed in a way that isn't the key's or the balance's), so the
 * page itself is the way left. Never when the owner drives, a budget or a
 * refusal stopped it, the key is blocked or out of balance (the fallback's
 * readings go through the same vendor), or there's nothing left to clear.
 */
export const fallbackTrigger = (result: RunOutcome): Trigger | undefined =>
  match(result)
    .with({ outcome: 'stillChallenged' }, () => 'stillChallenged' as const)
    .with({ outcome: 'injected' }, () => 'injected' as const)
    .with(
      { outcome: 'unsupported', puzzle: P.string },
      () => 'unsupported' as const
    )
    .with(
      { outcome: 'unsolvable' },
      { outcome: 'timeout' },
      {
        outcome: 'vendorError',
        kind: P.union(
          'unavailable',
          'invalidTask',
          'unsupported',
          'rateLimited'
        ),
      },
      () => 'tokenFailed' as const
    )
    .with(
      { outcome: 'unsupported' },
      { outcome: 'solved' },
      { outcome: 'noChallenge' },
      { outcome: 'ownerDriving' },
      { outcome: 'pageChanged' },
      { outcome: 'budgetExceeded' },
      { outcome: 'vendorError' },
      { outcome: 'refused' },
      { outcome: 'solverFailed' },
      () => undefined
    )
    .exhaustive();

const system = (maxTurns: number) =>
  `You clear one human check on a web page, using only the tools given. snapshot lists the page's controls by ref, with a role and a short label; screenshot(ref) shows you one. click(ref) and drag(ref, dx, dy) act on one. recognize(ref, kind) has a solver read a picture: for a grid of tiles, send the puzzle's ref with kind recaptchaTiles, its question and its grid; the tiles it answers count row-major from 0, as the snapshot's tile numbers do. For a tile grid ("select all images with…"), never pick tiles by eye: recognize the puzzle first, click every tile it answers in one turn, then recognize again if new tiles faded in, and click the verify button only once it answers none; one tile clicked alone is never an answer. When the tools include them, solveToken gets a fresh token for the page's widget (once) and inject puts it in and runs the widget's callback. Call done when you think the check is cleared or you can do no more: the page is checked after, whatever you say. You have at most ${maxTurns} turns, so act in few steps, several tool calls per turn where you can. Only clear the check: never type into the page, never open links, never do anything else on it.`;

const prompt = (trigger: Trigger): string =>
  match(trigger)
    .with(
      'injected',
      () =>
        "A solved token is already in the page's check, but the page didn't react. If the check has its own Verify-type button, press it. Never press the page's own Continue, Confirm, Submit or Next: you get no refs for them, and the agent that called you presses them."
    )
    .with(
      'stillChallenged',
      () =>
        'The check is still shown after a solved token was put in. Look at the page and clear it.'
    )
    .with(
      'unsupported',
      () => 'The check is a picture or slider puzzle. Clear it.'
    )
    .with(
      'tokenFailed',
      () =>
        'The solver couldn\'t get a token for this check. Clear it on the page: tick its "I\'m not a robot" box if it has one, then clear the picture grid it shows, if any.'
    )
    .exhaustive();

type ToolOutcome = 'ok' | 'missing' | 'refused' | 'ownerDriving' | 'error';

type ToolAnswer = {
  readonly outcome: ToolOutcome;
  readonly content: readonly (TextContent | ImageContent)[];
  readonly terminate?: boolean;
};

const said = (outcome: ToolOutcome, value: unknown): ToolAnswer => ({
  outcome,
  content: [
    {
      type: 'text',
      text: typeof value === 'string' ? value : JSON.stringify(value),
    },
  ],
});

const ref = z.string().regex(refPattern);

/** What the model is told an action on a control came to. */
const acted = (outcome: Acted, done: string): ToolAnswer =>
  match(outcome)
    .with('done', () => said('ok', done))
    .with('missing', () =>
      said('missing', 'No control has that ref now: snapshot again.')
    )
    .with('refused', () =>
      said(
        'refused',
        "Refused: that isn't one of the check's own controls where it would land."
      )
    )
    .exhaustive();

const readDetection = async (page: Page): Promise<Detection> => {
  try {
    return detect(await readFacts(page));
  } catch (error) {
    if (!navigatedAway(error)) throw error;
    await settle(page, page.url());
    return detect(await readFacts(page));
  }
};

/**
 * What the page shows now, after giving a click's navigation a moment to
 * start. A check that looks gone is read again a second later: a grid
 * mid-redraw is not a cleared one.
 */
const lookAgain = async (page: Page): Promise<Detection> => {
  await settle(page, page.url(), 1_500);
  const first = await readDetection(page);
  if (first.kind !== 'none') return first;
  await settle(page, page.url(), 1_000);
  return readDetection(page);
};

/** How long after it went in a token is still worth submitting: under the providers' two minutes. */
const tokenFreshMs = 90_000;

/** Whether a token that went in at `since` is still worth submitting at `now` (milliseconds). */
export const tokenStillFresh = (since: number, now: number): boolean =>
  now - since < tokenFreshMs;

/** The same token widget as before: a new one, or another kind, is a new check. */
const sameWidget = (after: Detection, before: Detection): boolean =>
  after.kind === 'supported' &&
  before.kind === 'supported' &&
  after.challenge.kind === before.challenge.kind &&
  after.challenge.siteKey === before.challenge.siteKey;

/** A token widget with nothing to click: reCAPTCHA v3, or an invisible v2. */
const invisible = (detection: Detection): boolean =>
  detection.kind === 'supported' &&
  (detection.challenge.kind === 'recaptchaV3' ||
    (detection.challenge.kind === 'recaptchaV2' &&
      detection.challenge.invisible));

/** Why a fallback that didn't clear the check hands it over. */
const whyFailed = (
  trigger: Trigger,
  end: SideRunEnd | 'deadline',
  buttons: number
): HandOffWhy =>
  match({ trigger, outOfTime: end === 'timeout' || end === 'deadline' })
    .with({ outOfTime: true }, () => 'fallbackOutOfTime' as const)
    .with({ trigger: 'unsupported' }, () => 'imageChallenge' as const)
    .with({ trigger: 'injected' }, () =>
      buttons === 0
        ? ('verifyButtonMissing' as const)
        : ('fallbackGaveUp' as const)
    )
    .with(
      { trigger: P.union('stillChallenged', 'tokenFailed') },
      () => 'fallbackGaveUp' as const
    )
    .exhaustive();

type FallbackRun = {
  readonly runId: string;
  /** The tab the check was found on: the fallback drives it, never whichever tab is newest. */
  readonly targetId: string;
  readonly plain: RunOutcome;
  readonly trigger: Trigger;
  readonly deadline: AbortSignal;
};

/**
 * Runs the fallback on the check's tab after `plain` ended with `trigger`,
 * inside the harness's run `runId`, until `deadline` aborts at the latest.
 * A tab that is gone leaves the plain outcome standing.
 */
export const runFallback = (
  needs: FallbackNeeds,
  run: FallbackRun
): Promise<RunOutcome> =>
  needs.trace('captcha.fallback', async (span) => {
    const started = performance.now();
    span.set('captcha.fallback.trigger', run.trigger);
    span.set('captcha.fallback.role', needs.config.role);
    const finish = (result: RunOutcome): RunOutcome => {
      span.set('captcha.fallback.outcome', result.outcome);
      if (result.why !== undefined)
        span.set('captcha.fallback.why', result.why);
      span.set(
        'captcha.fallback.elapsed_ms',
        Math.round(performance.now() - started)
      );
      return result;
    };
    if (await needs.ownerDriving()) return finish({ outcome: 'ownerDriving' });
    return finish(
      (await needs.withTarget(run.targetId, (page) =>
        drive(needs, span, page, run)
      )) ?? run.plain
    );
  });

const drive = async (
  needs: FallbackNeeds,
  span: TraceSpan,
  page: Page,
  { runId, plain, trigger, deadline }: FallbackRun
): Promise<RunOutcome> => {
  const startPage = solvePageUrl(page.url());
  const first = await readDetection(page);
  // Gone already (the page took the token late): nothing for a model to do.
  if (first.kind === 'none')
    return { outcome: 'solved', evidence: 'challengeGone' };
  // A token in an invisible widget is the normal end: the agent submits the form.
  if (trigger === 'injected' && invisible(first)) return plain;

  const controls = controlsOf(page);
  const stopped = new AbortController();
  const signal = AbortSignal.any([deadline, stopped.signal]);
  /** The relay, bounded by the run and by the tool call's own signal. */
  const relayFor = (toolSignal: AbortSignal | undefined) => {
    const bounded =
      toolSignal === undefined ? signal : AbortSignal.any([signal, toolSignal]);
    return {
      relay: needs.relay,
      fetch: (request: Request) =>
        needs.fetch(new Request(request, { signal: bounded })),
    };
  };
  const used = new Map<string, number>();
  let ownerTookOver = false;
  let saidDone = false;
  /** The fresh token, with the page and widget it was solved for. */
  let fresh:
    | {
        readonly token: string;
        readonly pageUrl: string;
        readonly siteKey: string;
      }
    | undefined;
  let tokensAsked = 0;
  /** Whether the run's own fresh token went into the widget's field. */
  let injectedHere = false;
  // When the token in the field went in: the plain solve's, a settle before this run began.
  let tokenAt = performance.now() - settleMs;
  const parent = span.traceparent();

  const tool = <Shape extends z.ZodRawShape>(
    name: string,
    description: string,
    shape: Shape,
    act: (
      input: z.infer<z.ZodObject<Shape>>,
      call: TraceSpan,
      toolSignal: AbortSignal | undefined
    ) => Promise<ToolAnswer>
  ): ToolDefinition => {
    const schema = z.object(shape);
    return defineTool({
      name,
      label: name,
      description,
      parameters: Type.Unsafe<z.infer<typeof schema>>(z.toJSONSchema(schema)),
      executionMode: 'sequential',
      execute: (_toolCallId, input, toolSignal) =>
        needs.trace(
          'captcha.fallback.tool',
          async (call) => {
            call.set('captcha.fallback.tool', name);
            used.set(name, (used.get(name) ?? 0) + 1);
            const answer = await (async (): Promise<ToolAnswer> => {
              // Past the deadline the tab is no longer the run's to touch.
              if (deadline.aborted)
                return said('refused', 'The run is over: stop.');
              // The owner's take-over beats every action: stop at once.
              if (await needs.ownerDriving()) {
                ownerTookOver = true;
                stopped.abort();
                return {
                  ...said('ownerDriving', 'The owner took over: stop.'),
                  terminate: true,
                };
              }
              const parsed = schema.safeParse(input);
              if (!parsed.success)
                return said('error', `Invalid input: ${parsed.error.message}`);
              try {
                return await act(parsed.data, call, toolSignal);
              } catch (error) {
                if (navigatedAway(error))
                  return said('ok', 'The page navigated.');
                return said('error', 'That action failed on the page.');
              }
            })();
            call.set('captcha.fallback.tool.outcome', answer.outcome);
            if (answer.outcome === 'error') call.fail?.('tool_error');
            return {
              content: [...answer.content],
              details: {},
              ...(answer.outcome === 'ok' ? {} : { isError: true }),
              ...(answer.terminate === true ? { terminate: true } : {}),
            };
          },
          parent
        ),
    });
  };

  const tokenWidget = first.kind === 'supported';
  const tools: ToolDefinition[] = [
    tool(
      'snapshot',
      "Lists the page's frames and controls (puzzle, tile, widget, frame, slider, checkbox, button), each with a ref, a role and a short label.",
      {},
      async () => said('ok', await controls.snapshot())
    ),
    tool(
      'screenshot',
      'A picture of one control, by ref (not of a frame).',
      { ref },
      async (input) => {
        if (controls.roleOf(input.ref) === 'frame')
          return said('refused', 'Not a picture of a frame: pick a control.');
        const image = await controls.screenshot(input.ref);
        return image === undefined
          ? said('missing', 'No control has that ref now: snapshot again.')
          : {
              outcome: 'ok',
              content: [{ type: 'image', data: image, mimeType: 'image/png' }],
            };
      }
    ),
    tool('click', 'Clicks one control, by ref.', { ref }, async (input) =>
      acted(await controls.click(input.ref), 'Clicked.')
    ),
    tool(
      'drag',
      "Drags from a control's centre by dx, dy CSS pixels, as a slider is dragged.",
      {
        ref,
        dx: z.number().int().min(-1_000).max(1_000),
        dy: z.number().int().min(-1_000).max(1_000),
      },
      async (input) =>
        acted(await controls.drag(input.ref, input.dx, input.dy), 'Dragged.')
    ),
    tool(
      'recognize',
      'Has a solver read a picture of one control: recaptchaTiles (a tile grid: question and grid needed), vision (a slider or rotation: module needed, backgroundRef optional), or imageToText.',
      {
        ref,
        kind: z.enum(['recaptchaTiles', 'vision', 'imageToText']),
        question: z.string().max(200).optional(),
        grid: z.enum(['3x3', '4x4']).optional(),
        module: z
          .string()
          .regex(/^[a-z0-9_]{1,40}$/)
          .optional(),
        backgroundRef: ref.optional(),
      },
      async (input, call, toolSignal) => {
        // Only the check's own pictures go to the solver.
        const readable = new Set(['puzzle', 'tile', 'widget', 'slider']);
        const roles = [input.ref, input.backgroundRef].flatMap((one) =>
          one === undefined ? [] : [controls.roleOf(one)]
        );
        if (!roles.every((role) => role !== undefined && readable.has(role)))
          return said(
            'refused',
            'Only a puzzle, tile, widget or slider can be read.'
          );
        const pageUrl = solvePageUrl(page.url());
        const image = await controls.screenshot(input.ref);
        if (pageUrl === undefined || image === undefined)
          return said(
            'missing',
            'No control has that ref now: snapshot again.'
          );
        const background =
          input.backgroundRef === undefined
            ? undefined
            : await controls.screenshot(input.backgroundRef);
        if (input.backgroundRef !== undefined && background === undefined)
          return said(
            'missing',
            'No control has the background ref now: snapshot again.'
          );
        const task = match(input.kind)
          .with('recaptchaTiles', (): RecognizeTask | string =>
            input.question === undefined || input.grid === undefined
              ? 'recaptchaTiles needs the question and the grid.'
              : {
                  kind: 'recaptchaTiles',
                  image,
                  question: input.question,
                  grid: input.grid,
                }
          )
          .with('vision', (): RecognizeTask | string =>
            input.module === undefined
              ? 'vision needs a module.'
              : {
                  kind: 'vision',
                  module: input.module,
                  image,
                  ...(background === undefined
                    ? {}
                    : { imageBackground: background }),
                  ...(input.question === undefined
                    ? {}
                    : { question: input.question }),
                }
          )
          .with(
            'imageToText',
            (): RecognizeTask => ({
              kind: 'imageToText',
              image,
              ...(input.module === undefined ? {} : { module: input.module }),
            })
          )
          .exhaustive();
        if (typeof task === 'string') return said('error', task);
        call.set('captcha.recognize.kind', task.kind);
        const traceparent = call.traceparent();
        const result = await requestRecognize(relayFor(toolSignal), {
          runId,
          recognizeId: crypto.randomUUID(),
          pageUrl,
          task,
          ...(traceparent === undefined ? {} : { traceparent }),
        });
        call.set('captcha.recognize.outcome', result.outcome);
        return result.outcome === 'recognized'
          ? said('ok', result.answer)
          : said('refused', result);
      }
    ),
    ...(tokenWidget
      ? [
          tool(
            'solveToken',
            "Gets a fresh token for the page's widget from the solver. Once per run.",
            {},
            async (_input, call, toolSignal) => {
              if (tokensAsked > 0)
                return said('refused', 'A fresh token was already asked for.');
              tokensAsked += 1;
              const now = await readDetection(page);
              const pageUrl = solvePageUrl(page.url());
              if (now.kind !== 'supported' || pageUrl === undefined)
                return said('missing', 'No token widget on the page now.');
              const traceparent = call.traceparent();
              const result = await requestSolve(relayFor(toolSignal), {
                runId,
                solveId: crypto.randomUUID(),
                pageUrl,
                challenge: now.challenge,
                ...(traceparent === undefined ? {} : { traceparent }),
              });
              call.set('captcha.outcome', result.outcome);
              if (result.outcome !== 'solved')
                return said('refused', { outcome: result.outcome });
              fresh = {
                token: result.token,
                pageUrl,
                siteKey: now.challenge.siteKey,
              };
              return said('ok', 'A token is ready: call inject.');
            }
          ),
          tool(
            'inject',
            "Puts the fresh token in the widget's field and runs the widget's callback.",
            {},
            async () => {
              const now = await readDetection(page);
              if (fresh === undefined)
                return said('missing', 'No fresh token: call solveToken.');
              // The token is for the page and widget it was solved for, not one swapped in since.
              if (
                now.kind !== 'supported' ||
                now.challenge.siteKey !== fresh.siteKey ||
                solvePageUrl(page.url()) !== fresh.pageUrl
              )
                return said(
                  'missing',
                  "The page's widget changed since the token was solved."
                );
              const injected = await injectToken(page, {
                challenge: now.challenge,
                token: fresh.token,
                ...(now.callback === undefined
                  ? {}
                  : { callback: now.callback }),
              });
              // A token is single-use.
              fresh = undefined;
              injectedHere = injected.filled > 0;
              if (injectedHere) tokenAt = performance.now();
              return said('ok', {
                filled: injected.filled,
                callback: injected.callback,
              });
            }
          ),
        ]
      : []),
    ...(needs.clicker === undefined
      ? []
      : [
          tool(
            'clicker',
            'Hands one short subgoal on this page to a fast clicking loop, e.g. "select the tiles with a boat, then Verify".',
            { goal: z.string().min(1).max(200) },
            async (input, _call, toolSignal) => {
              const clicker = needs.clicker;
              if (clicker === undefined) return said('missing', 'No clicker.');
              const result = await clicker({
                goal: input.goal,
                clickAt: controls.clickAt,
                signal:
                  toolSignal === undefined
                    ? signal
                    : AbortSignal.any([signal, toolSignal]),
              });
              return said(result.outcome === 'done' ? 'ok' : 'error', result);
            }
          ),
        ]),
    tool(
      'done',
      'Says you think the check is cleared, or that you can do no more. The page is checked after.',
      {},
      async () => {
        saidDone = true;
        return { ...said('ok', 'Noted.'), terminate: true };
      }
    ),
  ];

  const ran = await needs.run({
    system: system(needs.config.maxTurns),
    prompt: prompt(trigger),
    role: needs.config.role,
    tools,
    timeoutMs: needs.config.timeoutMs,
    maxTurns: needs.config.maxTurns,
    purpose: 'captcha.fallback',
    maxOutputTokens: needs.config.maxOutputTokens,
    inputCeilingTokens: needs.config.inputCeilingTokens,
    signal,
    ...(parent === undefined ? {} : { traceparent: parent }),
  });
  span.set('captcha.fallback.model', ran.model);
  span.set('captcha.fallback.turns', ran.turns);
  span.set('captcha.fallback.cost_usd', ran.costUsd);
  span.set('captcha.fallback.end', ran.end);
  span.set('captcha.fallback.spent', ran.spent);
  span.set('captcha.fallback.said_done', saidDone);
  for (const [name, count] of used)
    span.set(`captcha.fallback.tools.${name}`, count);

  // Past the deadline the caller has answered and let the tab go: don't touch it.
  if (deadline.aborted) return { outcome: 'timeout', why: 'fallbackOutOfTime' };
  // The day couldn't pay for the run: it never started.
  if (ran.end === 'overBudget')
    return { outcome: 'budgetExceeded', limit: 'daily' };
  if (ownerTookOver || (await needs.ownerDriving()))
    return { outcome: 'ownerDriving' };
  const after = await lookAgain(page);
  if (after.kind === 'none')
    return {
      outcome: 'solved',
      evidence:
        solvePageUrl(page.url()) === startPage ? 'challengeGone' : 'navigated',
    };
  // The token is in and the page waits on its own Continue or Submit: that
  // button is the calling agent's to press, knowing what its owner wants.
  if (
    after.kind === 'supported' &&
    (trigger === 'injected' || injectedHere) &&
    // Well inside a token's two-minute life, so the agent's submit still carries a live one.
    tokenStillFresh(tokenAt, performance.now()) &&
    sameWidget(after, first) &&
    solvePageUrl(page.url()) === startPage &&
    (await controls.tokenInField(responseFields[after.challenge.kind])) &&
    (await controls.pageButtonWaits())
  )
    return { outcome: 'injected' };
  // Read by code, not from what the model happened to look at.
  const buttons = (await controls.snapshot()).controls.filter(
    ({ role }) => role === 'button'
  ).length;
  const why = whyFailed(
    trigger,
    deadline.aborted ? 'deadline' : ran.end,
    buttons
  );
  return plain.outcome === 'unsupported'
    ? { ...plain, why }
    : { outcome: 'stillChallenged', why };
};
