/**
 * A flow runs in the agent's own process: its cookie jar is decrypted, and
 * its vault items are used, only there. That process serves the flows area on
 * the relay at `/local/flows/<route>`; a script's process sends `runFlow` and
 * `captureCookieJar` there and gets back only the result.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import { routeName } from './config.ts';
import type { JarCapture, RunInput, RunResult } from './engine.ts';

/** What the agent's process does for a script. */
export type Served = {
  /** `parent` is the script's span, which the run's span joins. */
  readonly run: (input: RunInput, parent?: string) => Promise<RunResult>;
  readonly captureJar: (name: string) => Promise<JarCapture>;
};

const Route = z.enum(['run', 'jar']);
type Route = z.infer<typeof Route>;

const RunInputSchema: z.ZodType<RunInput> = z.object({
  name: z.string(),
  input: z.record(z.string(), z.unknown()).optional(),
  dryRun: z.boolean().optional(),
  version: z.number().int().optional(),
  testing: z.string().optional(),
});

const Outcome = z.enum([
  'ok',
  'dry-run',
  'failed',
  'needs-human',
  'missing-credential',
]);

const RunResultSchema: z.ZodType<RunResult> = z.object({
  runId: z.string(),
  flow: z.string(),
  version: z.number().int(),
  outcome: Outcome,
  output: z.unknown().optional(),
  wouldDo: z.string().optional(),
  errorClass: z.string().optional(),
  errorMessage: z.string().optional(),
  missing: z.array(z.string()).optional(),
  parked: z
    .object({
      at: z.string(),
      reason: z.enum(['repairs-failed', 'human-sign-in']),
      taskId: z.string().optional(),
    })
    .optional(),
  repair: z.object({ failingRunId: z.string(), from: z.number() }).optional(),
});

const JarCaptureSchema: z.ZodType<JarCapture> = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('captured'),
    cookies: z.number(),
    expiresAt: z.string().optional(),
  }),
  z.object({ kind: z.literal('empty') }),
]);

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

/** The agent's side: serves `/local/flows/<route>`. Every input is parsed here, since it comes from another process. */
export const flowsHandler =
  (served: Served) =>
  async (request: Request): Promise<Response> => {
    const route = Route.safeParse(
      new URL(request.url).pathname.split('/').slice(3).join('/')
    );
    if (!route.success)
      return json(404, { ok: false, error: 'no such flows route' });
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'a flows route takes POST' });
    const body: unknown = await request.json().catch(() => undefined);
    const parent = request.headers.get('traceparent') ?? undefined;
    try {
      return await match(route.data)
        .with('run', async () =>
          json(200, {
            ok: true,
            answer: await served.run(RunInputSchema.parse(body), parent),
          })
        )
        .with('jar', async () =>
          json(200, {
            ok: true,
            answer: await served.captureJar(
              z.object({ name: z.string() }).parse(body).name
            ),
          })
        )
        .exhaustive();
    } catch (error) {
      return json(200, {
        ok: false,
        error: error instanceof Error ? error.message : String(error),
      });
    }
  };

const Failure = z.object({ ok: z.literal(false), error: z.string() });

/** The script's side: each call goes to the agent's process over the relay, in a span of its own. */
export const flowsClient = ({
  relay,
  keyHeader,
  send,
  trace,
}: {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
  readonly trace: Trace;
}): Served => {
  const call = <Value>(
    route: Route,
    body: unknown,
    answer: z.ZodType<Value>
  ): Promise<Value> =>
    trace('flows.relay', async (span) => {
      span.set('flows.route', route);
      const { url, token } = await relay();
      const parent = span.traceparent();
      const response = await send(
        new Request(`${url}/local/${routeName}/${route}`, {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            [keyHeader]: token,
            ...(parent === undefined ? {} : { traceparent: parent }),
          },
          body: JSON.stringify(body),
        })
      );
      const text: unknown = await response.json().catch(() => undefined);
      const refused = Failure.safeParse(text);
      if (refused.success) throw new Error(refused.data.error);
      const parsed = z.object({ ok: z.literal(true), answer }).safeParse(text);
      if (!parsed.success)
        throw new Error(
          `your agent's process didn't answer (HTTP ${response.status})`
        );
      return parsed.data.answer;
    });
  return {
    run: (input) => call('run', input, RunResultSchema),
    captureJar: (name) => call('jar', { name }, JarCaptureSchema),
  };
};
