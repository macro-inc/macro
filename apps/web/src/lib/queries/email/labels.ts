import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import type { UrqlQueryResult } from '@app/lib/urql-solid/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import { WebsocketEvent } from '@macro-inc/collaboration/websocket';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { queryAccountSession } from '@queries/auth/account-scope';
import { ws } from '@service-connection/websocket';
import type { ApiLabel } from '@service-email/generated/schemas/apiLabel';
import {
  EmailUserLabelsDocument,
  type EmailUserLabelsQuery,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import type { OperationResult, RequestPolicy } from '@urql/core';
import { type Accessor, createMemo, createSignal, onCleanup } from 'solid-js';

export type EmailLabelCatalog = { labels: ApiLabel[] };

function toLabelCatalog(data: EmailUserLabelsQuery): EmailLabelCatalog {
  return {
    labels: data.user.emailLabels.map(
      (label): ApiLabel => ({
        id: label.id,
        linkId: label.linkId,
        providerLabelId: label.providerLabelId,
        name: label.name,
        createdAt: label.createdAt,
        type: label.type.toLowerCase() === 'user' ? 'User' : 'System',
        messageListVisibility:
          label.messageListVisibility.toLowerCase() === 'hide'
            ? 'Hide'
            : 'Show',
        labelListVisibility:
          label.labelListVisibility === 'label_hide'
            ? 'LabelHide'
            : label.labelListVisibility === 'label_show_if_unread'
              ? 'LabelShowIfUnread'
              : 'LabelShow',
      })
    ),
  };
}

/** How long a stored server answer stands before a reader that mounts reads
 * the server again, as the TanStack query's `staleTime` did. */
const CATALOG_FRESH_MS = 5 * 60 * 1000;

const ALL_LABELS = {};

type CatalogReader = UrqlQueryResult<EmailLabelCatalog>;

/** The mounted catalog readers. They share one query, so a read through any
 * of them answers all of them. */
const readers = new Set<CatalogReader>();

/** When the cache last stored the server's answer, by login session. */
let storedAt: { session: number; at: number } | undefined;

/** The server's latest answer: only it says whether the cache holds the
 * catalog. */
let latestAnswer: Promise<unknown> | undefined;
/** The login session whose unstored answer was already read again. */
let readAgainIn: number | undefined;

/** Label writes project through the cached catalog, so while the cache does not
 * hold the server's latest answer every reader of that login session shows an
 * error with Retry. */
const [unstoredIn, setUnstoredIn] = createSignal<number>();
const unstored = () => unstoredIn() === queryAccountSession();

const enabledReader = () =>
  [...readers].find((candidate) => candidate.isEnabled);

function readPolicy(): RequestPolicy {
  return storedAt?.session === queryAccountSession() &&
    Date.now() - storedAt.at < CATALOG_FRESH_MS
    ? 'cache-first'
    : 'cache-and-network';
}

function settleAnswer(result: OperationResult) {
  const metadata = normalizedCacheResultMetadata(result);
  if (metadata?.source !== 'live-network' || result.error || !result.data)
    return;
  const answer = metadata.persistence;
  if (answer === latestAnswer) return;
  latestAnswer = answer;
  const session = queryAccountSession();
  fireAndForget(
    (async () => {
      const stored = (await answer) !== undefined;
      if (answer !== latestAnswer) return;
      if (stored) {
        readAgainIn = undefined;
        storedAt = { session, at: Date.now() };
        setUnstoredIn(undefined);
        return;
      }
      storedAt = undefined;
      const reader = enabledReader();
      if (!reader) return;
      if (readAgainIn !== session) {
        // A label write that lands while an answer is being stored also
        // leaves it unstored; the next read stores, as the TanStack query's
        // one retry did.
        readAgainIn = session;
        await readAgain(reader);
      } else {
        setUnstoredIn(session);
      }
    })(),
    'email.labels.catalog'
  );
}

function readAgain(reader: CatalogReader, parent?: TraceContext) {
  return (parent ?? Telemetry.captureContext()).run(() =>
    Telemetry.span('email.labels.refresh', async (span) => {
      try {
        const result = await reader.refetch({
          requestPolicy: 'network-only',
          context: { [TRACE_PARENT_CONTEXT_KEY]: span },
        });
        span.setAttr('email.labels.count', result.data?.labels.length ?? 0);
        if (result.error) span.error(result.error);
      } catch (error) {
        span.error(error);
      }
    })
  );
}

/**
 * Reads the label catalog from the server into the GraphQL cache, which every
 * reader in every tab follows; with no reader mounted, the next one reads it.
 * It never rejects: readers show a failed read themselves, and a label write
 * that succeeded must not look failed.
 */
export function refreshEmailLabels(parent?: TraceContext): Promise<void> {
  storedAt = undefined;
  const reader = enabledReader();
  return reader ? readAgain(reader, parent) : Promise.resolve();
}

let reconnectInstalled = false;

/** A change pushed while the gateway was down reaches no tab, so a reconnect
 * reads the catalog again, as the TanStack `email` root's reconnect refetch
 * did. */
function readAgainOnReconnect() {
  if (reconnectInstalled) return;
  reconnectInstalled = true;
  ws.addEventListener(WebsocketEvent.Reconnect, () =>
    fireAndForget(refreshEmailLabels(), 'email.labels.reconnect')
  );
}

/**
 * The mailbox labels of every inbox the person has connected, read live
 * through the GraphQL cache: a catalog read in any tab reaches every reader.
 * A reader that mounts within five minutes of a stored answer reads the cache
 * alone.
 */
export function useEmailUserLabelsQuery(enabled: Accessor<boolean>) {
  readAgainOnReconnect();
  // Callers derive `enabled` from what someone types, and every change of the
  // query's options sends the read again.
  const on = createMemo(() => enabled());
  const query = createLiveQuery(
    EmailUserLabelsDocument,
    () => (on() ? ALL_LABELS : undefined),
    () => ({
      client: getGraphqlSoupClient(),
      requestPolicy: on() ? readPolicy() : 'cache-and-network',
      select: toLabelCatalog,
      onResult: settleAnswer,
    })
  );
  readers.add(query);
  onCleanup(() => readers.delete(query));
  return {
    get data() {
      return unstored() ? undefined : query.data;
    },
    get isPending() {
      return query.isPending;
    },
    get isLoading() {
      return query.isLoading;
    },
    get isError() {
      return unstored() || query.isError;
    },
    get isSuccess() {
      return !unstored() && query.isSuccess;
    },
    get isFetched() {
      return query.isFetched;
    },
    refetch: () => readAgain(query),
  };
}
