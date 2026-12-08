import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import { type Span, Telemetry } from '@macro-inc/observability';
import { MailAccountsDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { createRequest } from '@urql/core';
import { type Accessor, createMemo } from 'solid-js';
import { createLiveQuery } from '../../graphql-cache/solid/create-live-query';
import { useQueryAccount } from '../auth/use-query-account';
import { queryClient } from '../client';
import { confirmedInboxRemovalIds } from './link-removal';

/** Reconcile account edits with mounted composers and the durable catalog. */
export function refreshMailAccounts(
  parentSpan?: Span,
  options: { afterPending?: boolean } = {}
): Promise<void> {
  const refresh = async (span: Span) => {
    try {
      const client = getGraphqlSoupClient();
      const isCurrent = captureQueryAuthorization();
      const operation = client.createRequestOperation(
        'query',
        createRequest(MailAccountsDocument, {}),
        {
          requestPolicy: 'network-only',
          ...(options.afterPending && { allowOfflineFallback: false }),
        }
      );
      const fetch = operation.context.fetch;
      // urql schedules the transport later. Re-enter the refresh context at
      // dispatch, retaining the client's configured authentication/cache host.
      const read = () =>
        client
          .executeRequestOperation({
            ...operation,
            context: {
              ...operation.context,
              ...(fetch && {
                fetch: (input: RequestInfo | URL, init?: RequestInit) =>
                  span.run(() => fetch(input, init)),
              }),
            },
          })
          .toPromise();
      if (options.afterPending) {
        // urql can join a pre-removal request even with network-only. Drain
        // that result and its write before issuing the completion read.
        const pending = await read();
        const metadata = normalizedCacheResultMetadata(pending);
        if (metadata?.source === 'live-network') {
          try {
            await metadata.persistence;
          } catch (error) {
            Telemetry.error(error);
          }
        }
        if (!isCurrent() || client !== getGraphqlSoupClient()) return;
      }
      const result = await read();
      // A nullable sendAs error must not discard healthy inboxes or their aliases.
      if (!result.data)
        throw (
          result.error ?? new Error('Mail accounts refresh returned no data')
        );
      const metadata = normalizedCacheResultMetadata(result);
      if (metadata?.source === 'live-network') await metadata.persistence;
    } catch (error) {
      span.error('Mail account refresh failed');
      throw error;
    }
  };
  return parentSpan
    ? parentSpan.span('email.settings.refresh', refresh)
    : Telemetry.span('email.settings.refresh', refresh);
}

/** One identity-scoped GraphQL catalog for inboxes and their verified senders.
 * Alias failures are per inbox; a partial response still exposes healthy accounts.
 * An inbox being removed is not in `links`, so nothing sends from or picks it;
 * `removing` lists it for account lists that show its removal. */
export function useMailAccountsQuery(enabled: Accessor<boolean> = () => true) {
  const account = useQueryAccount();
  const query = createLiveQuery(
    MailAccountsDocument,
    () => ({}),
    () => ({
      enabled: enabled(),
      client: getGraphqlSoupClient(),
      requestPolicy: 'cache-and-network' as const,
      select: (data) => data.user.emailLinks,
    })
  );
  // Local confirmation must also hide an inbox when an older server or cached
  // catalog still reports it as usable. This projection adds no cache reads.
  const data = createMemo(() => {
    const links = query.data;
    if (!links) return undefined;
    const confirmed = confirmedInboxRemovalIds(queryClient, account());
    return {
      removing: links
        .filter(
          (link) => link.syncStatus === 'REMOVING' || confirmed.has(link.id)
        )
        .map((link) => ({
          id: link.id,
          email_address: link.emailAddress,
          photo_url: link.photoUrl,
        })),
      links: links
        .filter(
          (link) => link.syncStatus !== 'REMOVING' && !confirmed.has(link.id)
        )
        .map((link) => ({
          id: link.id,
          email_address: link.emailAddress,
          provider: link.provider,
          photo_url: link.photoUrl,
          macro_id: link.macroId,
          is_primary: link.isPrimary,
          needs_reauth: link.needsReauth,
          draft_is_signal: link.draftIsSignal,
          sender_name: link.senderName ?? undefined,
          sendAs:
            link.sendAs?.map((sender) => ({
              email_address: sender.emailAddress,
              displayName: sender.displayName ?? undefined,
            })) ?? null,
          settings: {
            signature: link.settings.signature,
            signature_on_replies_forwards:
              link.settings.signatureOnRepliesForwards,
          },
        })),
    };
  });
  return {
    get isPending() {
      return !data() && query.isLoading;
    },
    get isError() {
      return !data() && !!query.error;
    },
    get isSuccess() {
      return !!data();
    },
    get data() {
      return data();
    },
  };
}
