import {
  NavigationUnreadUpdatesDocument,
  NotificationInboxUnreadUpdatesDocument,
  NotificationInboxUnreadUpdatesWithoutChatDocument,
} from '@service-storage/graphql/generated/graphql';
import { type Client, CombinedError } from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { makeSubject, onEnd, onStart, pipe } from 'wonka';
import {
  createInboxUnread,
  createNavigationUnread,
  resubscribeDelay,
} from './inbox-unread';

function setup() {
  const streams: ReturnType<typeof makeSubject<unknown>>[] = [];
  const documents: unknown[] = [];
  // How many streams hold the socket open, after each one opens or stops.
  const open: number[] = [0];
  const client = {
    subscription: (document: unknown) => {
      const stream = makeSubject<unknown>();
      streams.push(stream);
      documents.push(document);
      return pipe(
        stream.source,
        onStart(() => open.push((open.at(-1) ?? 0) + 1)),
        onEnd(() => open.push((open.at(-1) ?? 0) - 1))
      );
    },
  } as unknown as Client;
  const reconnectListeners = new Set<() => void>();
  const [enabled, setEnabled] = createSignal(true);
  const dispose = { run: () => {} };
  const counts = createRoot((disposer) => {
    dispose.run = disposer;
    return createInboxUnread({
      client: () => client,
      enabled,
      onReconnected: (listener) => {
        reconnectListeners.add(listener);
        return () => reconnectListeners.delete(listener);
      },
    });
  });
  const send = (index: number, payload: unknown[]) =>
    streams[index].next({ data: { notificationInboxUnreadUpdates: payload } });
  return {
    counts,
    streams,
    documents,
    open,
    send,
    reconnectListeners,
    setEnabled,
    dispose,
  };
}

const refusal = (message: string) => ({
  error: new CombinedError({ graphQLErrors: [{ message }] }),
});

afterEach(() => {
  vi.useRealTimers();
});

