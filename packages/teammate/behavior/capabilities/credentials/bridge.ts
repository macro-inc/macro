/**
 * How a script uses a credential: it never holds one. The agent's process
 * serves the credentials area on the relay at `/local/credentials/...`,
 * behind the relay's capability, and does the work itself; a script's process
 * sends each call there, with its span's traceparent so the agent's span
 * joins the script's trace, and gets back only what the host answered,
 * masked. A script's socket is a streamed answer of one JSON line per frame:
 * when the script's process goes, the stream ends and the agent closes the
 * socket.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import { routeName } from './config.ts';
import type { ListenerInfo } from './listeners.ts';
import type {
  Connection,
  Frame,
  HttpAnswer,
  HttpRequest,
  Origin,
  SocketRequest,
} from './runtime.ts';
import {
  HttpRequestSchema,
  type ListenerSpec,
  ListenerSpecSchema,
  SocketRequestSchema,
} from './wire.ts';

/** What the area does, wherever it is asked from: in the agent's process itself, or over the relay. */
export type CredentialsPorts = {
  readonly request: (input: HttpRequest) => Promise<HttpAnswer>;
  readonly connect: (input: SocketRequest) => Promise<Connection>;
  readonly listen: (spec: ListenerSpec) => Promise<readonly ListenerInfo[]>;
  readonly unlisten: (name: string) => Promise<boolean>;
  readonly listeners: () => Promise<readonly ListenerInfo[]>;
};

/** What the agent's process does for a script, given where the call came from. */
export type Served = {
  readonly request: (input: HttpRequest, origin: Origin) => Promise<HttpAnswer>;
  readonly connect: (
    input: SocketRequest,
    origin: Origin
  ) => Promise<Connection>;
  readonly listen: (spec: ListenerSpec) => Promise<readonly ListenerInfo[]>;
  readonly unlisten: (name: string) => Promise<boolean>;
  readonly listeners: () => Promise<readonly ListenerInfo[]>;
};

/** The routes under `/local/credentials`. */
const Route = z.enum([
  'request',
  'connect',
  'send',
  'close',
  'listen',
  'unlisten',
  'listeners',
]);
type Route = z.infer<typeof Route>;

export const traceparentHeader = 'traceparent';

const Wake = z.string().optional();

const ListenerInfoSchema: z.ZodType<ListenerInfo> = z.object({
  name: z.string(),
  item: z.string(),
  running: z.boolean(),
});

const FrameSchema: z.ZodType<Frame> = z.union([
  z.object({ kind: z.literal('message'), data: z.unknown() }),
  z.object({
    kind: z.literal('closed'),
    code: z.number(),
    reason: z.string(),
  }),
]);

const Line = z.union([
  FrameSchema,
  z.object({ kind: z.literal('open'), id: z.string() }),
  z.object({ kind: z.literal('error'), error: z.string() }),
]);

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

const failed = (error: unknown): Response =>
  json(200, {
    ok: false,
    error: error instanceof Error ? error.message : String(error),
  });

/**
 * The agent's side: serves `/local/credentials/<route>`. Every input is
 * parsed here, since it comes from another process.
 */
export const credentialsHandler = (served: Served, newId: () => string) => {
  const sockets = new Map<string, Connection>();

  /** A script's socket as a stream of JSON lines: open, each frame, then closed. */
  const stream = (connection: Connection, id: string): ReadableStream =>
    new ReadableStream({
      start: async (controller) => {
        const encoder = new TextEncoder();
        const line = (value: unknown) =>
          controller.enqueue(encoder.encode(`${JSON.stringify(value)}\n`));
        line({ kind: 'open', id });
        try {
          for await (const frame of connection.frames) line(frame);
        } finally {
          sockets.delete(id);
          controller.close();
        }
      },
      // The script's process went: its socket goes with it.
      cancel: async () => {
        sockets.delete(id);
        await connection.close();
      },
    });

  /** A script's socket by id, for `send` and `close`. */
  const socketOf = (id: string): Connection => {
    const connection = sockets.get(id);
    if (connection === undefined) throw new Error('that socket is closed');
    return connection;
  };

  const serve = (
    route: Route,
    body: unknown,
    parent: string | undefined
  ): Promise<Response> =>
    match(route)
      .with('request', async () => {
        const parsed = z
          .object({ input: HttpRequestSchema, wake: Wake })
          .parse(body);
        const answer = await served.request(parsed.input, {
          ...(parsed.wake === undefined ? {} : { wake: parsed.wake }),
          ...(parent === undefined ? {} : { parent }),
        });
        return json(200, { ok: true, answer });
      })
      .with('connect', async () => {
        const parsed = z
          .object({ input: SocketRequestSchema, wake: Wake })
          .parse(body);
        const connection = await served.connect(parsed.input, {
          ...(parsed.wake === undefined ? {} : { wake: parsed.wake }),
          ...(parent === undefined ? {} : { parent }),
        });
        const id = newId();
        sockets.set(id, connection);
        return new Response(stream(connection, id), {
          headers: { 'content-type': 'application/x-ndjson' },
        });
      })
      .with('send', async () => {
        const parsed = z
          .object({ id: z.string(), text: z.string() })
          .parse(body);
        await socketOf(parsed.id).send(parsed.text);
        return json(200, { ok: true });
      })
      .with('close', async () => {
        const parsed = z.object({ id: z.string() }).parse(body);
        await socketOf(parsed.id).close();
        return json(200, { ok: true });
      })
      .with('listen', async () => {
        const parsed = z.object({ spec: ListenerSpecSchema }).parse(body);
        return json(200, {
          ok: true,
          listeners: await served.listen(parsed.spec),
        });
      })
      .with('unlisten', async () => {
        const parsed = z.object({ name: z.string() }).parse(body);
        return json(200, {
          ok: true,
          removed: await served.unlisten(parsed.name),
        });
      })
      .with('listeners', async () =>
        json(200, { ok: true, listeners: await served.listeners() })
      )
      .exhaustive();

  return async (request: Request): Promise<Response> => {
    const route = Route.safeParse(
      new URL(request.url).pathname.split('/').slice(3).join('/')
    );
    if (!route.success)
      return json(404, { ok: false, error: 'no such credentials route' });
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'a credentials route takes POST' });
    const body: unknown = await request.json().catch(() => undefined);
    const parent = request.headers.get(traceparentHeader) ?? undefined;
    try {
      return await serve(route.data, body, parent);
    } catch (error) {
      return failed(error);
    }
  };
};

