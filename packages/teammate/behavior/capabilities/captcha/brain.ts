/**
 * The harness's CAPTCHA route (`POST /brain/captcha/solve`), reached
 * through the agent's relay, which swaps the relay's capability for the
 * agent's key. The CapSolver key never leaves the harness; this side sends
 * only the challenge's parameters and the page's origin and path.
 */
import { z } from 'zod';
import type { Challenge } from './detect.ts';
import type { Evidence } from './solve.ts';

/** The relay's path to the route. */
export const solveRoute = 'brain/captcha/solve';
/** The relay's path to the route that starts a solver run. */
export const runsRoute = 'brain/captcha/runs';
/**
 * The header every model call and solve of a run carries: the harness
 * accepts them only for a live run of the calling agent.
 */
export const runHeader = 'x-macro-solver-run';

const vendorErrorKinds = [
  'rateLimited',
  'outOfBalance',
  'unavailable',
  'keyBlocked',
  'invalidTask',
  'unsupported',
] as const;

const solveResult = z.discriminatedUnion('outcome', [
  z.object({
    outcome: z.literal('solved'),
    token: z.string().min(1),
    userAgent: z.string().nullable(),
    taskId: z.string(),
  }),
  z.object({ outcome: z.literal('unsolvable') }),
  z.object({ outcome: z.literal('timeout') }),
  z.object({
    outcome: z.literal('budgetExceeded'),
    limit: z.enum(['concurrent', 'hourly', 'daily']),
  }),
  z.object({
    outcome: z.literal('vendorError'),
    kind: z.enum(vendorErrorKinds),
  }),
]);

/** What the harness decided about one solve. */
export type SolveResult = z.infer<typeof solveResult>;

/** A refusal before anything reached CapSolver: the relay or the harness said no. */
export type Refused = {
  readonly outcome: 'refused';
  /** HTTP status: 401/403 not allowed, 409 solve id taken, 5xx unreachable or held. */
  readonly status: number;
};

const runResult = z.discriminatedUnion('outcome', [
  z.object({
    outcome: z.literal('started'),
    runId: z.string().uuid(),
    expiresAt: z.string(),
    modelCalls: z.number().int(),
    solves: z.number().int(),
    /** How many recognitions the run allows; the harness's own count. */
    recognitions: z.number().int().optional(),
  }),
  z.object({
    outcome: z.literal('budgetExceeded'),
    limit: z.enum(['concurrent', 'hourly', 'daily']),
  }),
]);

/** What the harness decided about starting a run: its id and allowance, or why not. */
export type RunResult = z.infer<typeof runResult>;

type Relay = {
  readonly relay: { readonly url: string; readonly token: string };
  readonly fetch: (request: Request) => Promise<Response>;
};