describe('createInboxUnread', () => {
  it('holds the latest payload, whole', () => {
    const { counts, send, dispose } = setup();
    expect(counts()).toBeUndefined();

    send(0, [
      { rowType: 'EMAIL', count: 4 },
      { rowType: 'CHANNEL_THREAD', count: 2 },
    ]);
    expect(counts()).toEqual([
      { type: 'email', passwordRequests: false, count: 4 },
      { type: 'channel_thread', passwordRequests: false, count: 2 },
    ]);

    // A later payload replaces the last: mail was read.
    send(0, [{ rowType: 'CHANNEL_THREAD', count: 2 }]);
    expect(counts()).toEqual([
      { type: 'channel_thread', passwordRequests: false, count: 2 },
    ]);

    send(0, []);
    expect(counts()).toEqual([]);
    dispose.run();
  });

  it('tells vault access requests apart and keeps kinds it does not know', () => {
    const { counts, send, dispose } = setup();

    send(0, [
      { rowType: 'ACCESS_REQUESTED', count: 1 },
      { rowType: 'PASSWORD_ACCESS_REQUESTED', count: 2 },
      { rowType: 'A_KIND_FROM_LATER', count: 3 },
    ]);

    expect(counts()).toEqual([
      { type: 'access_requested', passwordRequests: false, count: 1 },
      { type: 'access_requested', passwordRequests: true, count: 2 },
      { type: 'other', passwordRequests: false, count: 3 },
    ]);
    dispose.run();
  });

  it('opens the stream again after it errors, keeping the last counts meanwhile', () => {
    vi.useFakeTimers();
    const { counts, streams, send, dispose } = setup();
    send(0, [{ rowType: 'EMAIL', count: 4 }]);

    streams[0].next({
      error: new CombinedError({ networkError: new Error('ended') }),
    });
    expect(streams).toHaveLength(1);
    expect(counts()).toEqual([
      { type: 'email', passwordRequests: false, count: 4 },
    ]);

    vi.advanceTimersByTime(3_000);
    expect(streams).toHaveLength(2);
    send(1, [{ rowType: 'EMAIL', count: 5 }]);
    expect(counts()).toEqual([
      { type: 'email', passwordRequests: false, count: 5 },
    ]);
    // The stream that errored is no longer heard.
    send(0, [{ rowType: 'EMAIL', count: 9 }]);
    expect(counts()).toEqual([
      { type: 'email', passwordRequests: false, count: 5 },
    ]);
    dispose.run();
  });

  it('opens the stream again when the transport reconnects', () => {
    const { counts, streams, send, reconnectListeners, dispose } = setup();
    send(0, [{ rowType: 'EMAIL', count: 4 }]);

    for (const listener of reconnectListeners) listener();
    expect(streams).toHaveLength(2);
    send(0, [{ rowType: 'EMAIL', count: 9 }]);
    expect(counts()).toEqual([
      { type: 'email', passwordRequests: false, count: 4 },
    ]);
    send(1, []);
    expect(counts()).toEqual([]);
    dispose.run();
  });

  it('holds how many rows of each kind Chat shows', () => {
    const { counts, send, dispose } = setup();
    send(0, [{ rowType: 'CHANNEL_THREAD', count: 2, chatCount: 1 }]);
    expect(counts()).toEqual([
      {
        type: 'channel_thread',
        passwordRequests: false,
        count: 2,
        chatCount: 1,
      },
    ]);
    dispose.run();
  });

  it.each([
    'Unknown field "chatCount" on type "NotificationInboxUnreadCount".',
    'Unknown field "chatCount" on type "NotificationInboxUnreadCount". Did you mean "count"?',
    'Cannot query field "chatCount" on type "NotificationInboxUnreadCount".',
  ])('keeps counting against a server from before chatCount: %s', (message) => {
    vi.useFakeTimers();
    const {
      counts,
      streams,
      documents,
      open,
      send,
      reconnectListeners,
      dispose,
    } = setup();
    expect(documents).toEqual([NotificationInboxUnreadUpdatesDocument]);

    // Asked again at once, not after the delay, so no dot goes dark, and
    // without letting go of the socket.
    streams[0].next(refusal(message));
    expect(documents).toEqual([
      NotificationInboxUnreadUpdatesDocument,
      NotificationInboxUnreadUpdatesWithoutChatDocument,
    ]);
    expect(open).toEqual([0, 1, 2, 1]);
    send(1, [{ rowType: 'CHANNEL_THREAD', count: 2 }]);
    expect(counts()).toEqual([
      { type: 'channel_thread', passwordRequests: false, count: 2 },
    ]);

    // The new server is asked for everything again once it takes over.
    for (const listener of reconnectListeners) listener();
    expect(documents[2]).toBe(NotificationInboxUnreadUpdatesDocument);
    send(2, [{ rowType: 'CHANNEL_THREAD', count: 2, chatCount: 0 }]);
    expect(counts()).toEqual([
      {
        type: 'channel_thread',
        passwordRequests: false,
        count: 2,
        chatCount: 0,
      },
    ]);
    dispose.run();
  });

  it('waits before asking again when a stream without chatCount ends', () => {
    vi.useFakeTimers();
    const { streams, documents, dispose } = setup();
    const refused = refusal(
      'Unknown field "chatCount" on type "NotificationInboxUnreadCount".'
    );
    streams[0].next(refused);
    streams[1].next(refused);
    expect(streams).toHaveLength(2);

    vi.advanceTimersByTime(3_000);
    expect(documents[2]).toBe(NotificationInboxUnreadUpdatesDocument);
    dispose.run();
  });

  it('stops and forgets its counts when disabled, and when disposed', () => {
    vi.useFakeTimers();
    const { counts, streams, send, reconnectListeners, setEnabled, dispose } =
      setup();
    send(0, [{ rowType: 'EMAIL', count: 4 }]);

    setEnabled(false);
    expect(counts()).toBeUndefined();
    expect(reconnectListeners.size).toBe(0);
    send(0, [{ rowType: 'EMAIL', count: 9 }]);
    expect(counts()).toBeUndefined();

    setEnabled(true);
    expect(streams).toHaveLength(2);
    streams[1].next({
      error: new CombinedError({ networkError: new Error('ended') }),
    });
    dispose.run();
    vi.advanceTimersByTime(3_000);
    expect(streams).toHaveLength(2);
  });

  it('starts a reader that joins an open stream from its latest counts', () => {
    // urql shares one stream among a client's readers and replays nothing
    // to a reader that joins it later.
    const stream = makeSubject<unknown>();
    const client = { subscription: () => stream.source } as unknown as Client;
    const read = () =>
      createRoot((dispose) => ({
        dispose,
        counts: createInboxUnread({
          client: () => client,
          enabled: () => true,
          onReconnected: () => () => {},
        }),
      }));
    const first = read();
    stream.next({
      data: {
        notificationInboxUnreadUpdates: [{ rowType: 'EMAIL', count: 2 }],
      },
    });

    const second = read();
    expect(second.counts()).toEqual([
      { type: 'email', passwordRequests: false, count: 2 },
    ]);
    first.dispose();
    second.dispose();
  });
});

