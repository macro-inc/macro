import { match, P } from 'ts-pattern';
import type {
  AgentRequestEvent,
  CredentialNeed,
  CredentialRequestState,
  CredentialRequestStatus,
} from '../core/request';

const NEEDS = ['login', 'card', 'code', 'api_key'] as const;
const STATUSES = [
  'open',
  'answered',
  'pending_review',
  'declined',
  'expired',
] as const;

function field(fields: object, key: string): unknown {
  return Reflect.get(fields, key);
}

function text(fields: object, key: string): string | undefined {
  const value = field(fields, key);
  return typeof value === 'string' && value.trim() ? value : undefined;
}

function nullableText(fields: object, key: string): string | null | undefined {
  const value = field(fields, key);
  if (value === null || value === undefined) return null;
  return typeof value === 'string' ? value : undefined;
}

function need(value: unknown): CredentialNeed | undefined {
  return NEEDS.find((each) => each === value);
}

function status(value: unknown): CredentialRequestStatus | undefined {
  return STATUSES.find((each) => each === value);
}

/**
 * The payload of an `agent_requested` timeline activity, frozen when the agent
 * posted it, in the timeline's snake_case like every activity payload. A
 * payload this client cannot read, or a kind it predates, is undefined, and
 * the timeline shows its generic row.
 */
export function decodeAgentRequestPayload(
  payload: unknown
): AgentRequestEvent | undefined {
  if (typeof payload !== 'object' || payload === null) return undefined;
  const requestId = text(payload, 'request_id');
  const agentUserId = text(payload, 'agent_user_id');
  const expiresAt = text(payload, 'expires_at');
  const purpose = field(payload, 'purpose');
  const host = nullableText(payload, 'host');
  const addressedTo = field(payload, 'addressed_to');
  const asked = need(field(payload, 'need'));
  if (
    field(payload, 'kind') !== 'credential' ||
    !requestId ||
    !agentUserId ||
    !expiresAt ||
    typeof purpose !== 'string' ||
    host === undefined ||
    !asked
  )
    return undefined;
  return {
    kind: 'credential',
    requestId,
    need: asked,
    host: host || null,
    purpose,
    agentUserId,
    expiresAt,
    addressedTo: match(addressedTo)
      .with(P.array(P.string), (ids) => ids)
      .otherwise(() => []),
  };
}

/**
 * `GET …/credential-requests/{requestId}` and the answer and decline
 * responses, in the passwords routes' camelCase. Undefined when the body is
 * not a request state this client can read.
 */
export function decodeCredentialRequestState(
  body: unknown
): CredentialRequestState | undefined {
  if (typeof body !== 'object' || body === null) return undefined;
  const requestId = text(body, 'requestId');
  const current = status(field(body, 'status'));
  const expiresAt = text(body, 'expiresAt');
  const answeredBy = nullableText(body, 'answeredBy');
  const answeredAt = nullableText(body, 'answeredAt');
  const itemId = nullableText(body, 'itemId');
  const canAnswer = field(body, 'canAnswer');
  if (
    !requestId ||
    !current ||
    !expiresAt ||
    answeredBy === undefined ||
    answeredAt === undefined ||
    itemId === undefined ||
    typeof canAnswer !== 'boolean'
  )
    return undefined;
  return {
    requestId,
    status: current,
    answeredBy,
    answeredAt,
    expiresAt,
    itemId,
    canAnswer,
  };
}
