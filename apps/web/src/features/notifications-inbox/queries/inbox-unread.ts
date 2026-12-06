import {
  NavigationUnreadUpdatesDocument,
  type NotificationInboxRowType,
  NotificationInboxUnreadUpdatesDocument,
  NotificationInboxUnreadUpdatesWithoutChatDocument,
} from '@service-storage/graphql/generated/graphql';
import type { Client, CombinedError, DocumentInput } from '@urql/core';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { pipe, subscribe } from 'wonka';
import type { InboxUnreadCount } from '../core/inbox-unread';
import { toRowType } from './decode';

const RESUBSCRIBE_DELAY_MS = 3_000;
const RESUBSCRIBE_DELAY_MAX_MS = 60_000;

/**
 * How long to wait before opening a stream again after `failures` in a row.
 * Opening one makes the server count the whole inbox, so the wait doubles
 * while streams keep failing, and each client waits a different part of it
 * so that they do not all return at once.
 */
export const resubscribeDelay = (
  failures: number,
  random: () => number = Math.random
): number => {
  const ceiling = Math.min(
    RESUBSCRIBE_DELAY_MAX_MS,
    RESUBSCRIBE_DELAY_MS * 2 ** Math.max(0, failures - 1)
  );
  return Math.round(ceiling * (0.5 + random() / 2));
};