function setupNavigation(random?: () => number) {
  const streams: ReturnType<typeof makeSubject<unknown>>[] = [];
  const documents: unknown[] = [];
  const client = {
    subscription: (document: unknown) => {
      const stream = makeSubject<unknown>();
      streams.push(stream);
      documents.push(document);
      return stream.source;
    },
  } as unknown as Client;
  const dispose = { run: () => {} };
  const counts = createRoot((disposer) => {
    dispose.run = disposer;
    return createNavigationUnread({
      client: () => client,
      enabled: () => true,
      onReconnected: () => () => {},
      random,
    });
  });
  return { counts, streams, documents, dispose };
}

describe('resubscribeDelay', () => {
  it('doubles from three seconds to a minute, and waits at least half', () => {
    const longest = [1, 2, 3, 4, 5, 6, 20].map((failures) =>
      resubscribeDelay(failures, () => 1)
    );
    expect(longest).toEqual([
      3_000, 6_000, 12_000, 24_000, 48_000, 60_000, 60_000,
    ]);
    expect(resubscribeDelay(1, () => 0)).toBe(1_500);
    expect(resubscribeDelay(20, () => 0)).toBe(30_000);
  });
});

describe('createNavigationUnread', () => {
  it('waits longer each time a stream errors, even one that sent counts', () => {
    vi.useFakeTimers();
    // The longest wait of each step, so the timings below are exact.
    const { counts, streams, dispose } = setupNavigation(() => 1);
    const ended = {
      error: new CombinedError({ networkError: new Error('unavailable') }),
    };
    const payload = {
      data: { navigationUnreadUpdates: { inbox: [], channels: 0, mail: 1 } },
    };

    streams[0].next(ended);
    vi.advanceTimersByTime(3_000);
    expect(streams).toHaveLength(2);

    // A stream sends its counts as it opens: that does not end the run.
    streams[1].next(payload);
    streams[1].next(ended);
    vi.advanceTimersByTime(5_999);
    expect(streams).toHaveLength(2);
    vi.advanceTimersByTime(1);
    expect(streams).toHaveLength(3);

    streams[2].next(ended);
    vi.advanceTimersByTime(11_999);
    expect(streams).toHaveLength(3);
    vi.advanceTimersByTime(1);
    expect(streams).toHaveLength(4);

    // A stream that stayed open a minute ends the run: the next wait is
    // the first again.
    vi.advanceTimersByTime(60_000);
    streams[3].next(ended);
    vi.advanceTimersByTime(3_000);
    expect(streams).toHaveLength(5);
    expect(counts()).toEqual({ inbox: [], channels: 0, mail: 1 });
    dispose.run();
  });

  it('keeps the other counts when the server cannot count Mail', () => {
    const { counts, streams, dispose } = setupNavigation();
    streams[0].next({
      data: {
        navigationUnreadUpdates: { inbox: [], channels: 2, mail: null },
      },
    });
    expect(counts()).toEqual({ inbox: [], channels: 2, mail: null });
    dispose.run();
  });

  it('holds every count from one payload', () => {
    const { counts, streams, documents, dispose } = setupNavigation();
    expect(documents).toEqual([NavigationUnreadUpdatesDocument]);

    streams[0].next({
      data: {
        navigationUnreadUpdates: {
          inbox: [{ rowType: 'CHANNEL_MESSAGES', count: 2, chatCount: 2 }],
          channels: 1,
          mail: 7,
        },
      },
    });
    expect(counts()).toEqual({
      inbox: [
        {
          type: 'channel_messages',
          passwordRequests: false,
          count: 2,
          chatCount: 2,
        },
      ],
      channels: 1,
      mail: 7,
    });

    // Mail read on another device: the next payload replaces the last.
    streams[0].next({
      data: { navigationUnreadUpdates: { inbox: [], channels: 0, mail: 6 } },
    });
    expect(counts()).toEqual({ inbox: [], channels: 0, mail: 6 });
    dispose.run();
  });

  it.each([
    'Unknown field "navigationUnreadUpdates" on type "Subscription".',
    'Cannot query field "navigationUnreadUpdates" on type "Subscription".',
  ])(
    'falls back to the inbox rows on a server from before it: %s',
    (message) => {
      const { counts, streams, documents, dispose } = setupNavigation();

      streams[0].next(refusal(message));
      expect(documents).toEqual([
        NavigationUnreadUpdatesDocument,
        NotificationInboxUnreadUpdatesDocument,
      ]);
      streams[1].next({
        data: {
          notificationInboxUnreadUpdates: [{ rowType: 'EMAIL', count: 4 }],
        },
      });
      expect(counts()).toEqual({
        inbox: [{ type: 'email', passwordRequests: false, count: 4 }],
      });
      dispose.run();
    }
  );
});
