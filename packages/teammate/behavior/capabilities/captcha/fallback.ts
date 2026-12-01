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
import type { ModelChoice } from '../../agent/pi/models.ts';
import { modelName } from '../../agent/pi/models.ts';
import type { TraceSpan } from '../../agent/trace.ts';
import type { SideRun, SideRunEnd } from '../../context/side.ts';
import { type RecognizeTask, requestRecognize, requestSolve } from './brain.ts';
import { clickOn, dragFrom, screenshotOf, snapshot } from './controls.ts';
import { type Detection, detect, solvePageUrl } from './detect.ts';
import type { HandOffWhy, RunOutcome } from './index.ts';
import { injectToken, type Page, readFacts, settle } from './page.ts';
import { contextDestroyed, type SolveNeeds } from './solve.ts';

export type FallbackConfig = {
  /** The model the run is on: a small, fast one by default. */
  readonly model: ModelChoice;
  /** Most wall time, tools included. */
  readonly timeoutMs: number;
  /** Most model calls. */
  readonly maxTurns: number;
};

/**
 * Hands one subgoal (e.g. "select the tiles with a boat, then Verify") to
 * the fast browser loop (`runSubgoal` in `browser/fast/loop.ts`). Not wired
 * yet: the fallback offers it as a tool only when it is given.
 */
export type Clicker = (subgoal: {
  readonly goal: string;
  readonly signal: AbortSignal;
}) => Promise<{ readonly outcome: 'done' | 'failed' }>;

export type FallbackPorts = {
  readonly run: SideRun;
  readonly clicker?: Clicker;
};

export type FallbackNeeds = Pick<
  SolveNeeds,
  'withPage' | 'relay' | 'fetch' | 'trace' | 'ownerDriving'
> &
  FallbackPorts & { readonly config: FallbackConfig };

/** The plain outcomes the fallback takes over from. */
export type Trigger = 'stillChallenged' | 'injected' | 'unsupported';

/**
 * Whether the plain solve ended where the fallback may help: the token is
 * in but the page didn't react, the check is still shown, or it is a
 * picture or slider puzzle. Never when the owner drives, a budget or a
 * refusal stopped it, the vendor failed, or there's nothing left to clear.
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
      { outcome: 'unsupported' },
      { outcome: 'solved' },
      { outcome: 'noChallenge' },
      { outcome: 'ownerDriving' },
      { outcome: 'pageChanged' },
      { outcome: 'unsolvable' },
      { outcome: 'timeout' },
      { outcome: 'budgetExceeded' },
      { outcome: 'vendorError' },
      { outcome: 'refused' },
      { outcome: 'solverFailed' },
      () => undefined
    )
    .exhaustive();

const system = (maxTurns: number) =>
  `You clear one human check on a web page, using only the tools given. snapshot lists the page's controls by ref, with a role and a short label; screenshot(ref) shows you one. click(ref) and drag(ref, dx, dy) act on one. recognize(ref, kind) has a solver read a picture: for a grid of tiles, send the puzzle's ref with kind recaptchaTiles, its question and its grid; the tiles it answers count row-major from 0, as the snapshot's tile numbers do. When the tools include them, solveToken gets a fresh token for the page's widget (once) and inject puts it in and runs the widget's callback. Call done when you think the check is cleared or you can do no more: the page is checked after, whatever you say. You have at most ${maxTurns} turns, so act in few steps, several tool calls per turn where you can. Only clear the check: never type into the page, never open links, never do anything else on it.`;

const prompt = (trigger: Trigger): string =>
  match(trigger)
    .with(
      'injected',
      () =>
        "A solved token is already in the page's check, but the page didn't react. Find what the page wants to accept it, such as a Verify or Continue button by the check, and do it."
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

const ref = z.string().regex(/^f\d+-\d+$/);

/** What the page shows now, after giving a click's navigation a moment to start. */
const lookAgain = async (page: Page): Promise<Detection> => {
  await settle(page, page.url(), 1_500);
  try {
    return detect(await readFacts(page));
  } catch (error) {
    if (!contextDestroyed(error)) throw error;
    await settle(page, page.url());
    return detect(await readFacts(page));
  }
};

