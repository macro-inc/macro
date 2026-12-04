import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import { statusError } from '@core/util/safeFetch';
import { sleep } from '@core/util/sleep';
import { Telemetry } from '@macro-inc/observability';
import type { PasswordAgentAccessRequestPage } from '@service-storage/generated/schemas/passwordAgentAccessRequestPage';
import type { PasswordAgentAccessRequestState } from '@service-storage/generated/schemas/passwordAgentAccessRequestState';
import { PasswordAgentErrorCode } from '@service-storage/generated/schemas/passwordAgentErrorCode';
import type { PasswordAgentItemAccess } from '@service-storage/generated/schemas/passwordAgentItemAccess';
import type { PasswordAgentResolveRequest } from '@service-storage/generated/schemas/passwordAgentResolveRequest';
import type { PasswordAgentRevokeBody } from '@service-storage/generated/schemas/passwordAgentRevokeBody';
import { type QueryClient, queryOptions } from '@tanstack/solid-query';
import { err, ok, type Result } from 'neverthrow';
import { match } from 'ts-pattern';
import { passwordKeys } from './keys';
import { BUSY_RETRIES, busyDelay, type PasswordSourceScope } from './source';

/**
 * `unavailable`: the agent vault is off for this team or the item is gone, so
 * nothing is shown. `stale`: the request or grant changed since it was read.
 */
export type AgentRequestFailure =
  | 'unavailable'
  | 'stale'
  | 'forbidden'
  | 'failed';
type AgentRequestResult<T> = Promise<Result<T, AgentRequestFailure>>;

/** Human review of agent access to one team's items. */
export type AgentRequestSource = {
  /** Every agent with a request or grant on the item, one state each. */
  forItem(
    itemId: string
  ): AgentRequestResult<PasswordAgentAccessRequestState[]>;
  /** One agent's requests and access on every item the viewer may manage. */
  forAgent(
    agentAccountId: string
  ): AgentRequestResult<PasswordAgentAccessRequestState[]>;
  resolve(
    itemId: string,
    requestId: string,
    decision: PasswordAgentResolveRequest
  ): AgentRequestResult<PasswordAgentAccessRequestState>;
  revoke(
    itemId: string,
    agentAccountId: string,
    body: PasswordAgentRevokeBody
  ): AgentRequestResult<PasswordAgentItemAccess>;
};

/** Cached callbacks capture only the resolved scope, source and item. */
export function agentRequestsQueryOptions(
  scopeKey: string,
  source: AgentRequestSource,
  itemId: string
) {
  return queryOptions({
    queryKey: passwordKeys.agentRequests(scopeKey, itemId).queryKey,
    queryFn: async () => {
      const result = await source.forItem(itemId);
      // Off, gone or not reviewable: nothing to show.
      if (result.isErr())
        return result.error === 'failed' ? Promise.reject(result.error) : [];
      return result.value;
    },
  });
}

/** One agent's states across the team's items, for its teammate sidebar. */
export function agentAccessQueryOptions(
  scopeKey: string,
  source: AgentRequestSource,
  agentAccountId: string
) {
  return queryOptions({
    queryKey: passwordKeys.agentAccess(scopeKey, agentAccountId).queryKey,
    queryFn: async () => {
      const result = await source.forAgent(agentAccountId);
      // Off or not reviewable: nothing to show.
      if (result.isErr())
        return result.error === 'failed' ? Promise.reject(result.error) : [];
      return result.value;
    },
  });
}

/**
 * Rereads both lists of agent access states, in the scope `scopeKey` names
 * or, without one, in every scope: an item's agents (Passwords) and an
 * agent's items (its teammate sidebar).
 */
export function invalidateAgentAccessStates(
  queryClient: QueryClient,
  scopeKey?: string
) {
  const scope = scopeKey === undefined ? [] : [scopeKey];
  return Promise.all([
    queryClient.invalidateQueries({
      queryKey: [...passwordKeys.agentRequests._def, ...scope],
    }),
    queryClient.invalidateQueries({
      queryKey: [...passwordKeys.agentAccess._def, ...scope],
    }),
  ]);
}

const PAGE_LIMIT = 100;
/** One item has a handful of agents; this only bounds a misbehaving cursor. */
const MAX_PAGES = 10;

