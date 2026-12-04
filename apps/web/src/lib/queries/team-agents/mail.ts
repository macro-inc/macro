import { createUrqlInfiniteQuery } from '@app/lib/urql-solid/create-urql-infinite-query';
import { fireAndForget } from '@core/util/fireAndForget';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import {
  TeamAgentMailboxDocument,
  type TeamAgentMailboxQuery,
  type TeamAgentMailboxQueryVariables,
  TeamAgentMailMessageDocument,
  TeamAgentMailUpdatesDocument,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import type { Client } from '@urql/core';
import {
  type Accessor,
  createComputed,
  createEffect,
  createMemo,
  on,
  onCleanup,
} from 'solid-js';
import { onEnd, pipe, subscribe } from 'wonka';
import {
  hasUnlistedMessage,
  mailboxSetupPollMs,
  mailUpdatesEndedForGood,
  resubscribeDelayMs,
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

type MailFollower = {
  /** The ids of the messages the list shows. */
  listed: () => ReadonlySet<string>;
  /** Reads the first page from the server. */
  readLatest: () => void;
  /** Reads every loaded page from the server. */
  readAll: () => void;
};

/**
 * Follows `teamAgentMailUpdates` for one agent until stopped. The cache
 * applies each payload (a message is normalized over its record, a deletion
 * removes it); a message the list does not show reads the first page again.
 * A retryable end reopens with backoff and reads every loaded page again,
 * since the server replays nothing; `NOT_FOUND` (the viewer lost access)
 * stops it.
 */
function followTeamAgentMail(
  client: Client,
  agentId: string,
  follower: MailFollower
): () => void {
  let stopped = false;
  let failures = 0;
  let unsubscribe: (() => void) | undefined;
  let reopen: ReturnType<typeof setTimeout> | undefined;

  const open = () => {
    let ended = false;
    const end = (forGood: boolean) => {
      if (ended || stopped) return;
      ended = true;
      if (forGood) {
        stopped = true;
        return;
      }
      const delay = resubscribeDelayMs(failures);
      failures += 1;
      // Reopened from a timer, never inside the ending source's callback.
      reopen = setTimeout(() => {
        reopen = undefined;
        unsubscribe?.();
        if (stopped) return;
        open();
        follower.readAll();
      }, delay);
    };
    ({ unsubscribe } = pipe(
      client.subscription(TeamAgentMailUpdatesDocument, { agentId }),
      onEnd(() => end(false)),
      subscribe((result) => {
        if (ended) return;
        if (result.error) {
          end(mailUpdatesEndedForGood(result.error));
          return;
        }
        const updates = result.data?.teamAgentMailUpdates;
        if (!updates || updates.length === 0) return;
        failures = 0;
        if (hasUnlistedMessage(updates, follower.listed()))
          follower.readLatest();
      })
    ));
  };
  open();

  return () => {
    stopped = true;
    clearTimeout(reopen);
    unsubscribe?.();
  };
}

/**
 * An agent teammate's mailbox and its mail, newest first, for its team's
 * owner and admins: the first page live from the cache, older pages added
 * by `fetchNextPage`. Changes arrive through `teamAgentMailUpdates`, opened
 * before the first read. While the mailbox has no address its first page is
 * read again on the setup's cadence.
 */
export function useTeamAgentMailbox(agentUserId: Accessor<string>) {
  const client = createMemo(() => getGraphqlSoupClient());
  // Declared before the query so the subscription opens before its read.
  let readLatest = () => {};
  let readAll = () => {};
  let listed = (): ReadonlySet<string> => new Set();
  createComputed(
    on([client, agentUserId], ([current, agentId]) => {
      onCleanup(
        followTeamAgentMail(current, agentId, {
          listed: () => listed(),
          readLatest: () => readLatest(),
          readAll: () => readAll(),
        })
      );
    })
  );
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
  const readFirstPage = () =>
    query.refetch({ requestPolicy: 'network-only', scope: 'first-page' });
  readLatest = () => fireAndForget(readFirstPage(), 'team-agent-mail-latest');
  readAll = () =>
    fireAndForget(
      query.refetch({ requestPolicy: 'network-only' }),
      'team-agent-mail-resubscribed'
    );
  listed = () =>
    new Set(query.data?.messages.map((message) => message.id) ?? []);
  createEffect(() => {
    const every = mailboxSetupPollMs(query.data);
    if (every === undefined) return;
    const timer = setInterval(
      () => fireAndForget(readFirstPage(), 'team-agent-mailbox-setup'),
      every
    );
    onCleanup(() => clearInterval(timer));
  });
  return { query };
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