/** Why a fallback that didn't clear the check hands it over. */
const whyFailed = (
  trigger: Trigger,
  end: SideRunEnd,
  buttons: number
): HandOffWhy =>
  end === 'timeout'
    ? 'fallbackOutOfTime'
    : trigger === 'unsupported'
      ? 'imageChallenge'
      : trigger === 'injected' && buttons === 0
        ? 'verifyButtonMissing'
        : 'fallbackGaveUp';

/**
 * Runs the fallback on the current tab after `plain` ended with `trigger`,
 * inside the harness's run `runId`, until `deadline` aborts at the latest.
 */
export const runFallback = (
  needs: FallbackNeeds,
  {
    runId,
    plain,
    trigger,
    deadline,
  }: {
    readonly runId: string;
    readonly plain: RunOutcome;
    readonly trigger: Trigger;
    readonly deadline: AbortSignal;
  }
): Promise<RunOutcome> =>
  needs.trace('captcha.fallback', async (span) => {
    const started = performance.now();
    span.set('captcha.fallback.trigger', trigger);
    span.set('captcha.fallback.model', modelName(needs.config.model));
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
      await needs.withPage((page) =>
        drive(needs, span, page, { runId, plain, trigger, deadline })
      )
    );
  });

const drive = async (
  needs: FallbackNeeds,
  span: TraceSpan,
  page: Page,
  {
    runId,
    plain,
    trigger,
    deadline,
  }: {
    readonly runId: string;
    readonly plain: RunOutcome;
    readonly trigger: Trigger;
    readonly deadline: AbortSignal;
  }
): Promise<RunOutcome> => {
  const startPage = solvePageUrl(page.url());
  const first = detect(await readFacts(page));
  // Gone already (the page took the token late): nothing for a model to do.
  if (first.kind === 'none')
    return { outcome: 'solved', evidence: 'challengeGone' };

  const stopped = new AbortController();
  const signal = AbortSignal.any([deadline, stopped.signal]);
  const relay = {
    relay: needs.relay,
    fetch: (request: Request) => needs.fetch(new Request(request, { signal })),
  };
  const used = new Map<string, number>();
  let ownerTookOver = false;
  let saidDone = false;
  let buttons = 0;
  let solvedToken: string | undefined;
  let tokensAsked = 0;
  const parent = span.traceparent();

  const tool = <Shape extends z.ZodRawShape>(
    name: string,
    description: string,
    shape: Shape,
    act: (
      input: z.infer<z.ZodObject<Shape>>,
      call: TraceSpan
    ) => Promise<ToolAnswer>
  ): ToolDefinition => {
    const schema = z.object(shape);
    return defineTool({
      name,
      label: name,
      description,
      parameters: Type.Unsafe<z.infer<typeof schema>>(z.toJSONSchema(schema)),
      executionMode: 'sequential',
      execute: (_toolCallId, input) =>
        needs.trace(
          'captcha.fallback.tool',
          async (call) => {
            call.set('captcha.fallback.tool', name);
            used.set(name, (used.get(name) ?? 0) + 1);
            const answer = await (async (): Promise<ToolAnswer> => {
              // The owner's take-over beats every action: stop at once.
              if (await needs.ownerDriving()) {
                ownerTookOver = true;
                stopped.abort();
                return said('ownerDriving', 'The owner took over: stop.');
              }
              const parsed = schema.safeParse(input);
              if (!parsed.success)
                return said('error', `Invalid input: ${parsed.error.message}`);
              try {
                return await act(parsed.data, call);
              } catch (error) {
                if (contextDestroyed(error))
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
      async () => {
        const seen = await snapshot(page);
        buttons = Math.max(
          buttons,
          seen.controls.filter(({ role }) => role === 'button').length
        );
        return said('ok', seen);
      }
    ),
    tool(
      'screenshot',
      'A picture of one control, by ref.',
      { ref },
      async (input) => {
        const image = await screenshotOf(page, input.ref);
        return image === undefined
          ? said('missing', 'No control has that ref now: snapshot again.')
          : {
              outcome: 'ok',
              content: [{ type: 'image', data: image, mimeType: 'image/png' }],
            };
      }
    ),
    tool('click', 'Clicks one control, by ref.', { ref }, async (input) =>
      (await clickOn(page, input.ref))
        ? said('ok', 'Clicked.')
        : said('missing', 'No control has that ref now: snapshot again.')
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
        (await dragFrom(page, input.ref, input.dx, input.dy))
          ? said('ok', 'Dragged.')
          : said('missing', 'No control has that ref now: snapshot again.')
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
      async (input, call) => {
        const pageUrl = solvePageUrl(page.url());
        const image = await screenshotOf(page, input.ref);
        if (pageUrl === undefined || image === undefined)
          return said(
            'missing',
            'No control has that ref now: snapshot again.'
          );
        const background =
          input.backgroundRef === undefined
            ? undefined
            : await screenshotOf(page, input.backgroundRef);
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
        const result = await requestRecognize(relay, {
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
            async (_input, call) => {
              if (tokensAsked > 0)
                return said('refused', 'A fresh token was already asked for.');
              tokensAsked += 1;
              const now = detect(await readFacts(page));
              const pageUrl = solvePageUrl(page.url());
              if (now.kind !== 'supported' || pageUrl === undefined)
                return said('missing', 'No token widget on the page now.');
              const traceparent = call.traceparent();
              const result = await requestSolve(relay, {
                runId,
                solveId: crypto.randomUUID(),
                pageUrl,
                challenge: now.challenge,
                ...(traceparent === undefined ? {} : { traceparent }),
              });
              call.set('captcha.outcome', result.outcome);
              if (result.outcome !== 'solved')
                return said('refused', { outcome: result.outcome });
              solvedToken = result.token;
              return said('ok', 'A token is ready: call inject.');
            }
          ),
          tool(
            'inject',
            "Puts the fresh token in the widget's field and runs the widget's callback.",
            {},
            async () => {
              const now = detect(await readFacts(page));
              if (solvedToken === undefined)
                return said('missing', 'No fresh token: call solveToken.');
              if (now.kind !== 'supported')
                return said('missing', 'No token widget on the page now.');
              const injected = await injectToken(page, {
                challenge: now.challenge,
                token: solvedToken,
                ...(now.callback === undefined
                  ? {}
                  : { callback: now.callback }),
              });
              // A token is single-use.
              solvedToken = undefined;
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
            async (input) => {
              const clicker = needs.clicker;
              if (clicker === undefined) return said('missing', 'No clicker.');
              const result = await clicker({ goal: input.goal, signal });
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
    model: needs.config.model,
    tools,
    timeoutMs: needs.config.timeoutMs,
    maxTurns: needs.config.maxTurns,
    purpose: 'captcha.fallback',
    signal,
    ...(parent === undefined ? {} : { traceparent: parent }),
  });
  span.set('captcha.fallback.turns', ran.turns);
  span.set('captcha.fallback.cost_usd', ran.costUsd);
  span.set('captcha.fallback.end', ran.end);
  span.set('captcha.fallback.said_done', saidDone);
  for (const [name, count] of used)
    span.set(`captcha.fallback.tools.${name}`, count);

  if (ownerTookOver || (await needs.ownerDriving()))
    return { outcome: 'ownerDriving' };
  const after = await lookAgain(page);
  if (after.kind === 'none')
    return {
      outcome: 'solved',
      evidence:
        solvePageUrl(page.url()) === startPage ? 'challengeGone' : 'navigated',
    };
  const why = whyFailed(
    trigger,
    deadline.aborted ? 'timeout' : ran.end,
    buttons
  );
  if (why === 'fallbackOutOfTime') return { outcome: 'timeout', why };
  return plain.outcome === 'unsupported'
    ? { ...plain, why }
    : { outcome: 'stillChallenged', why };
};
