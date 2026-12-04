import { createUrqlInfiniteQuery } from '@app/lib/urql-solid/create-urql-infinite-query';
import { fireAndForget } from '@core/util/fireAndForget';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import {
  TeamAgentMailboxDocument,
  type TeamAgentMailboxQuery,
  type TeamAgentMailboxQueryVariables,
  TeamAgentMailMessageDocument,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { type Accessor, createEffect, createMemo, onCleanup } from 'solid-js';
import {
  mailboxSetupPollMs,
  type TeamAgentMailbox,
  teamAgentMail,
  teamAgentMailbox,
} from './mail-model';

function mailboxVariables(
  agentId: string,
  after: string | null
): TeamAgentMailboxQueryVariables {
  return { agentId, after };
}

/**
 * An agent teammate's mailbox and its mail, newest first, for its team's
 * owner and admins: the first page live from the cache, older pages added
 * by `fetchNextPage`. While the mailbox has no address its first page is
 * read again on the setup's cadence. `readLatest` reads the first page from
 * the server; a pushed message the list does not hold yet goes through it.
 */
export function useTeamAgentMailbox(agentUserId: Accessor<string>) {
  const client = createMemo(() => getGraphqlSoupClient());
  const query = createUrqlInfiniteQuery<
    TeamAgentMailboxQuery,
    TeamAgentMailboxQueryVariables,
    string | null,
    TeamAgentMailbox | null
  >(() => {
    const agentId = agentUserId();
    return {
      query: TeamAgentMailboxDocument,
      client: client(),
      initialPageParam: null,
      variables: (after) => mailboxVariables(agentId, after),
      getNextPageParam: (page) =>
        page.user.teamAgentMailbox?.messages.nextCursor ?? undefined,
      requestPolicy: 'cache-and-network',
      keepPreviousData: false,
      select: ({ pages }) => teamAgentMailbox(pages),
    };
  });
  const readLatest = () =>
    query.refetch({ requestPolicy: 'network-only', scope: 'first-page' });
  createEffect(() => {
    const every = mailboxSetupPollMs(query.data);
    if (every === undefined) return;
    const timer = setInterval(
      () => fireAndForget(readLatest(), 'team-agent-mailbox-setup'),
      every
    );
    onCleanup(() => clearInterval(timer));
  });
  return { query, readLatest };
}

/**
 * One message of an agent teammate's mail by its GraphQL `id`, with its
 * bodies. Null once it is gone: a queued send that went out is a new
 * message.
 */
export function useTeamAgentMailMessage(messageId: Accessor<string>) {
  const client = createMemo(() => getGraphqlSoupClient());
  return createLiveQuery(
    TeamAgentMailMessageDocument,
    () => (messageId() ? { id: messageId() } : undefined),
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      keepPreviousData: false,
      select: (data) => {
        const message = data.user.teamAgentMailMessage;
        return message ? teamAgentMail(message) : null;
      },
    })
  );
}

/** Puts the mailbox's first page in the cache, so the Mail pane opens on it. */
export function warmTeamAgentMailbox(agentUserId: string) {
  fireAndForget(
    getGraphqlSoupClient()
      .query(TeamAgentMailboxDocument, mailboxVariables(agentUserId, null), {
        requestPolicy: 'cache-first',
      })
      .toPromise(),
    'team-agent-mailbox-warm'
  );
}