/** POSTs `body` to a relay route and parses the answer with `schema`; a refusal is a value, never a throw. */
const post = async <Value>(
  { relay, fetch: send }: Relay,
  route: string,
  headers: Readonly<Record<string, string>>,
  body: unknown,
  schema: z.ZodType<Value>
): Promise<Value | Refused> => {
  let response: Response;
  try {
    response = await send(
      new Request(`${relay.url.replace(/\/+$/, '')}/${route}`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${relay.token}`,
          'content-type': 'application/json',
          ...headers,
        },
        body: JSON.stringify(body),
      })
    );
  } catch {
    // The relay or the harness unreachable.
    return { outcome: 'refused', status: 502 };
  }
  if (!response.ok) return { outcome: 'refused', status: response.status };
  let parsed: unknown;
  try {
    parsed = await response.json();
  } catch {
    return { outcome: 'refused', status: 502 };
  }
  const result = schema.safeParse(parsed);
  return result.success ? result.data : { outcome: 'refused', status: 502 };
};

const runEnded = z.object({ outcome: z.literal('ended') });

/**
 * What the agent saw the page do after the run, kept on the harness's run:
 * the kind of the outcome it reports, and for `solved` how the page showed
 * it. Nothing else of the outcome goes (no status, no vendor kind).
 */
export type Observed =
  | { readonly outcome: 'solved'; readonly evidence: Evidence }
  | { readonly outcome: Exclude<ObservedKind, 'solved'> };

/** Every outcome kind the harness keeps; it refuses any other. */
export type ObservedKind =
  | 'solved'
  | 'injected'
  | 'ownerDriving'
  | 'stillChallenged'
  | 'noChallenge'
  | 'unsupported'
  | 'pageChanged'
  | 'unsolvable'
  | 'timeout'
  | 'budgetExceeded'
  | 'vendorError'
  | 'refused'
  | 'solverFailed';

/**
 * Ends the run, so the agent may start the next one at once (the harness
 * also ends it after its last solve; expiry is the backstop), and says what
 * the page did.
 */
export const endRun = (
  relay: Relay,
  runId: string,
  observed: Observed
): Promise<z.infer<typeof runEnded> | Refused> =>
  post(relay, `${runsRoute}/${runId}/end`, {}, { observed }, runEnded);

/** Starts a solver run for the calling agent: one at a time, with a fixed allowance of model calls and solves. */
export const startRun = (relay: Relay): Promise<RunResult | Refused> =>
  post(relay, runsRoute, {}, {}, runResult);

export type SolveRequest = {
  /** The span the solve runs in, so the harness's span joins the trace. */
  readonly traceparent?: string;
  /** The live run this solve belongs to. */
  readonly runId: string;
  readonly solveId: string;
  readonly pageUrl: string;
  readonly challenge: Challenge;
  /** The browser's user agent: the harness sends it with a solve through the agent's own exit. */
  readonly userAgent?: string;
};

/** The request body the route takes. */
export const solveBody = ({
  solveId,
  pageUrl,
  challenge,
  userAgent,
}: SolveRequest) => ({
  solveId,
  challenge: { ...challenge, pageUrl },
  ...(userAgent === undefined ? {} : { userAgent }),
});

/** Asks the harness to solve one challenge. A refusal is a value, never a throw. */
export const requestSolve = (
  relay: Relay,
  request: SolveRequest
): Promise<SolveResult | Refused> =>
  post(
    relay,
    solveRoute,
    {
      [runHeader]: request.runId,
      ...(request.traceparent === undefined
        ? {}
        : { traceparent: request.traceparent }),
    },
    solveBody(request),
    solveResult
  );

/** The relay's path to the route that reads an image of a check (`POST /brain/captcha/recognize`). */
export const recognizeRoute = 'brain/captcha/recognize';

/** What one recognize asks: an element's screenshot, as base64 PNG, and what to read off it. */
export type RecognizeTask =
  | {
      readonly kind: 'recaptchaTiles';
      readonly image: string;
      readonly question: string;
      readonly grid: '3x3' | '4x4';
    }
  | {
      readonly kind: 'vision';
      /** The vision module the harness runs, e.g. a slider's or a rotation's. */
      readonly module: string;
      readonly image: string;
      readonly imageBackground?: string;
      readonly question?: string;
    }
  | {
      readonly kind: 'imageToText';
      readonly image: string;
      readonly module?: string;
    };

const recognizeResult = z.discriminatedUnion('outcome', [
  z.object({
    outcome: z.literal('recognized'),
    taskId: z.string(),
    answer: z.discriminatedUnion('kind', [
      z.object({
        kind: z.literal('recaptchaTiles'),
        /** Row-major, from 0. */
        tiles: z.array(z.number().int().nonnegative()),
      }),
      z.object({
        kind: z.literal('vision'),
        distance: z.number().optional(),
        angle: z.number().optional(),
        /** Exactly four numbers when present. */
        box: z.array(z.number()).length(4).optional(),
      }),
      z.object({ kind: z.literal('imageToText'), text: z.string() }),
    ]),
  }),
  z.object({ outcome: z.literal('unrecognized') }),
  z.object({
    outcome: z.literal('vendorError'),
    kind: z.enum(vendorErrorKinds),
  }),
  z.object({
    outcome: z.literal('budgetExceeded'),
    limit: z.enum(['concurrent', 'hourly', 'daily']),
  }),
]);

/** What the harness read off an image, or why not. */
export type RecognizeResult = z.infer<typeof recognizeResult>;

export type RecognizeRequest = {
  readonly traceparent?: string;
  readonly runId: string;
  readonly recognizeId: string;
  readonly pageUrl: string;
  readonly task: RecognizeTask;
};

/** Asks the harness to read one image. A refusal is a value, never a throw. */
export const requestRecognize = (
  relay: Relay,
  { traceparent, runId, recognizeId, pageUrl, task }: RecognizeRequest
): Promise<RecognizeResult | Refused> =>
  post(
    relay,
    recognizeRoute,
    {
      [runHeader]: runId,
      ...(traceparent === undefined ? {} : { traceparent }),
    },
    { recognizeId, pageUrl, ...task },
    recognizeResult
  );
