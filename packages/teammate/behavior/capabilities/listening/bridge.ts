/**
 * How a script listens: the session runs in the agent's process, which
 * serves the area on the relay at `/local/listening/<route>`; a script's
 * process sends each call there and reads the answer back.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import { routeName } from './config.ts';
import {
  type Now,
  NowSchema,
  type Result,
  ResultSchema,
  type Start,
  StartSchema,
} from './wire.ts';

/** What the area does, wherever it is asked from. */
export type ListeningCalls = {
  readonly start: (start: Start) => Promise<Now>;
  readonly stop: () => Promise<Result | undefined>;
  readonly now: () => Promise<Now | undefined>;
};

const Route = z.enum(['start', 'stop', 'now']);
type Route = z.infer<typeof Route>;

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

/** The agent's side: serves `/local/listening/<route>`, parsing every input, since it comes from another process. */
export const listeningHandler =
  (served: ListeningCalls) =>
  async (request: Request): Promise<Response> => {
    const route = Route.safeParse(
      new URL(request.url).pathname.split('/').slice(3).join('/')
    );
    if (!route.success)
      return json(404, { ok: false, error: 'no such listening route' });
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'a listening route takes POST' });
    const body: unknown = await request.json().catch(() => undefined);
    try {
      return await match(route.data)
        .with('start', async () =>
          json(200, {
            ok: true,
            now: await served.start(StartSchema.parse(body)),
          })
        )
        .with('stop', async () =>
          json(200, { ok: true, result: (await served.stop()) ?? null })
        )
        .with('now', async () =>
          json(200, { ok: true, now: (await served.now()) ?? null })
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

/** The script's side: each call goes to the agent's process over the relay. */
export const listeningClient = ({
  relay,
  keyHeader,
  send,
}: {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
}): ListeningCalls => {
  const call = async <Value>(
    route: Route,
    body: unknown,
    answer: z.ZodType<Value>
  ): Promise<Value> => {
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url}/local/${routeName}/${route}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', [keyHeader]: token },
        body: JSON.stringify(body),
      })
    );
    const text: unknown = await response.json().catch(() => undefined);
    const refused = Failure.safeParse(text);
    if (refused.success) throw new Error(refused.data.error);
    const parsed = answer.safeParse(text);
    if (!parsed.success)
      throw new Error(
        `your agent's process didn't answer (HTTP ${response.status})`
      );
    return parsed.data;
  };

  return {
    start: async (start) =>
      (await call('start', start, z.object({ now: NowSchema }))).now,
    stop: async () =>
      (await call('stop', {}, z.object({ result: ResultSchema.nullable() })))
        .result ?? undefined,
    now: async () =>
      (await call('now', {}, z.object({ now: NowSchema.nullable() }))).now ??
      undefined,
  };
};