const Failure = z.object({ ok: z.literal(false), error: z.string() });
const Done = z.object({ ok: z.literal(true) });

/** The script's side: each call goes to the agent's process over the relay, in a span of its own. */
export const credentialsClient = ({
  relay,
  keyHeader,
  send,
  wake,
  trace,
}: {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  /** The header the relay's capability travels in. */
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
  /** The wake the script runs in, if any: the vault's audit names it. */
  readonly wake: string | undefined | (() => string | undefined);
  readonly trace: Trace;
}): CredentialsPorts => {
  const currentWake = (): string | undefined =>
    typeof wake === 'function' ? wake() : wake;
  const post = async (
    route: Route,
    body: unknown,
    parent: string | undefined
  ): Promise<Response> => {
    const { url, token } = await relay();
    return send(
      new Request(`${url}/local/${routeName}/${route}`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          [keyHeader]: token,
          ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
        },
        body: JSON.stringify(body),
      })
    );
  };

  /** One call's answer, or its refusal as an error. */
  const answerOf = async <Value>(
    response: Response,
    answer: z.ZodType<Value>
  ): Promise<Value> => {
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

  const call = <Value>(
    route: Route,
    body: unknown,
    answer: z.ZodType<Value>
  ): Promise<Value> =>
    trace('credentials.relay', async (span) => {
      span.set('credentials.route', route);
      return answerOf(await post(route, body, span.traceparent()), answer);
    });

  const connect = (input: SocketRequest): Promise<Connection> =>
    trace('credentials.relay', async (span) => {
      span.set('credentials.route', 'connect');
      const response = await post(
        'connect',
        { input, wake: currentWake() },
        span.traceparent()
      );
      const type = response.headers.get('content-type') ?? '';
      // Not a stream: the answer is the refusal, which answerOf throws.
      if (!type.startsWith('application/x-ndjson') || response.body === null)
        return answerOf(response, z.never());
      const reader = response.body
        .pipeThrough(new TextDecoderStream())
        .getReader();
      let buffered = '';
      /** The next JSON line of the stream, or undefined at its end. */
      const nextLine = async (): Promise<z.infer<typeof Line> | undefined> => {
        while (!buffered.includes('\n')) {
          const read = await reader.read();
          if (read.done) return undefined;
          buffered += read.value;
        }
        const end = buffered.indexOf('\n');
        const text = buffered.slice(0, end);
        buffered = buffered.slice(end + 1);
        return Line.parse(JSON.parse(text));
      };
      const first = await nextLine();
      if (first === undefined || first.kind !== 'open')
        throw new Error(
          first?.kind === 'error' ? first.error : "the socket didn't open"
        );
      const { id } = first;
      const frames = async function* (): AsyncIterable<Frame> {
        for (;;) {
          const line = await nextLine();
          if (line === undefined) return;
          if (line.kind === 'message' || line.kind === 'closed') yield line;
          if (line.kind === 'closed') return;
        }
      };
      return {
        send: async (text) => {
          await call('send', { id, text }, Done);
        },
        close: async () => {
          await call('close', { id }, Done);
        },
        frames: frames(),
      };
    });

  return {
    request: (input) =>
      call(
        'request',
        { input, wake: currentWake() },
        z.object({
          answer: z.object({
            status: z.number(),
            headers: z.record(z.string(), z.string()),
            body: z.unknown(),
          }),
        })
      ).then(({ answer }) => answer),
    connect,
    listen: (spec) =>
      call(
        'listen',
        { spec },
        z.object({ listeners: z.array(ListenerInfoSchema) })
      ).then(({ listeners }) => listeners),
    unlisten: (name) =>
      call('unlisten', { name }, z.object({ removed: z.boolean() })).then(
        ({ removed }) => removed
      ),
    listeners: () =>
      call(
        'listeners',
        {},
        z.object({ listeners: z.array(ListenerInfoSchema) })
      ).then(({ listeners }) => listeners),
  };
};
