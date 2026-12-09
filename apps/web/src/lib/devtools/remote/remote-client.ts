import { fireAndForget } from '@core/util/fireAndForget';
import { z } from 'zod';
import type { DevtoolsClient, DevtoolsEvent } from '../types';
import {
  type DevtoolsAsk,
  type DevtoolsTransport,
  eventSchema,
  jsonSchema,
  openDevtoolsChannel,
  sourceInfoSchema,
} from './protocol';

const REQUEST_TIMEOUT_MS = 5_000;

export type RemoteDevtoolsClient = DevtoolsClient & {
  /** Leaves the channel: unsubscribes from the tab and rejects open requests. */
  close: () => void;
};

type OpenRequest = {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
};

/**
 * A client for the sources of the Macro tab `tabId`, reached over the
 * devtools channel. A request the tab does not answer in 5 seconds rejects.
 */
export function createRemoteClient(
  tabId: string,
  transport?: DevtoolsTransport
): RemoteDevtoolsClient {
  const clientId = crypto.randomUUID();
  const openRequests = new Map<string, OpenRequest>();
  const listeners = new Map<string, Set<(event: DevtoolsEvent) => void>>();
  let closed = false;

  /** Takes the request out, so an answer and its timeout can't both settle it. */
  const take = (id: string): OpenRequest | undefined => {
    const request = openRequests.get(id);
    openRequests.delete(id);
    clearTimeout(request?.timer);
    return request;
  };

  const channel = openDevtoolsChannel((message) => {
    if (message.type === 'event' && message.from === tabId) {
      const heard = listeners.get(message.event.source);
      for (const listener of heard ?? []) listener(message.event);
    }

    if (message.type !== 'res') return;
    const request = take(message.id);
    if (message.ok) request?.resolve(message.value);
    else request?.reject(new Error(message.error));
  }, transport);

  const post = (ask: DevtoolsAsk): string => {
    const id = crypto.randomUUID();
    channel.post({ ...ask, type: 'req', id, to: tabId });
    return id;
  };

  /** Asks the tab, and checks its answer against the shape the call returns. */
  const request = async <Reply>(
    ask: DevtoolsAsk,
    reply: z.ZodType<Reply>
  ): Promise<Reply> => {
    if (closed) throw new Error('This devtools client is closed.');

    const value = await new Promise<unknown>((resolve, reject) => {
      const id = post(ask);
      const timer = setTimeout(() => {
        const message = `The Macro tab did not answer "${ask.op}" in 5 seconds.`;
        take(id)?.reject(new Error(message));
      }, REQUEST_TIMEOUT_MS);
      openRequests.set(id, { resolve, reject, timer });
    });
    return reply.parse(value);
  };

  return {
    kind: 'remote',

    sources: () => request({ op: 'sources' }, z.array(sourceInfoSchema)),

    snapshot: (source) => request({ op: 'snapshot', source }, jsonSchema),

    events: (source, opts) =>
      request(
        { op: 'events', source, afterSeq: opts?.afterSeq },
        z.array(eventSchema)
      ),

    act: (source, action, args = null) =>
      request({ op: 'act', source, action, args }, jsonSchema),

    // The tab forwards a source's events while at least one listener here
    // wants them.
    subscribe(source, listener) {
      const tell = (op: 'subscribe' | 'unsubscribe') =>
        fireAndForget(
          request({ op, source, client: clientId }, z.null()),
          'devtools'
        );

      let heard = listeners.get(source);
      if (!heard) {
        heard = new Set();
        listeners.set(source, heard);
      }
      heard.add(listener);
      if (heard.size === 1) tell('subscribe');

      return () => {
        // False after a second call, and after `close` emptied the set.
        if (!heard.delete(listener)) return;
        if (heard.size === 0) tell('unsubscribe');
      };
    },

    close() {
      if (closed) return;
      closed = true;

      for (const [source, heard] of listeners) {
        if (heard.size > 0)
          post({ op: 'unsubscribe', source, client: clientId });
        heard.clear();
      }
      for (const id of [...openRequests.keys()])
        take(id)?.reject(new Error('This devtools client is closed.'));
      channel.close();
    },
  };
}
