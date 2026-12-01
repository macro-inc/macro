/**
 * The credentials area's context: in the agent's own process, the runtime
 * that fetches values with the agent's key and uses them, its listeners, and
 * the relay route scripts reach them by; in a script's process, a client of
 * that route. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { PasswordItem } from '@macro-inc/sdk';
import type { Base } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import { wakeVariable } from '../secrets/config.ts';
import {
  type CredentialsPorts,
  credentialsClient,
  credentialsHandler,
} from './bridge.ts';
import {
  listenersFile,
  logStream,
  owner,
  routeName,
  wakeCountsFile,
} from './config.ts';
import { listeners } from './listeners.ts';
import {
  type FetchCredential,
  type OpenSocket,
  queue,
  runtime,
  type SocketEvent,
} from './runtime.ts';
import { Fetched, VaultRefusal } from './wire.ts';

/** Opens a websocket with Bun's client; its events end once it closes. */
const openSocket: OpenSocket = (url, headers) => {
  const events = queue<SocketEvent>();
  const sent: Record<string, string> = {};
  headers.forEach((value, name) => {
    sent[name] = value;
  });
  const socket = new WebSocket(url, { headers: sent });
  let closed = false;
  const close = (code: number, reason: string) => {
    if (closed) return;
    closed = true;
    events.push({ kind: 'closed', code, reason });
    events.end();
  };
  socket.addEventListener('open', () => events.push({ kind: 'open' }));
  socket.addEventListener('message', ({ data }) =>
    events.push({
      kind: 'message',
      text: typeof data === 'string' ? data : '[a binary frame]',
    })
  );
  socket.addEventListener('close', ({ code, reason }) => close(code, reason));
  socket.addEventListener('error', () => close(1006, 'socket error'));
  return {
    send: (text) => {
      if (socket.readyState === WebSocket.OPEN) socket.send(text);
    },
    close: () => socket.close(),
    events: events.iterable,
  };
};

const nothing: AsyncIterable<string> = {
  [Symbol.asyncIterator]: () => ({
    next: async () => ({ done: true, value: undefined }),
  }),
};

const makePorts = (
  base: Base
): {
  readonly vaultCredentials: CredentialsPorts;
  readonly listenerWakes: () => AsyncIterable<string>;
} => {
  const serve = base.serve;
  if (serve === undefined) {
    // A script's process: the values, the sockets and the listeners are the agent's.
    const given = process.env[wakeVariable];
    return {
      vaultCredentials: credentialsClient({
        relay: base.relay,
        keyHeader,
        send: (request) => fetch(request),
        wake: given === undefined || given === '' ? undefined : given,
      }),
      listenerWakes: () => nothing,
    };
  }

  // Minted once per process start: the vault attributes a fetch between
  // wakes (a listener's) to it.
  const runId = Bun.randomUUIDv7();
  const fetchCredential: FetchCredential = async ({
    teamId,
    itemId,
    selector,
    use,
    wake,
  }) => {
    try {
      const macro = await base.macro();
      const team = macro.teams.byId(teamId);
      const fetched =
        wake === undefined
          ? await macro.passwords
              .forAgent(team, { runId })
              .fetchCredential(
                PasswordItem.byId(macro._client, team, { runId }, itemId),
                selector,
                use === undefined
                  ? undefined
                  : { ...use, hosts: [...use.hosts] }
              )
          : await macro.passwords
              .forAgent(team, { wake })
              .fetchCredential(
                PasswordItem.byId(macro._client, team, { wake }, itemId),
                selector,
                use === undefined
                  ? undefined
                  : { ...use, hosts: [...use.hosts] }
              );
      const parsed = Fetched.safeParse(fetched);
      return parsed.success
        ? { kind: 'ok', ...parsed.data }
        : { kind: 'refused', code: 'unexpected' };
    } catch (error) {
      const refused = VaultRefusal.safeParse(error);
      if (!refused.success) return { kind: 'refused', code: 'unreachable' };
      const { code, retryAfterMs } = refused.data.data;
      return {
        kind: 'refused',
        code,
        ...(retryAfterMs === undefined ? {} : { retryAfterMs }),
      };
    }
  };
  const log = (entry: Readonly<Record<string, string | number>>) => {
    base.log.event(logStream, entry).catch(() => undefined);
  };
  const used = runtime({
    fetchCredential,
    send: (request) => fetch(request),
    openSocket,
    clock: base.clock,
    trace: base.trace,
    log,
  });
  const kept = listeners({
    runtime: used,
    openSocket,
    disk: base.disk,
    file: base.join(base.state.memory(owner), listenersFile),
    wakeCountsFile: base.join(base.state.run(owner), wakeCountsFile),
    clock: base.clock,
    jitter: () =>
      (crypto.getRandomValues(new Uint32Array(1))[0] ?? 0) / 2 ** 32,
    log,
    follow: (changed) => {
      base
        .macro()
        .then((macro) => {
          macro.events.on('passwords.credential.changed', async (event) => {
            changed(event.metadata.itemId);
          });
        })
        .catch(() => undefined);
    },
  });
  serve(
    routeName,
    credentialsHandler(
      {
        request: used.request,
        connect: used.connect,
        listen: kept.declare,
        unlisten: kept.remove,
        listeners: kept.list,
      },
      () => crypto.randomUUID()
    )
  );
  return {
    vaultCredentials: {
      request: (input) => used.request(input),
      connect: (input) => used.connect(input),
      listen: kept.declare,
      unlisten: kept.remove,
      listeners: kept.list,
    },
    listenerWakes: kept.wakes,
  };
};

/** One set of ports per context: the agent's process keeps one cache and one set of listeners. */
const made = new WeakMap<Base, ReturnType<typeof makePorts>>();

export const credentialsPorts = (base: Base) => {
  const known = made.get(base);
  if (known !== undefined) return known;
  const ports = makePorts(base);
  made.set(base, ports);
  return ports;
};

/** What the credentials area adds to the agent's context. */
export const credentialsContext = (base: Base) =>
  behavior<Base>().decorate(credentialsPorts(base));

export type CredentialsContext = ContextOf<
  ReturnType<typeof credentialsContext>
>;
