/**
 * The messages a Macro tab and a devtools window send each other, on one
 * BroadcastChannel that every window of the origin shares.
 *
 * A devtools window asks `who`. Each tab with devtools on answers `hello`,
 * and says `bye` when it goes. The window then sends a `req` to one tab and
 * matches the `res` by `id`. A tab sends an `event` for each new event of a
 * source that a window subscribed to.
 */
import { z } from 'zod';
import type { DevtoolsEvent, DevtoolsSourceInfo, Json } from '../types';

const CHANNEL_NAME = 'macro:devtools:v1';

export const jsonSchema = z.json() satisfies z.ZodType<Json>;

export const eventSchema = z.object({
  seq: z.number(),
  at: z.number(),
  source: z.string(),
  level: z.enum(['debug', 'info', 'warn', 'error']),
  name: z.string(),
  data: jsonSchema.optional(),
}) satisfies z.ZodType<DevtoolsEvent>;

export const sourceInfoSchema = z.object({
  id: z.string(),
  title: z.string(),
  actions: z.array(z.string()),
}) satisfies z.ZodType<DevtoolsSourceInfo>;

/**
 * What a window asks of a tab: one `DevtoolsClient` call. `client` names the
 * asking window's client, so two windows on one tab subscribe apart.
 */
const askSchema = z.discriminatedUnion('op', [
  z.object({ op: z.literal('sources') }),
  z.object({ op: z.literal('snapshot'), source: z.string() }),
  z.object({
    op: z.literal('events'),
    source: z.string(),
    afterSeq: z.number().optional(),
  }),
  z.object({
    op: z.literal('act'),
    source: z.string(),
    action: z.string(),
    args: jsonSchema,
  }),
  z.object({
    op: z.enum(['subscribe', 'unsubscribe']),
    source: z.string(),
    client: z.string(),
  }),
]);

export type DevtoolsAsk = z.infer<typeof askSchema>;

const messageSchema = z.union([
  z.object({ type: z.literal('who') }),
  z.object({
    type: z.literal('hello'),
    tabId: z.string(),
    title: z.string(),
    url: z.string(),
  }),
  z.object({ type: z.literal('bye'), tabId: z.string() }),
  z
    .object({ type: z.literal('req'), id: z.string(), to: z.string() })
    .and(askSchema),
  // `value` is what the asked `DevtoolsClient` call resolved. The asker
  // parses it, because only the asker knows which call it was.
  z.object({
    type: z.literal('res'),
    id: z.string(),
    ok: z.literal(true),
    value: z.unknown(),
  }),
  z.object({
    type: z.literal('res'),
    id: z.string(),
    ok: z.literal(false),
    error: z.string(),
  }),
  z.object({ type: z.literal('event'), from: z.string(), event: eventSchema }),
]);

export type DevtoolsMessage = z.infer<typeof messageSchema>;

/**
 * One end of the channel: `post` sends to every other end, and `receive` gets
 * what the other ends post.
 */
export type DevtoolsTransport = (receive: (data: unknown) => void) => {
  post: (data: unknown) => void;
  close: () => void;
};

const broadcastChannel: DevtoolsTransport = (receive) => {
  const channel = new BroadcastChannel(CHANNEL_NAME);
  channel.onmessage = (event) => receive(event.data);

  return {
    post: (data) => channel.postMessage(data),
    close: () => channel.close(),
  };
};

export type DevtoolsChannel = {
  post: (message: DevtoolsMessage) => void;
  close: () => void;
};

/**
 * Joins the channel. `receive` gets each message another window posts. A
 * message that does not parse is dropped: a window on another build can post
 * one. Tests pass an in-memory `transport`.
 */
export function openDevtoolsChannel(
  receive: (message: DevtoolsMessage) => void,
  transport: DevtoolsTransport = broadcastChannel
): DevtoolsChannel {
  return transport((data) => {
    const message = messageSchema.safeParse(data);
    if (message.success) receive(message.data);
  });
}
