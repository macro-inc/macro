import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import { createQueryKeys } from '@lukemorales/query-key-factory';
import { Telemetry } from '@macro-inc/observability';
import { queryOptions } from '@tanstack/solid-query';
import { err, ok, type Result } from 'neverthrow';
import { match } from 'ts-pattern';
import type { RequestFailure } from '../context/agent-requests-context';
import type { CredentialRequestState } from '../core/request';
import { decodeCredentialRequestState } from './decode';

/** Keyed by the viewer's account, sign-in session and team, as the vault is. */
export const agentRequestKeys = createQueryKeys('agentRequests', {
  state: (scope: string, requestId: string) => [scope, requestId],
});

/** One team's credential requests, as the viewer sees them. */
export type CredentialRequestClient = {
  state(
    requestId: string
  ): Promise<Result<CredentialRequestState, RequestFailure>>;
  answer(
    requestId: string,
    itemId: string
  ): Promise<Result<CredentialRequestState, RequestFailure>>;
  decline(
    requestId: string
  ): Promise<Result<CredentialRequestState, RequestFailure>>;
};

/** The viewer the client serves; `signal` aborts when that viewer changes. */
export type CredentialRequestScope = {
  isCurrent: () => boolean;
  signal: AbortSignal;
};

/**
 * The passwords service's credential request routes, under the same auth and
 * request header as the vault's other routes. Bodies carry item ids only.
 */
export function createCredentialRequestClient(
  teamId: string,
  scope: CredentialRequestScope
): CredentialRequestClient {
  const isCurrent = () => !scope.signal.aborted && scope.isCurrent();
  const root = `${SERVER_HOSTS['document-storage-service']}/passwords/teams/${encodeURIComponent(teamId)}/credential-requests`;
  async function request(
    path: string,
    method: 'GET' | 'POST',
    body?: object
  ): Promise<Result<CredentialRequestState, RequestFailure>> {
    if (!isCurrent()) return err('failed');
    const response = await fetchWithToken<Record<string, unknown>>(
      `${root}${path}`,
      {
        method,
        headers: {
          'Content-Type': 'application/json',
          'X-Macro-Passwords': '1',
        },
        body: body ? JSON.stringify(body) : undefined,
        signal: scope.signal,
        retry: { maxTries: 1 },
      }
    );
    if (!isCurrent()) return err('failed');
    if (response.isErr())
      return err(
        match(response.error[0]?.code)
          .returnType<RequestFailure>()
          .with('FORBIDDEN', () => 'forbidden')
          .with('NOT_FOUND', 'GONE', () => 'gone')
          .with('CONFLICT', () => 'conflict')
          .otherwise(() => 'failed')
      );
    const state = decodeCredentialRequestState(response.value);
    return state ? ok(state) : err('failed');
  }
  function spanned(
    name: string,
    requestId: string,
    work: () => Promise<Result<CredentialRequestState, RequestFailure>>
  ) {
    return Telemetry.span(name, async (span) => {
      span.setAttr('agent_requests.request_id', requestId);
      const result = await work();
      if (result.isErr()) {
        span.setAttr('agent_requests.failure', result.error);
        span.error(`${name} failed`);
      } else {
        span.setAttr('agent_requests.status', result.value.status);
      }
      return result;
    });
  }
  const id = (requestId: string) => `/${encodeURIComponent(requestId)}`;
  return {
    state: (requestId) =>
      spanned('agent_requests.state', requestId, () =>
        request(id(requestId), 'GET')
      ),
    answer: (requestId, itemId) =>
      spanned('agent_requests.answer', requestId, () =>
        request(`${id(requestId)}/answer`, 'POST', { itemId })
      ),
    decline: (requestId) =>
      spanned('agent_requests.decline', requestId, () =>
        request(`${id(requestId)}/decline`, 'POST', {})
      ),
  };
}

/** A request's live state; any failure rejects, and the card reads it as unavailable. */
export function credentialRequestQueryOptions(
  scopeKey: string,
  client: Pick<CredentialRequestClient, 'state'>,
  requestId: string
) {
  return queryOptions({
    queryKey: agentRequestKeys.state(scopeKey, requestId).queryKey,
    queryFn: async () => {
      const result = await client.state(requestId);
      if (result.isOk()) return result.value;
      return Promise.reject(new Error(result.error));
    },
    retry: false,
  });
}
