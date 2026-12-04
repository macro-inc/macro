import { SERVER_HOSTS } from '@core/constant/servers';
import { queryOptions } from '@tanstack/solid-query';
import type { Result } from 'neverthrow';
import type { RequestFailure } from '../context/agent-requests-context';
import type { ApprovalRequestState } from '../core/approval';
import { decodeApprovalRequestState } from './decode';
import { agentRequestKeys } from './keys';
import {
  createStateRoutes,
  type RequestScope,
  requestPath,
} from './state-routes';

/** Approval requests, as the viewer sees them. */
export type ApprovalRequestClient = {
  state(
    requestId: string
  ): Promise<Result<ApprovalRequestState, RequestFailure>>;
  approve(
    requestId: string
  ): Promise<Result<ApprovalRequestState, RequestFailure>>;
  decline(
    requestId: string
  ): Promise<Result<ApprovalRequestState, RequestFailure>>;
};

/**
 * Document storage's approval request routes. Approving or declining sends no
 * body: the request names what the agent will do.
 */
export function createApprovalRequestClient(
  scope: RequestScope
): ApprovalRequestClient {
  const routes = createStateRoutes({
    root: `${SERVER_HOSTS['document-storage-service']}/agent-requests/approvals`,
    headers: {},
    scope,
    decode: decodeApprovalRequestState,
  });
  return {
    state: (requestId) =>
      routes.call(
        'agent_requests.approval_state',
        requestId,
        requestPath(requestId),
        'GET'
      ),
    approve: (requestId) =>
      routes.call(
        'agent_requests.approve',
        requestId,
        `${requestPath(requestId)}/approve`,
        'POST',
        {}
      ),
    decline: (requestId) =>
      routes.call(
        'agent_requests.approval_decline',
        requestId,
        `${requestPath(requestId)}/decline`,
        'POST',
        {}
      ),
  };
}

/** An approval's live state; any failure rejects, and the card reads it as unavailable. */
export function approvalRequestQueryOptions(
  scopeKey: string,
  client: Pick<ApprovalRequestClient, 'state'>,
  requestId: string
) {
  return queryOptions({
    queryKey: agentRequestKeys.approval(scopeKey, requestId).queryKey,
    queryFn: async () => {
      const result = await client.state(requestId);
      if (result.isOk()) return result.value;
      return Promise.reject(new Error(result.error));
    },
    retry: false,
  });
}
