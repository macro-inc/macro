/**
 * The person's policy API (crate agent_permissions, base `/agent-permissions`
 * on the document storage service, the web's service-storage). Request and
 * response shapes follow its generated OpenAPI schemas
 * (`@service-storage/generated/schemas/agentPermission*`); answers are
 * decoded in `wire.ts`, because the generated zod's `uuid()` refuses Macro's
 * fixed bot ids.
 */

import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { ObjectLike, ResultError } from '@core/util/result';
import type { TraceContext } from '@macro-inc/observability';
import type { AgentPermissionEntryChanges } from '@service-storage/generated/schemas/agentPermissionEntryChanges';
import type { AgentPermissionPolicyChoice } from '@service-storage/generated/schemas/agentPermissionPolicyChoice';
import { err, ok, type Result } from 'neverthrow';
import type { AgentPolicy } from '../core/model';
import type {
  EntriesUpdate,
  PermissionCatalog,
  TableEntry,
} from '../core/policy-table';
import {
  parseAgentPolicy,
  parseCatalog,
  parsePolicyEntries,
  parsePolicyError,
} from './wire';

const BASE = `${SERVER_HOSTS['document-storage-service']}/agent-permissions`;

/** The answer didn't have the expected shape. */
export const POLICY_UNREADABLE = 'POLICY_UNREADABLE';

/**
 * The API's refusals (`AgentPermissionError.code`): `not_found`,
 * `needs_person`, `would_loosen`, `unknown_target`, `invalid`, `internal`.
 */
export type PolicyErrorCode =
  | 'not_found'
  | 'needs_person'
  | 'would_loosen'
  | 'unknown_target'
  | 'invalid'
  | 'internal';

export type PolicyEntriesUpdate = EntriesUpdate;

/** A policy after an edit: `PUT /policies/{policyId}/entries`. */
export type PolicyEntries = {
  policyId: string;
  entries: AgentPolicy['entries'];
};

type PolicyResult<T> = Result<T, ResultError<string>[]>;

async function policyErrorHandler(response: Response) {
  const body: unknown = await response.json().catch(() => null);
  const refusal = parsePolicyError(body);
  if (refusal) return refusal;
  return {
    code: 'HTTP_ERROR' as const,
    message: `HTTP error! status: ${response.status}`,
  };
}

function decoded<T>(
  result: Result<ObjectLike, ResultError<string>[]>,
  parse: (raw: unknown) => T | undefined
): PolicyResult<T> {
  if (result.isErr()) return err(result.error);
  const value = parse(result.value);
  return value === undefined
    ? err([{ code: POLICY_UNREADABLE, message: 'Unexpected policy response' }])
    : ok(value);
}

async function request<T>(
  path: string,
  parse: (raw: unknown) => T | undefined,
  init?: { method: 'PUT'; body: unknown; trace?: TraceContext }
): Promise<PolicyResult<T>> {
  const result = await fetchWithToken<ObjectLike, string>(`${BASE}${path}`, {
    errorResponseHandler: policyErrorHandler,
    ...(init && {
      method: init.method,
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(init.body),
      retry: { maxTries: 1 },
      trace: { parentSpan: init.trace },
    }),
  });
  return decoded(result, parse);
}

export const agentPolicyClient = {
  /** `GET /agent-permissions/catalog`: kinds, entities and their methods. */
  catalog(): Promise<PolicyResult<PermissionCatalog>> {
    return request('/catalog', parseCatalog);
  },

  /** `GET /agent-permissions/agents/{agentId}`: the agent's policy. */
  get(agentId: string): Promise<PolicyResult<AgentPolicy>> {
    return request(`/agents/${encodeURIComponent(agentId)}`, parseAgentPolicy);
  },

  /**
   * `PUT /agent-permissions/policies/{policyId}/entries`: sets and clears
   * entries as the person; answers the policy's entries after the change.
   */
  putEntries(
    policyId: string,
    update: PolicyEntriesUpdate,
    trace?: TraceContext
  ): Promise<PolicyResult<PolicyEntries>> {
    const body: AgentPermissionEntryChanges = {
      set: update.set.map((entry: TableEntry) => ({
        target: entry.target,
        state: entry.state,
      })),
      clear: update.clear,
    };
    return request(
      `/policies/${encodeURIComponent(policyId)}/entries`,
      parsePolicyEntries,
      { method: 'PUT', body, trace }
    );
  },

  /**
   * `PUT /agent-permissions/agents/{agentId}/policy`: follow another agent's
   * policy by reference, or switch to a copy of its own.
   */
  choose(
    agentId: string,
    choice: { followAgentId: string } | { own: true },
    trace?: TraceContext
  ): Promise<PolicyResult<AgentPolicy>> {
    const body: AgentPermissionPolicyChoice = choice;
    return request(
      `/agents/${encodeURIComponent(agentId)}/policy`,
      parseAgentPolicy,
      { method: 'PUT', body, trace }
    );
  },
};

/** The client as a dependency, so callers can be tested with a fake. */
export type AgentPolicyClient = typeof agentPolicyClient;