export function createAgentRequestSource(
  teamId: string,
  scope: PasswordSourceScope
): AgentRequestSource {
  const isCurrent = () => !scope.signal.aborted && scope.isCurrent();
  const root = `${SERVER_HOSTS['document-storage-service']}/passwords/teams/${encodeURIComponent(teamId)}`;
  async function request<T extends object>(
    path: string,
    method: 'GET' | 'POST',
    body?: object
  ): AgentRequestResult<T> {
    const payload = body ? JSON.stringify(body) : undefined;
    for (let retries = 0; ; retries++) {
      if (!isCurrent()) return err('failed');
      const response = await fetchWithToken<T, PasswordAgentErrorCode>(
        `${root}${path}`,
        {
          method,
          headers: {
            'Content-Type': 'application/json',
            'X-Macro-Passwords': '1',
          },
          body: payload,
          signal: scope.signal,
          retry: { maxTries: 1 },
          // A 409 is either a changed revision or a busy vault; only the body says which.
          errorResponseHandler: async (response) => {
            const fallback = statusError(response.status);
            if (response.status !== 409) return fallback;
            const failure: unknown = await response
              .json()
              .catch(() => undefined);
            if (!failure || typeof failure !== 'object' || !('code' in failure))
              return fallback;
            const code = Object.values(PasswordAgentErrorCode).find(
              (code) => code === failure.code
            );
            return code ? { code, message: code } : fallback;
          },
        }
      );
      if (!isCurrent()) return err('failed');
      if (
        response.isErr() &&
        retries < BUSY_RETRIES &&
        response.error.some(
          (error) => error.code === PasswordAgentErrorCode.vault_busy
        )
      ) {
        await sleep(busyDelay(retries));
        continue;
      }
      return response.mapErr((errors) =>
        match(errors[0]?.code)
          .returnType<AgentRequestFailure>()
          .with('NOT_FOUND', () => 'unavailable')
          .with(
            PasswordAgentErrorCode.version_conflict,
            'CONFLICT',
            () => 'stale'
          )
          .with('FORBIDDEN', () => 'forbidden')
          .otherwise(() => 'failed')
      );
    }
  }
  async function listPages(
    filter: Record<string, string>
  ): AgentRequestResult<PasswordAgentAccessRequestState[]> {
    const states: PasswordAgentAccessRequestState[] = [];
    let cursor: string | null = null;
    for (let page = 0; page < MAX_PAGES; page++) {
      const query = new URLSearchParams({
        ...filter,
        limit: String(PAGE_LIMIT),
      });
      if (cursor) query.set('cursor', cursor);
      const result = await request<PasswordAgentAccessRequestPage>(
        `/agent-access-requests?${query}`,
        'GET'
      );
      if (result.isErr()) return err(result.error);
      states.push(...result.value.requests);
      cursor = result.value.nextCursor ?? null;
      if (!cursor) return ok(states);
    }
    return ok(states);
  }
  return {
    forItem(itemId) {
      return Telemetry.span('passwords.agent_requests.list', async (span) => {
        span.setAttr('passwords.item_id', itemId);
        return listPages({ itemId });
      });
    },
    forAgent(agentAccountId) {
      return Telemetry.span(
        'passwords.agent_requests.list_agent',
        async (span) => {
          span.setAttr('passwords.agent_account_id', agentAccountId);
          return listPages({ agentAccountId });
        }
      );
    },
    resolve(itemId, requestId, decision) {
      return Telemetry.span(
        'passwords.agent_requests.resolve',
        async (span) => {
          span.setAttr('passwords.item_id', itemId);
          span.setAttr('passwords.request_id', requestId);
          span.setAttr('passwords.decision', decision.decision);
          return request<PasswordAgentAccessRequestState>(
            `/items/${encodeURIComponent(itemId)}/agent-access-requests/${encodeURIComponent(requestId)}/resolve`,
            'POST',
            decision
          );
        }
      );
    },
    revoke(itemId, agentAccountId, body) {
      return Telemetry.span('passwords.agent_requests.revoke', async (span) => {
        span.setAttr('passwords.item_id', itemId);
        span.setAttr('passwords.revoke_scope', body.scope);
        return request<PasswordAgentItemAccess>(
          `/items/${encodeURIComponent(itemId)}/agents/${encodeURIComponent(agentAccountId)}/revoke`,
          'POST',
          body
        );
      });
    },
  };
}
