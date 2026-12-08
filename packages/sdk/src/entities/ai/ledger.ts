import type {
  AiFeature,
  UsageEntityType,
  Price as WirePrice,
  UsageLedgerEntry as WireUsageLedgerEntry,
} from '../../../generated/cognition/types.gen';
import type { IterationOptions } from '../../utils';
import { MacroError } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { AgentSession } from '../agent-sessions/agent-session';
import { Chat } from '../chats/chat';
import { Document } from '../documents/document';
import { EmailThread } from '../email/thread';
import type { EntityReference } from '../reference';
import { Routine, RoutineRun } from '../routines/routine';
import { User } from '../users/user';

/** Maximum page size accepted by `GET /ai-usage/ledger`. */
export const MAX_AI_USAGE_LEDGER_PAGE_SIZE = 500;

/** Options for streaming the authenticated user's AI usage ledger. */
export interface AiUsageLedgerOptions extends IterationOptions {
  /** Inclusive lower bound on `created_at` (Date or microsecond-aligned RFC 3339 timestamp). */
  from?: Date | string;
  /** Exclusive upper bound on `created_at` (Date or microsecond-aligned RFC 3339 timestamp). */
  until?: Date | string;
  /**
   * Restrict results to the caller's usage rows attributed to this agent
   * session (may include sessions run by a routine or teammate billed to the
   * caller).
   */
  agentSession?: AgentSession;
  /** When true, return only invocations counted toward quota. */
  countedOnly?: boolean;
  /** Number of rows fetched per request (1–500, default 100). */
  pageSize?: number;
}

/**
 * Current metered analytics pricing rates and resolved total cost (USD) for
 * one invocation from `ai_usage`. Rates can change if a model is repriced and
 * are distinct from settled billing charges.
 */
export interface AiUsagePrice {
  /** Price per million input tokens (USD); zero for audio and credit billing. */
  pricePerMillionIn: number;
  /** Price per million output tokens (USD); zero for audio and credit billing. */
  pricePerMillionOut: number;
  /** Price per million cache-read input tokens (USD), when published. */
  pricePerMillionCacheRead?: number;
  /** Price per million cache-write input tokens (USD), when published. */
  pricePerMillionCacheWrite?: number;
  /** Price per minute of audio (USD), for audio billing. */
  pricePerAudioMinute?: number;
  /** Price per vendor credit (USD), for credit billing. */
  pricePerProviderCredit?: number;
  /** Current metered analytics cost (USD), subject to model repricing. */
  total: number;
}

/** One row from the caller's AI usage ledger, with hydrated entity handles. */
export interface AiUsageLedgerEntry {
  /** Unique usage ledger row identifier. */
  id: string;
  /** Recording timestamp (RFC 3339). */
  createdAt: string;
  /** Feature that performed the invocation. */
  feature: AiFeature;
  /** Provider model identifier. */
  model: string;
  /** Uncached input tokens; zero for audio and credit billing. */
  inputTokens: number;
  /** Output tokens; zero for audio and credit billing. */
  outputTokens: number;
  /** Input tokens read from a prompt cache; zero for audio and credit billing. */
  cacheReadInputTokens: number;
  /** Input tokens written to a prompt cache; zero for audio and credit billing. */
  cacheWriteInputTokens: number;
  /** Audio duration in seconds, for audio billing. */
  audioSeconds?: number;
  /** Vendor credits consumed, for credit billing. */
  providerCredits?: number;
  /**
   * Current metered analytics cost in USD from `ai_usage` (subject to model
   * repricing and distinct from settled billing charges), or undefined when
   * unpriced. Check `counted` to distinguish quota-counted calls.
   */
  costUsd?: number;
  /**
   * Current metered analytics pricing rates and total cost (subject to model
   * repricing and distinct from settled billing charges), or undefined when
   * unpriced.
   */
  price?: AiUsagePrice;
  /** Whether this invocation counted toward quota. */
  counted: boolean;
  /**
   * Whether this row currently references an agent's own API key (cleared if
   * the key is later deleted).
   */
  paidByAgentApiKey: boolean;
  /** Typed handle to the related entity when unambiguously known. */
  entity?: EntityReference;
  /** Agent session whose work made this invocation, if any. */
  agentSession?: AgentSession;
  /** Agent teammate that made this invocation when billed to the caller, if any. */
  agent?: User;
  /** Routine that made this invocation, if any. */
  routine?: Routine;
  /** Top-level routine this invocation rolls up to, if any. */
  routineRoot?: Routine;
  /** Routine run that made this invocation, if any. */
  routineRun?: RoutineRun;
  /** Program step index within the routine run, if any. */
  routineStep?: number;
}

/** Validated, normalized query fields for `ai.ledger`. */
export interface NormalizedLedgerQuery {
  from?: string;
  until?: string;
  agentSessionId?: string;
  countedOnly?: boolean;
  limit?: number;
}

