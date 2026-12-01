/**
 * How a script uses a credential: it never holds one. The agent's process
 * serves the credentials area on the relay at `/local/credentials/...`,
 * behind the relay's capability, and does the work itself; a script's process
 * sends each call there and gets back only what the host answered, masked.
 * A script's socket is a streamed answer of one JSON line per frame: when
 * the script's process goes, the stream ends and the agent closes the socket.
 */
import { z } from 'zod';
import { routeName } from './config.ts';
import type { ListenerInfo } from './listeners.ts';
import type {
  Connection,
  Frame,
  HttpAnswer,
  HttpRequest,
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

/** What the agent's process does for a script, given the wake the script runs in. */
export type Served = {
  readonly request: (input: HttpRequest, wake?: string) => Promise<HttpAnswer>;
  readonly connect: (
    input: SocketRequest,
    wake?: string
  ) => Promise<Connection>;
  readonly listen: (spec: ListenerSpec) => Promise<readonly ListenerInfo[]>;
  readonly unlisten: (name: string) => Promise<boolean>;
  readonly listeners: () => Promise<readonly ListenerInfo[]>;
};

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
      cancel: () => {
        connection.close();
        sockets.delete(id);
      },
    });

  return async (request: Request): Promise<Response> => {
    const route = new URL(request.url).pathname.split('/').slice(3).join('/');
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'a credentials route takes POST' });
    const body: unknown = await request.json().catch(() => undefined);
    try {
      if (route === 'request') {
        const parsed = z
          .object({ input: HttpRequestSchema, wake: Wake })
          .parse(body);
        return json(200, {
          ok: true,
          answer: await served.request(parsed.input, parsed.wake),
        });
      }
      if (route === 'connect') {
        const parsed = z
          .object({ input: SocketRequestSchema, wake: Wake })
          .parse(body);
        const connection = await served.connect(parsed.input, parsed.wake);
        const id = newId();
        sockets.set(id, connection);
        return new Response(stream(connection, id), {
          headers: { 'content-type': 'application/x-ndjson' },
        });
      }
      if (route === 'send' || route === 'close') {
        const parsed = z
          .object({ id: z.string(), text: z.string().optional() })
          .parse(body);
        const connection = sockets.get(parsed.id);
        if (connection === undefined)
          return json(200, { ok: false, error: 'that socket is closed' });
        if (route === 'send') connection.send(parsed.text ?? '');
        else connection.close();
        return json(200, { ok: true });
      }
      if (route === 'listen') {
        const parsed = z.object({ spec: ListenerSpecSchema }).parse(body);
        return json(200, {
          ok: true,
          listeners: await served.listen(parsed.spec),
        });
      }
      if (route === 'unlisten') {
        const parsed = z.object({ name: z.string() }).parse(body);
        return json(200, {
          ok: true,
          removed: await served.unlisten(parsed.name),
        });
      }
      if (route === 'listeners')
        return json(200, { ok: true, listeners: await served.listeners() });
      return json(404, { ok: false, error: 'no such credentials route' });
    } catch (error) {
      return failed(error);
    }
  };
};

const Failure = z.object({ ok: z.literal(false), error: z.string() });

/** The script's side: each call goes to the agent's process over the relay. */
export const credentialsClient = ({
  relay,
  keyHeader,
  send,
  wake,
}: {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  /** The header the relay's capability travels in. */
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
  /** The wake the script runs in, if any: the vault's audit names it. */
  readonly wake: string | undefined;
}): CredentialsPorts => {
  const post = async (route: string, body: unknown): Promise<Response> => {
    const { url, token } = await relay();
    return send(
      new Request(`${url}/local/${routeName}/${route}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', [keyHeader]: token },
        body: JSON.stringify(body),
      })
    );
  };

  const call = async <Value>(
    route: string,
    body: unknown,
    answer: z.ZodType<Value>
  ): Promise<Value> => {
    const response = await post(route, body);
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

  const connect = async (input: SocketRequest): Promise<Connection> => {
    const response = await post('connect', { input, wake });
    const type = response.headers.get('content-type') ?? '';
    if (!type.startsWith('application/x-ndjson') || response.body === null) {
      const text: unknown = await response.json().catch(() => undefined);
      const refused = Failure.safeParse(text);
      throw new Error(
        refused.success
          ? refused.data.error
          : `your agent's process didn't open the socket (HTTP ${response.status})`
      );
    }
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
    const control = (route: string, body: unknown) => {
      post(route, body).catch(() => undefined);
    };
    return {
      send: (text) => control('send', { id, text }),
      close: () => control('close', { id }),
      frames: frames(),
    };
  };

  return {
    request: (input) =>
      call(
        'request',
        { input, wake },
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