const CHAT_COUNT_REFUSED = /(?:Cannot query|Unknown) field ["']chatCount["']/;
const NAVIGATION_REFUSED =
  /(?:Cannot query|Unknown) field ["']navigationUnreadUpdates["']/;

/** Whether one of the error's GraphQL messages matches `refusal`. */
const refuses = (error: CombinedError, refusal: RegExp): boolean =>
  error.graphQLErrors.some(({ message }) => refusal.test(message));

type WireCount = {
  rowType: NotificationInboxRowType;
  count: number;
  chatCount?: number;
};

const toCounts = (payload: readonly WireCount[]): InboxUnreadCount[] =>
  payload.map((entry) => ({
    type: toRowType(entry.rowType),
    passwordRequests: entry.rowType === 'PASSWORD_ACCESS_REQUESTED',
    count: entry.count,
    chatCount: entry.chatCount,
  }));

/** What the navigation shows as unread, pushed by the server. */
export type NavigationUnreadCounts = {
  /** The inbox's unread rows by kind: what Notifications counts. */
  inbox: readonly InboxUnreadCount[];
  /**
   * The conversations Chat lists as unread. Undefined from a server that
   * sends only the inbox's rows.
   */
  channels?: number;
  /**
   * The threads Mail lists as unread Important. Undefined from a server
   * that sends only the inbox's rows; null while the server cannot count
   * Mail.
   */
  mail?: number | null;
};

/**
 * One way to ask for the counts. A server that refuses it, because it is
 * from before the document's fields, is asked the next way at once.
 */
type Source<T> = {
  document: DocumentInput<Record<string, unknown>, Record<string, never>>;
  /** Whether `error` says the server does not know this document. */
  refused: (error: CombinedError) => boolean;
  /** The counts in a payload, undefined when it holds none. */
  decode: (data: Record<string, unknown> | undefined | null) => T | undefined;
};

const inboxPayload = (
  data: Record<string, unknown> | undefined | null
): InboxUnreadCount[] | undefined => {
  const payload = data?.notificationInboxUnreadUpdates as
    | readonly WireCount[]
    | undefined;
  return payload ? toCounts(payload) : undefined;
};

/** The inbox's rows, from the newest document a server may know down. */
const INBOX_SOURCES: readonly Source<readonly InboxUnreadCount[]>[] = [
  {
    document:
      NotificationInboxUnreadUpdatesDocument as Source<never>['document'],
    refused: (error) => refuses(error, CHAT_COUNT_REFUSED),
    decode: inboxPayload,
  },
  {
    document:
      NotificationInboxUnreadUpdatesWithoutChatDocument as Source<never>['document'],
    refused: () => false,
    decode: inboxPayload,
  },
];

/**
 * Every navigation count on one stream, then the inbox's rows alone for a
 * server from before it.
 */
const NAVIGATION_SOURCES: readonly Source<NavigationUnreadCounts>[] = [
  {
    document: NavigationUnreadUpdatesDocument as Source<never>['document'],
    refused: (error) => refuses(error, NAVIGATION_REFUSED),
    decode: (data) => {
      const payload = data?.navigationUnreadUpdates as
        | {
            inbox: readonly WireCount[];
            channels: number;
            mail?: number | null;
          }
        | undefined;
      if (!payload) return undefined;
      return {
        inbox: toCounts(payload.inbox),
        channels: payload.channels,
        mail: payload.mail,
      };
    },
  },
  ...INBOX_SOURCES.map((source) => ({
    ...source,
    decode: (data: Record<string, unknown> | undefined | null) => {
      const inbox = source.decode(data);
      return inbox ? { inbox } : undefined;
    },
  })),
];

type UnreadOptions = {
  client: Accessor<Client>;
  enabled: Accessor<boolean>;
  /** Subscribes to transport reconnects, after which changes may be missed. */
  onReconnected: (listener: () => void) => () => void;
  /** A number in [0, 1) that spreads resubscribes apart. */
  random?: () => number;
};

/**
 * The latest counts of `sources`, kept live.
 *
 * The server sends the current counts when the stream opens and again each
 * time they change, so there is nothing to read first and nothing to merge:
 * the latest payload is the answer. A stream that errors, or a transport
 * that reconnects, may have missed a change; opening the stream again
 * fetches the counts afresh. Streams that keep erroring are opened again
 * after a growing, jittered wait (`resubscribeDelay`).
 *
 * The web app can go live before the new server tasks serve, and a server
 * can be rolled back under it. One that refuses a source is asked the next,
 * until the next time the stream opens.
 *
 * `latest` holds the counts each client delivered. urql shares one
 * subscription among every reader of it on a client and replays nothing to
 * a reader that joins later, so a reader mounted after the stream opened
 * would wait for the next change; it starts from these instead.
 */
function createUnread<T extends object>(
  options: UnreadOptions,
  sources: readonly Source<T>[],
  latest: WeakMap<Client, T>
): Accessor<T | undefined> {
  const [counts, setCounts] = createSignal<T>();

  const follow = (client: Client) => {
    let retry: ReturnType<typeof setTimeout> | undefined;
    let stopStream: (() => void) | undefined;
    // Streams that errored in a row. A stream that stayed open for the
    // longest wait ends the run; a first payload does not, because a
    // stream sends one as soon as it opens.
    let failures = 0;
    let openedAt = 0;

    const openStream = (index: number) => {
      const source = sources[index];
      const { unsubscribe } = pipe(
        client.subscription(source.document, {}),
        subscribe((result) => {
          if (result.error) {
            if (index + 1 < sources.length && source.refused(result.error)) {
              // Before the refused stream goes: it can be the last one
              // holding the socket open, and a new socket counts as a
              // reconnect, which would ask the refused way again.
              openStream(index + 1);
              unsubscribe();
              return;
            }
            unsubscribe();
            if (Date.now() - openedAt >= RESUBSCRIBE_DELAY_MAX_MS) failures = 0;
            failures += 1;
            retry = setTimeout(
              startStream,
              resubscribeDelay(failures, options.random)
            );
            return;
          }
          const next = source.decode(result.data);
          if (!next) return;
          latest.set(client, next);
          setCounts(() => next);
        })
      );
      stopStream = unsubscribe;
    };
    const startStream = () => {
      clearTimeout(retry);
      stopStream?.();
      openedAt = Date.now();
      openStream(0);
    };

    startStream();
    const stopListening = options.onReconnected(startStream);

    return () => {
      clearTimeout(retry);
      stopStream?.();
      stopListening();
    };
  };

  createEffect(
    on([options.enabled, options.client], ([enabled, client]) => {
      // Counts belong to the session that read them.
      setCounts(undefined);
      if (!enabled) {
        latest.delete(client);
        return;
      }
      const known = latest.get(client);
      setCounts(() => known);
      onCleanup(follow(client));
    })
  );

  return counts;
}

const latestInbox = new WeakMap<Client, readonly InboxUnreadCount[]>();
const latestNavigation = new WeakMap<Client, NavigationUnreadCounts>();

/**
 * The unread rows of the viewer's whole inbox by kind, kept live. The
 * navigation reads `createNavigationUnread`; this stays as the reader of the
 * stream every deployed server has, which the navigation falls back to.
 */
export function createInboxUnread(
  options: UnreadOptions
): Accessor<readonly InboxUnreadCount[] | undefined> {
  return createUnread(options, INBOX_SOURCES, latestInbox);
}

/**
 * What the navigation shows as unread beside Notifications, Channels and
 * Mail, kept live on one stream: a change on this device or another arrives
 * as one payload holding every count.
 */
export function createNavigationUnread(
  options: UnreadOptions
): Accessor<NavigationUnreadCounts | undefined> {
  return createUnread(options, NAVIGATION_SOURCES, latestNavigation);
}
