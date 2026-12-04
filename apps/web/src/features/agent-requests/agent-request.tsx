import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { UserIcon } from '@core/component/UserIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { isCurrentQueryAccount } from '@queries/auth/account-scope';
import { useQueryAccount } from '@queries/auth/use-query-account';
import { getBotDisplayName } from '@queries/messages/message-sender';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { useQuery, useQueryClient } from '@tanstack/solid-query';
import { err, ok, type Result } from 'neverthrow';
import { createMemo, onCleanup, Show } from 'solid-js';
import { createPasswordSource } from '../passwords/queries/source';
import { readVaultList } from '../passwords/queries/vault-metadata';
import {
  type AgentRequestsContext,
  AgentRequestsProvider,
  type Read,
  type RequestFailure,
} from './context/agent-requests-context';
import type { AgentRequestEvent, CredentialRequestState } from './core/request';
import {
  agentRequestKeys,
  createCredentialRequestClient,
  credentialRequestQueryOptions,
} from './queries/credential-requests';
import {
  createItemNameQuery,
  createPickerItemsQuery,
} from './queries/vault-items';
import { AgentRequestCard } from './views/agent-request-card';
import { MobileAgentRequestCard } from './views/mobile/agent-request-card';

function displayName(userId: string): string {
  return (
    getBotDisplayName(userId) ||
    getDisplayName(tryMacroId(userId)) ||
    t('agentRequests.someone')
  );
}

function read<T>(query: {
  isPending: boolean;
  isError: boolean;
  data: T | undefined;
}): Read<T> {
  if (query.isPending) return { t: 'loading' };
  if (query.isError || query.data === undefined) return { t: 'failed' };
  return { t: 'ready', value: query.data };
}

/**
 * The viewer's vault scope, keyed as Passwords keys it (account, sign-in
 * session and team).
 */
function useViewerScope() {
  const account = useQueryAccount();
  const team = useCurrentTeamQuery();
  return createMemo(
    () => {
      const viewer = account();
      const teamId = team.isPending ? undefined : team.data?.team.id;
      return viewer && teamId
        ? {
            account: viewer,
            teamId,
            key: `${viewer.userId}:${viewer.session}:${teamId}`,
          }
        : undefined;
    },
    undefined,
    { equals: (previous, next) => previous?.key === next?.key }
  );
}

type ViewerScope = NonNullable<ReturnType<ReturnType<typeof useViewerScope>>>;

/** The app's capabilities for one viewer; ends with that viewer. */
function createAppAgentRequestsContext(
  scope: ViewerScope
): AgentRequestsContext {
  const queryClient = useQueryClient();
  const viewer = new AbortController();
  onCleanup(() => viewer.abort());
  const source = {
    isCurrent: () => isCurrentQueryAccount(scope.account),
    signal: viewer.signal,
  };
  const requests = createCredentialRequestClient(scope.teamId, source);
  const vault = createPasswordSource(scope.teamId, source);
  const stateKey = (requestId: string) =>
    agentRequestKeys.state(scope.key, requestId).queryKey;
  // The answer's state replaces the card's; a request someone settled
  // meanwhile is read again, so the card shows how.
  const settle = (
    requestId: string,
    result: Result<CredentialRequestState, RequestFailure>
  ) => {
    if (result.isOk())
      queryClient.setQueryData(stateKey(requestId), result.value);
    else if (result.error === 'conflict')
      fireAndForget(
        queryClient.invalidateQueries({ queryKey: stateKey(requestId) }),
        'agent-requests.reread'
      );
  };
  return {
    createRequestState(requestId) {
      const query = useQuery(() =>
        credentialRequestQueryOptions(scope.key, requests, requestId())
      );
      return () => read(query);
    },
    // A team's vault id is its team's id.
    createPickerItems: (query) =>
      createPickerItemsQuery(getGraphqlSoupClient(), scope.teamId, query),
    createItemName: (itemId) =>
      createItemNameQuery(getGraphqlSoupClient(), scope.teamId, itemId),
    async answer(requestId, itemId) {
      const result = await requests.answer(requestId, itemId);
      settle(requestId, result);
      return result;
    },
    async decline(requestId) {
      const result = await requests.decline(requestId);
      settle(requestId, result);
      return result;
    },
    async createItem(draft, operationId) {
      const saved = await vault.save(undefined, undefined, draft, operationId);
      if (saved.isErr()) return err('failed' as const);
      // The save answered over REST: put the new item's metadata in the
      // cache, and read the vault list for its new member, which the live
      // updates would bring only while they are connected.
      await readVaultList(getGraphqlSoupClient(), scope.teamId);
      return ok({ id: saved.value.id, name: saved.value.name });
    },
    async setTotp(itemId, key) {
      return (await vault.setTotp(itemId, key)).mapErr(() => 'failed' as const);
    },
    async loadLogo(domain) {
      return (await vault.logo(domain)).unwrapOr(undefined);
    },
    // The viewer reads as "you", never as their own address.
    displayName: (userId) =>
      userId === scope.account.userId
        ? t('agentRequests.you')
        : displayName(userId),
    agentFace: (userId) => <UserIcon id={userId} size="fill" />,
    showFailure: (message) => {
      toast.failure(message);
    },
    now: () => Date.now(),
  };
}

/**
 * Before the viewer's team is known, or without one, there is no vault to
 * answer from: the card shows the request, waiting, at its final height.
 */
function createWaitingContext(): AgentRequestsContext {
  const loading = (): Read<never> => ({ t: 'loading' });
  return {
    createRequestState: () => loading,
    createPickerItems: () => loading,
    createItemName: () => () => undefined,
    answer: async () => err('failed'),
    decline: async () => err('failed'),
    createItem: async () => err('failed'),
    setTotp: async () => err('failed'),
    loadLogo: async () => undefined,
    displayName,
    agentFace: (userId) => <UserIcon id={userId} size="fill" />,
    showFailure: () => undefined,
    now: () => Date.now(),
  };
}

function RequestCardEntry(props: {
  eventId: string;
  request: AgentRequestEvent;
}) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <AgentRequestCard eventId={props.eventId} request={props.request} />
      }
    >
      <MobileAgentRequestCard eventId={props.eventId} request={props.request} />
    </Show>
  );
}

/**
 * An agent's request in a channel timeline, answered from the viewer's team
 * vault.
 */
export function AgentRequestActivity(props: {
  eventId: string;
  request: AgentRequestEvent;
}) {
  const scope = useViewerScope();
  return (
    <Show
      when={scope()}
      keyed
      fallback={
        <AgentRequestsProvider value={createWaitingContext()}>
          <RequestCardEntry eventId={props.eventId} request={props.request} />
        </AgentRequestsProvider>
      }
    >
      {(current) => (
        <AgentRequestsProvider value={createAppAgentRequestsContext(current)}>
          <RequestCardEntry eventId={props.eventId} request={props.request} />
        </AgentRequestsProvider>
      )}
    </Show>
  );
}