/** Convert a Date or RFC 3339 string option into a query timestamp string. */
export function toIsoTimestamp(
  value: Date | string | undefined,
  field: 'from' | 'until' = 'from',
): string | undefined {
  if (value === undefined) return undefined;
  if (value instanceof Date) {
    if (Number.isNaN(value.getTime())) {
      throw new MacroError(`ai.ledger: \`${field}\` must be a valid Date.`);
    }
    return value.toISOString();
  }
  if (typeof value !== 'string') {
    throw new MacroError(
      `ai.ledger: \`${field}\` must be a Date or RFC 3339 string.`,
    );
  }
  return value;
}

/**
 * Validate `ai.ledger` options synchronously before making any HTTP request.
 */
export function validateLedgerOptions(
  options: AiUsageLedgerOptions | undefined,
): NormalizedLedgerQuery {
  if (!options) return {};

  const from = toIsoTimestamp(options.from, 'from');
  const until = toIsoTimestamp(options.until, 'until');

  if (
    options.pageSize !== undefined &&
    (!Number.isInteger(options.pageSize) ||
      options.pageSize < 1 ||
      options.pageSize > MAX_AI_USAGE_LEDGER_PAGE_SIZE)
  ) {
    throw new MacroError(
      `ai.ledger: \`pageSize\` must be a whole number between 1 and ${MAX_AI_USAGE_LEDGER_PAGE_SIZE}, not ${options.pageSize}.`,
    );
  }

  if (
    options.agentSession !== undefined &&
    !(options.agentSession instanceof AgentSession)
  ) {
    throw new MacroError(
      'ai.ledger: `agentSession` must be an AgentSession handle (for example `macro.agentSessions.byId(id)`).',
    );
  }

  return {
    from,
    until,
    agentSessionId: options.agentSession?.id,
    countedOnly: options.countedOnly,
    limit: options.pageSize,
  };
}

function hydrateLedgerEntity(
  client: MacroClient,
  entityType: UsageEntityType | null | undefined,
  entityId: string | null | undefined,
): EntityReference | undefined {
  if (!entityType || !entityId) return undefined;
  switch (entityType) {
    case 'document':
      return { type: 'document', entity: Document.byId(client, entityId) };
    case 'chat':
      return { type: 'chat', entity: Chat.byId(client, entityId) };
    case 'email_thread':
      return {
        type: 'email_thread',
        entity: EmailThread.byId(client, entityId),
      };
    case 'agent_session':
      return {
        type: 'agent_session',
        entity: AgentSession.byId(client, entityId),
      };
    case 'scheduled_action':
      return {
        type: 'scheduled_action',
        entity: Routine.byId(client, entityId),
      };
  }
}

function mapUsagePrice(
  price: WirePrice | null | undefined,
): AiUsagePrice | undefined {
  if (!price) return undefined;
  return {
    pricePerMillionIn: price.price_per_million_in,
    pricePerMillionOut: price.price_per_million_out,
    pricePerMillionCacheRead: price.price_per_million_cache_read ?? undefined,
    pricePerMillionCacheWrite: price.price_per_million_cache_write ?? undefined,
    pricePerAudioMinute: price.price_per_audio_minute ?? undefined,
    pricePerProviderCredit: price.price_per_provider_credit ?? undefined,
    total: price.total,
  };
}

/** Hydrate a wire usage ledger row into a camelCase SDK entry with typed handles. */
export function mapLedgerEntry(
  client: MacroClient,
  row: WireUsageLedgerEntry,
): AiUsageLedgerEntry {
  const price = mapUsagePrice(row.price);
  return {
    id: row.id,
    createdAt: row.created_at,
    feature: row.feature,
    model: row.model,
    inputTokens: row.input_tokens,
    outputTokens: row.output_tokens,
    cacheReadInputTokens: row.cache_read_input_tokens,
    cacheWriteInputTokens: row.cache_write_input_tokens,
    audioSeconds: row.audio_seconds ?? undefined,
    providerCredits: row.provider_credits ?? undefined,
    costUsd: price?.total,
    price,
    counted: row.count_usage,
    paidByAgentApiKey: row.paid_by_agent_api_key,
    entity: hydrateLedgerEntity(client, row.entity_type, row.entity_id),
    agentSession: row.agent_session_id
      ? AgentSession.byId(client, row.agent_session_id)
      : undefined,
    agent: row.agent_user_id ? User.byId(client, row.agent_user_id) : undefined,
    routine: row.routine_id ? Routine.byId(client, row.routine_id) : undefined,
    routineRoot: row.routine_root_id
      ? Routine.byId(client, row.routine_root_id)
      : undefined,
    routineRun: row.routine_run_id
      ? new RoutineRun(row.routine_run_id)
      : undefined,
    routineStep: row.routine_step ?? undefined,
  };
}
