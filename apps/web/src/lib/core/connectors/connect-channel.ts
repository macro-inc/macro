import { z } from 'zod';

/**
 * How the connector callback page tells the tab that started a connect what
 * happened. Same origin only: a BroadcastChannel reaches every Macro tab of
 * this browser profile, whether or not the consent tab kept its opener (a
 * server added by URL cuts it), and never another site.
 *
 * The callback page announces the result; the tab waiting for that connector
 * acknowledges it. An acknowledged consent tab closes itself; one nobody
 * acknowledged (the connect ran in this same tab, or in a system browser for
 * the native apps) goes on to Settings → Integrations itself.
 */
const CHANNEL_NAME = 'macro:connector-connect';

export type ConnectResultOutcome = 'connected' | 'failed';

const RESULT = z.object({
  type: z.literal('result'),
  /** Ties an acknowledgement to the announcement. */
  id: z.string(),
  key: z.string(),
  account: z.string().optional(),
  outcome: z.enum(['connected', 'failed']),
  /** The callback page's trace, recorded by the tab that started it. */
  traceparent: z.string().optional(),
});

const ACK = z.object({
  type: z.literal('ack'),
  id: z.string(),
  /** The connect's trace, recorded by the callback page. */
  traceparent: z.string().optional(),
});

export type ConnectResult = z.infer<typeof RESULT>;
type Ack = z.infer<typeof ACK>;

/** The part of BroadcastChannel this uses, so tests can pass their own. */
export type ConnectChannel = {
  postMessage(message: unknown): void;
  addEventListener(
    type: 'message',
    listener: (event: MessageEvent) => void
  ): void;
  removeEventListener(
    type: 'message',
    listener: (event: MessageEvent) => void
  ): void;
  close(): void;
};

/** A channel, or none where the browser has no BroadcastChannel. */
export function openConnectChannel(): ConnectChannel | undefined {
  if (typeof BroadcastChannel === 'undefined') return undefined;
  return new BroadcastChannel(CHANNEL_NAME);
}

/**
 * Announce a callback's result and wait up to `ackWithinMs` for the tab that
 * started the connect to take it. Resolves with that tab's acknowledgement,
 * or undefined when nobody took it.
 */
export async function announceConnectResult(
  result: Omit<ConnectResult, 'type' | 'id'>,
  options: { ackWithinMs: number; channel?: ConnectChannel }
): Promise<Ack | undefined> {
  const channel = options.channel ?? openConnectChannel();
  if (!channel) return undefined;
  const id = crypto.randomUUID();
  // Not Promise.withResolvers: newer than the browser floor.
  let resolve: (ack: Ack | undefined) => void = () => {};
  const promise = new Promise<Ack | undefined>((settle) => {
    resolve = settle;
  });
  const onMessage = (event: MessageEvent) => {
    const ack = ACK.safeParse(event.data);
    if (ack.success && ack.data.id === id) resolve(ack.data);
  };
  channel.addEventListener('message', onMessage);
  const timer = setTimeout(() => resolve(undefined), options.ackWithinMs);
  channel.postMessage({
    ...result,
    type: 'result',
    id,
  } satisfies ConnectResult);
  try {
    return await promise;
  } finally {
    clearTimeout(timer);
    channel.removeEventListener('message', onMessage);
    if (!options.channel) channel.close();
  }
}

/**
 * Listen on `channel` (from `openConnectChannel`) for the callback page's
 * result for one connector and acknowledge it. `onResult` runs once; call the
 * returned function to stop listening, which closes the channel.
 */
export function listenForConnectResult(
  target: { key: string; account?: string; traceparent?: string },
  onResult: (result: ConnectResult) => void,
  channel: ConnectChannel | undefined
): () => void {
  if (!channel) return () => {};
  let done = false;
  const stop = () => {
    if (done) return;
    done = true;
    channel.removeEventListener('message', onMessage);
    channel.close();
  };
  const onMessage = (event: MessageEvent) => {
    const parsed = RESULT.safeParse(event.data);
    if (!parsed.success) return;
    const result = parsed.data;
    if (result.key !== target.key || result.account !== target.account) return;
    channel.postMessage({
      type: 'ack',
      id: result.id,
      traceparent: target.traceparent,
    } satisfies Ack);
    stop();
    onResult(result);
  };
  channel.addEventListener('message', onMessage);
  return stop;
}
