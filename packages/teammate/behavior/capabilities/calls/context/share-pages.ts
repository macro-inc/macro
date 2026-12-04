/**
 * The browser's top-level pages, watched for a share's policy over one
 * browser-level DevTools connection that discovers targets and attaches to
 * none. Chromium reports a tab's URL on every navigation, redirect, route
 * change inside the page (`pushState`, the hash) and new tab
 * (`Target.targetCreated`, `Target.targetInfoChanged`), so each check is one
 * message, nothing polls, and the agent's own session on its pages (dialogs
 * included) is never touched.
 *
 * The report comes when the page commits, not before it is fetched: a frame
 * of a blocked page can reach the capture before the share stops.
 */

import { z } from 'zod';
import type { PageEvents, PageWatch } from '../share.ts';

/** A DevTools connection's text messages, until closed. */
export type Transport = {
  readonly send: (text: string) => void;
  readonly close: () => void;
  readonly onMessage: (receive: (text: string) => void) => void;
  /** Called once when the connection ends, for whatever reason. */
  readonly onClose: (closed: (error: unknown) => void) => void;
};

const TargetInfo = z.object({
  targetId: z.string(),
  type: z.string(),
  url: z.string(),
});

const Message = z.union([
  z.object({
    method: z.enum(['Target.targetCreated', 'Target.targetInfoChanged']),
    params: z.object({ targetInfo: TargetInfo }),
  }),
  z.object({
    method: z.literal('Target.targetDestroyed'),
    params: z.object({ targetId: z.string() }),
  }),
  z.object({
    id: z.number(),
    error: z.object({ message: z.string() }).optional(),
  }),
]);

const discoverId = 1;
/** How long Chromium has to answer the discovery request. */
const answersWithin = 5_000;

const parsed = (text: string) => {
  try {
    return Message.safeParse(JSON.parse(text)).data;
  } catch {
    return undefined;
  }
};

/**
 * Watches the pages of the browser `transport` reaches. Chromium announces
 * every target it has before it answers the discovery request, so the URLs
 * seen by then are `open`; after that, each tab's new URL is `moved`. A tab
 * with no URL yet is skipped until it has one.
 */
export const watchPages = async (
  transport: Transport,
  { moved, lost }: PageEvents
): Promise<PageWatch> => {
  const urls = new Map<string, string>();
  let watching = false;
  let stopped = false;
  const answered = Promise.withResolvers<void>();
  const timeout = setTimeout(
    () => answered.reject(new Error('the browser did not answer')),
    answersWithin
  );

  transport.onMessage((text) => {
    const message = parsed(text);
    if (message === undefined) return;

    if ('id' in message) {
      if (message.id !== discoverId) return;
      if (message.error === undefined) answered.resolve();
      else answered.reject(new Error(message.error.message));
      return;
    }

    if (message.method === 'Target.targetDestroyed') {
      urls.delete(message.params.targetId);
      return;
    }

    const { targetId, type, url } = message.params.targetInfo;
    // A title change reports the same URL again: only a new one is checked.
    if (type !== 'page' || url === '' || urls.get(targetId) === url) return;
    urls.set(targetId, url);
    if (watching) moved(url);
  });

  transport.onClose((error) => {
    answered.reject(error);
    if (watching && !stopped) lost(error);
  });

  transport.send(
    JSON.stringify({
      id: discoverId,
      method: 'Target.setDiscoverTargets',
      params: { discover: true },
    })
  );
  try {
    await answered.promise;
  } catch (error) {
    transport.close();
    throw error;
  } finally {
    clearTimeout(timeout);
  }

  watching = true;
  return {
    open: [...urls.values()],
    stop: async () => {
      stopped = true;
      transport.close();
    },
  };
};

const Version = z.object({ webSocketDebuggerUrl: z.string() });

/** The browser-level WebSocket of the DevTools `endpoint`: as given when it is one, else from `/json/version`. */
const browserSocket = async (endpoint: string): Promise<string> => {
  const url = new URL(endpoint);
  if (url.protocol === 'ws:' || url.protocol === 'wss:') return endpoint;

  const response = await fetch(new URL('/json/version', url), {
    signal: AbortSignal.timeout(answersWithin),
  });
  return Version.parse(await response.json()).webSocketDebuggerUrl;
};

/** A DevTools WebSocket as a transport, once it is open. */
export const socketTransport = async (endpoint: string): Promise<Transport> => {
  const socket = new WebSocket(await browserSocket(endpoint));
  const opened = Promise.withResolvers<void>();
  const closed = Promise.withResolvers<unknown>();
  socket.addEventListener('open', () => opened.resolve());
  socket.addEventListener('error', () =>
    closed.resolve(new Error('the DevTools connection failed'))
  );
  socket.addEventListener('close', () =>
    closed.resolve(new Error('the DevTools connection closed'))
  );
  // A socket that neither opens nor fails would hold the share's start.
  const timeout = setTimeout(
    () => closed.resolve(new Error('the DevTools connection did not open')),
    answersWithin
  );
  const failed = async () => {
    throw await closed.promise;
  };
  try {
    await Promise.race([opened.promise, failed()]);
  } catch (error) {
    socket.close();
    throw error;
  } finally {
    clearTimeout(timeout);
  }

  return {
    send: (text) => socket.send(text),
    close: () => socket.close(),
    onMessage: (receive) =>
      socket.addEventListener('message', (event) => {
        if (typeof event.data === 'string') receive(event.data);
      }),
    onClose: async (ended) => {
      ended(await closed.promise);
    },
  };
};
