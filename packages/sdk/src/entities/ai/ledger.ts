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
 * Stored metered analytics pricing rates and resolved total cost (USD) for one
 * invocation from `ai_usage`. Can change if the usage row is repriced and is
 * distinct from settled billing charges.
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
  /** Stored metered analytics cost (USD), can change if the usage row is repriced. */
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
   * Stored metered analytics cost in USD from `ai_usage` (can change if the
   * usage row is repriced; distinct from settled billing charges), or
   * undefined when unpriced. Check `counted` to distinguish quota-counted
   * calls.
   */
  costUsd?: number;
  /**
   * Stored metered analytics pricing rates and total cost (can change if the
   * usage row is repriced; distinct from settled billing charges), or
   * undefined when unpriced.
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

const RFC3339_RE =
  /^(\d{4})-(\d{2})-(\d{2})[Tt](\d{2}):(\d{2}):(\d{2})(?:\.(\d+))?(?:[Zz]|([+-])(\d{2}):(\d{2}))$/;
const LEDGER_MIN_UTC_MICROS = 0n;
const LEDGER_MAX_UTC_MICROS = 253_402_300_799_999_999n;

interface ParsedLedgerTimestamp {
  wire: string;
  utcMicros: bigint;
}

function daysInMonth(year: number, month: number): number {
  switch (month) {
    case 2: {
      const isLeap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
      return isLeap ? 29 : 28;
    }
    case 4:
    case 6:
    case 9:
    case 11:
      return 30;
    default:
      return 31;
  }
}

function isValidCalendarTime(
  year: number,
  month: number,
  day: number,
  hour: number,
  minute: number,
  second: number,
): boolean {
  return (
    month >= 1 &&
    month <= 12 &&
    day >= 1 &&
    day <= daysInMonth(year, month) &&
    hour <= 23 &&
    minute <= 59 &&
    second <= 59
  );
}

function assertInLedgerRange(utcMicros: bigint, field: 'from' | 'until'): void {
  if (utcMicros < LEDGER_MIN_UTC_MICROS || utcMicros > LEDGER_MAX_UTC_MICROS) {
    throw new MacroError(
      `ai.ledger: \`${field}\` must be between 1970-01-01T00:00:00Z and 9999-12-31T23:59:59.999999Z.`,
    );
  }
}

function parseFractionalMicros(
  frac: string | undefined,
  field: 'from' | 'until',
): bigint {
  if (frac === undefined) return 0n;
  if (frac.length > 6 && /[^0]/.test(frac.slice(6))) {
    throw new MacroError(
      `ai.ledger: \`${field}\` must be microsecond-aligned (at most 6 non-zero fractional digits).`,
    );
  }
  return BigInt(frac.slice(0, 6).padEnd(6, '0'));
}

function parseRfc3339Timestamp(
  value: string,
  field: 'from' | 'until',
): ParsedLedgerTimestamp {
  const match = RFC3339_RE.exec(value);
  if (!match) {
    throw new MacroError(
      `ai.ledger: \`${field}\` must be a valid RFC 3339 timestamp.`,
    );
  }

  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const second = Number(match[6]);
  const offSign = match[8];
  const offHour = offSign ? Number(match[9]) : 0;
  const offMin = offSign ? Number(match[10]) : 0;

  if (
    !isValidCalendarTime(year, month, day, hour, minute, second) ||
    offHour > 23 ||
    offMin > 59
  ) {
    throw new MacroError(
      `ai.ledger: \`${field}\` must be a valid RFC 3339 timestamp without leap seconds.`,
    );
  }

  const micros = parseFractionalMicros(match[7], field);
  const baseDate = new Date(0);
  baseDate.setUTCFullYear(year, month - 1, day);
  baseDate.setUTCHours(hour, minute, second, 0);
  const offsetMicros =
    offSign === undefined
      ? 0n
      : BigInt((offHour * 60 + offMin) * 60) *
        1_000_000n *
        (offSign === '+' ? 1n : -1n);
  const utcMicros = BigInt(baseDate.getTime()) * 1_000n - offsetMicros + micros;

  assertInLedgerRange(utcMicros, field);
  return { wire: value, utcMicros };
}

function parseLedgerTimestamp(
  value: Date | string | undefined,
  field: 'from' | 'until',
): ParsedLedgerTimestamp | undefined {
  if (value === undefined) return undefined;
  if (value instanceof Date) {
    const ms = value.getTime();
    if (Number.isNaN(ms)) {
      throw new MacroError(`ai.ledger: \`${field}\` must be a valid Date.`);
    }
    const utcMicros = BigInt(ms) * 1_000n;
    assertInLedgerRange(utcMicros, field);
    return { wire: value.toISOString(), utcMicros };
  }
  if (typeof value !== 'string') {
    throw new MacroError(
      `ai.ledger: \`${field}\` must be a Date or RFC 3339 string.`,
    );
  }
  return parseRfc3339Timestamp(value, field);
}

/** Validate and convert a Date or RFC 3339 string option into a query timestamp string. */
export function toIsoTimestamp(
  value: Date | string | undefined,
  field: 'from' | 'until' = 'from',
): string | undefined {
  return parseLedgerTimestamp(value, field)?.wire;
}

/**
 * Validate `ai.ledger` options synchronously before making any HTTP request.
 */
export function validateLedgerOptions(
  options: AiUsageLedgerOptions | undefined,
): NormalizedLedgerQuery {
  if (!options) return {};

  const from = parseLedgerTimestamp(options.from, 'from');
  const until = parseLedgerTimestamp(options.until, 'until');

  if (from && until && from.utcMicros >= until.utcMicros) {
    throw new MacroError('ai.ledger: `from` must be before `until`.');
  }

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
    from: from?.wire,
    until: until?.wire,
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
