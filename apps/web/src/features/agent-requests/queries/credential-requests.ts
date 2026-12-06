import { SERVER_HOSTS } from '@core/constant/servers';
import { queryOptions } from '@tanstack/solid-query';
import type { Result } from 'neverthrow';
import type { RequestFailure } from '../context/agent-requests-context';
import type { CredentialRequestState } from '../core/request';
import { decodeCredentialRequestState } from './decode';
import { agentRequestKeys } from './keys';
import {
  createStateRoutes,
  type RequestScope,
  requestPath,
} from './state-routes';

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

/**
 * The passwords service's credential request routes, under the same auth and
 * request header as the vault's other routes. Bodies carry item ids only.
 */
export function createCredentialRequestClient(
  teamId: string,
  scope: RequestScope
): CredentialRequestClient {
  const routes = createStateRoutes({
    root: `${SERVER_HOSTS['document-storage-service']}/passwords/teams/${encodeURIComponent(teamId)}/credential-requests`,
    headers: { 'X-Macro-Passwords': '1' },
    scope,
    decode: decodeCredentialRequestState,
  });
  return {
    state: (requestId) =>
      routes.call(
        'agent_requests.state',
        requestId,
        requestPath(requestId),
        'GET'
      ),
    answer: (requestId, itemId) =>
      routes.call(
        'agent_requests.answer',
        requestId,
        `${requestPath(requestId)}/answer`,
        'POST',
        { itemId }
      ),
    decline: (requestId) =>
      routes.call(
        'agent_requests.decline',
        requestId,
        `${requestPath(requestId)}/decline`,
        'POST',
        {}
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
