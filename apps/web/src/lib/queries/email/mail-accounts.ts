import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  MailAccountsDocument,
  type MailAccountsQuery,
  type MailAccountsQueryVariables,
  MailAccountsWithoutAliasSignaturesDocument,
  type MailAccountsWithoutAliasSignaturesQuery,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import {
  type Client,
  type CombinedError,
  createRequest,
  type DocumentInput,
} from '@urql/core';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { createUrqlQuery } from '../../urql-solid/create-urql-query';
import { useQueryAccount } from '../auth/use-query-account';
import { queryClient } from '../client';
import { confirmedInboxRemovalIds } from './link-removal';

type MailAccountsData =
  | MailAccountsQuery
  | MailAccountsWithoutAliasSignaturesQuery;

type MailAccountsRead = DocumentInput<
  MailAccountsData,
  MailAccountsQueryVariables
>;

export type MailAccountLink = MailAccountsData['user']['emailLinks'][number];

const ALIAS_SIGNATURES_REFUSED =
  /(?:Cannot query|Unknown) field ["']aliasSignatures["']/;

/** Whether the server is from before alias signatures. */
const refusesAliasSignatures = (error: CombinedError | null | undefined) =>
  !!error?.graphQLErrors.some(({ message }) =>
    ALIAS_SIGNATURES_REFUSED.test(message)
  );

/**
 * Clients whose server refused alias signatures. The web app can go live
 * before the new server tasks serve, and a server can be rolled back under
 * it: such a client reads the accounts without them, so every alias sends
 * its inbox's signature, until the next sign-in or page load.
 */
const serversWithoutAliasSignatures = new WeakSet<Client>();

const mailAccountsDocument = (
  client: Client,
  refused = serversWithoutAliasSignatures.has(client)
): MailAccountsRead =>
  refused ? MailAccountsWithoutAliasSignaturesDocument : MailAccountsDocument;

/** An inbox as account lists and composers read it. */
export function toMailAccount(link: MailAccountLink) {
  return {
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
      signature_on_replies_forwards: link.settings.signatureOnRepliesForwards,
      alias_signatures:
        'aliasSignatures' in link
          ? link.aliasSignatures.map((alias) => ({
              email_address: alias.emailAddress,
              signature: alias.signature,
            }))
          : [],
    },
  };
}

/** Reconcile account edits with mounted composers and the durable catalog. */
export function refreshMailAccounts(
  parentSpan?: Span,
  options: { afterPending?: boolean } = {}
): Promise<void> {
  const refresh = async (span: Span) => {
    try {
      const client = getGraphqlSoupClient();
      const isCurrent = captureQueryAuthorization();
      const read = () => {
        const operation = client.createRequestOperation(
          'query',
          createRequest(mailAccountsDocument(client), {}),
          {
            requestPolicy: 'network-only',
            ...(options.afterPending && { allowOfflineFallback: false }),
          }
        );
        const fetch = operation.context.fetch;
        // urql schedules the transport later. Re-enter the refresh context at
        // dispatch, retaining the client's configured authentication/cache host.
        return client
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
      };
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
      let result = await read();
      if (refusesAliasSignatures(result.error)) {
        serversWithoutAliasSignatures.add(client);
        result = await read();
      }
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

/** The viewer's email links, asked again without alias signatures when the
 * server refuses them. */
export function createMailAccountLinksQuery(
  client: Accessor<Client>,
  enabled: Accessor<boolean>
) {
  const [refusedBy, setRefusedBy] = createSignal<Client>();
  return createUrqlQuery<
    MailAccountsData,
    MailAccountsQueryVariables,
    readonly MailAccountLink[]
  >(() => {
    const current = client();
    return {
      query: mailAccountsDocument(
        current,
        refusedBy() === current || serversWithoutAliasSignatures.has(current)
      ),
      variables: {},
      enabled: enabled(),
      client: current,
      requestPolicy: 'cache-and-network',
      select: (data) => data.user.emailLinks,
      onResult: (result) => {
        if (!refusesAliasSignatures(result.error)) return;
        serversWithoutAliasSignatures.add(current);
        setRefusedBy(() => current);
      },
    };
  });
}

/** One identity-scoped GraphQL catalog for inboxes and their verified senders.
 * Alias failures are per inbox; a partial response still exposes healthy accounts.
 * An inbox being removed is not in `links`, so nothing sends from or picks it;
 * `removing` lists it for account lists that show its removal. */
export function useMailAccountsQuery(enabled: Accessor<boolean> = () => true) {
  const account = useQueryAccount();
  const query = createMailAccountLinksQuery(getGraphqlSoupClient, enabled);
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
        .map(toMailAccount),
    };
  });
  // A refusal is followed by the read without alias signatures, not shown.
  const refused = () => refusesAliasSignatures(query.error);
  return {
    get isPending() {
      return !data() && (query.isLoading || refused());
    },
    get isError() {
      return !data() && !!query.error && !refused();
    },
    get isSuccess() {
      return !!data();
    },
    get data() {
      return data();
    },
  };
}
