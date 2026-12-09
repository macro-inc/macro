import { match, P } from 'ts-pattern';
import type {
  ApprovalRequestState,
  ApprovalRequestStatus,
} from '../core/approval';
import type {
  AgentRequestEvent,
  ApprovalDanger,
  ApprovalScreenshot,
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

const DANGERS = [
  'payment',
  'send_money',
  'delete_data',
  'irreversible_submit',
  'share_secret',
  'post_publicly',
  'accept_terms',
  'contact_outsider',
] as const;
const APPROVAL_STATUSES = ['open', 'approved', 'declined', 'expired'] as const;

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

function danger(value: unknown): ApprovalDanger | undefined {
  return DANGERS.find((each) => each === value);
}

function approvalStatus(value: unknown): ApprovalRequestStatus | undefined {
  return APPROVAL_STATUSES.find((each) => each === value);
}

function dimension(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isInteger(value) && value > 0
    ? value
    : undefined;
}

/**
 * The screenshot, null when there is none, undefined when it is there but
 * unreadable (a request whose card could not reserve its room).
 */
function screenshot(value: unknown): ApprovalScreenshot | null | undefined {
  if (value === null || value === undefined) return null;
  if (typeof value !== 'object') return undefined;
  const fileId = text(value, 'file_id');
  const width = dimension(field(value, 'width'));
  const height = dimension(field(value, 'height'));
  if (!fileId || !width || !height) return undefined;
  return { fileId, width, height };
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
  if (!requestId || !agentUserId || !expiresAt || typeof purpose !== 'string')
    return undefined;
  const common = {
    requestId,
    purpose,
    agentUserId,
    expiresAt,
    addressedTo: match(field(payload, 'addressed_to'))
      .with(P.array(P.string), (ids) => ids)
      .otherwise(() => []),
  };
  return match(field(payload, 'kind'))
    .returnType<AgentRequestEvent | undefined>()
    .with('credential', () => {
      const host = nullableText(payload, 'host');
      const asked = need(field(payload, 'need'));
      if (host === undefined || !asked) return undefined;
      return { ...common, kind: 'credential', need: asked, host: host || null };
    })
    .with('approval', () => {
      const risk = danger(field(payload, 'danger'));
      const shot = screenshot(field(payload, 'screenshot'));
      if (!risk || shot === undefined) return undefined;
      return { ...common, kind: 'approval', danger: risk, screenshot: shot };
    })
    .otherwise(() => undefined);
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

/**
 * An approval request's live state and the approve and decline responses, in
 * the routes' camelCase, for `requestId` (the body does not repeat it).
 * Undefined when the body is not a state this client can read.
 */
export function decodeApprovalRequestState(
  body: unknown,
  requestId: string
): ApprovalRequestState | undefined {
  if (typeof body !== 'object' || body === null) return undefined;
  const current = approvalStatus(field(body, 'status'));
  const expiresAt = text(body, 'expiresAt');
  const answeredBy = nullableText(body, 'answeredBy');
  const answeredAt = nullableText(body, 'answeredAt');
  const canAnswer = field(body, 'canAnswer');
  if (
    !current ||
    !expiresAt ||
    answeredBy === undefined ||
    answeredAt === undefined ||
    typeof canAnswer !== 'boolean'
  )
    return undefined;
  return {
    requestId,
    status: current,
    answeredBy,
    answeredAt,
    expiresAt,
    canAnswer,
  };
}
