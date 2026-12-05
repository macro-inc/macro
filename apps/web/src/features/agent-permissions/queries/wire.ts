/**
 * Decoders for the agent-permissions shapes that reach a session: a
 * `macro-sdk` hold's arguments, an ExecuteCode receipt's `permission`, and the
 * ShowPermissions / ChangePermissions tool results. A payload this build
 * doesn't know decodes to `undefined`, so it renders as the ordinary call it
 * would otherwise be.
 *
 * The Rust types aren't in a generated client yet; the shapes follow the gate
 * contract (agent_code_mode, agent_permissions). Swap these schemas for the
 * generated ones once they exist.
 */

import type { MessagePart } from '@service-agent-fold/generated/types';
import { z } from 'zod';
import type {
  AgentPolicy,
  ChangePermissionsResult,
  ExecutionPermission,
  MethodInfo,
  PermissionHold,
  PermissionTarget,
  ResolvedMethod,
  ShowPermissionsResult,
} from '../core/model';
import type { PermissionCatalog } from '../core/policy-table';

/** The approval server slug of a hold on an agent's permissions. */
export const PERMISSION_HOLD_SLUG = 'macro-sdk';

const KIND = z.enum(['read', 'write', 'send', 'delete']);
const STATE = z.enum(['allow', 'ask', 'deny']);
const LEVEL = z.enum([
  'session',
  'method',
  'entity_kind',
  'kind',
  'default',
  'unknown',
]);

const METHOD_INFO = z.object({
  method: z.string(),
  entity: z.string(),
  entityLabel: z.string(),
  kind: KIND,
  summary: z.string(),
}) satisfies z.ZodType<MethodInfo>;

const RESOLVED_METHOD = METHOD_INFO.extend({
  state: STATE,
  level: LEVEL,
}) satisfies z.ZodType<ResolvedMethod>;

// The most specific shape first: an entity × kind target also has a `kind`.
const TARGET = z.union([
  z.object({ method: z.string() }),
  z.object({ entity: z.string(), kind: KIND }),
  z.object({ kind: KIND }),
]) satisfies z.ZodType<PermissionTarget>;

const HOLD = z.object({
  executionId: z.string().nullish(),
  sdk: z.string(),
  module: z.string().nullish(),
  methods: z.array(METHOD_INFO),
});

// A denied method the SDK doesn't know (`GatedMethod` with only method,
// state and level): the gate's text to the agent names it; the card leaves
// it out.
const UNKNOWN_METHOD = z.object({
  method: z.string(),
  state: STATE,
  level: LEVEL,
});

const EXECUTION_PERMISSION = z.discriminatedUnion('status', [
  z.object({
    status: z.literal('blocked'),
    methods: z.array(z.union([RESOLVED_METHOD, UNKNOWN_METHOD])),
  }),
  z.object({
    status: z.literal('declined'),
    reason: z.enum(['denied', 'cancelled', 'expired']),
    methods: z.array(METHOD_INFO),
  }),
  z.object({
    status: z.literal('allowed'),
    asked: z.array(METHOD_INFO),
    answeredBy: z.string().nullish(),
    scope: z.enum(['once', 'session']),
  }),
]);

const SHOW_RESULT = z.object({
  agentId: z.string(),
  policyId: z.string(),
  sessionId: z.string(),
  reason: z.string().nullish(),
  rows: z.array(
    z.object({
      target: TARGET,
      state: STATE,
      level: LEVEL,
      methods: z.array(METHOD_INFO).nullish(),
    })
  ),
  message: z.string(),
});

const CHANGE_RESULT = z.object({
  agentId: z.string(),
  policyId: z.string(),
  sessionId: z.string(),
  reason: z.string(),
  applied: z.array(z.object({ target: TARGET, from: STATE, to: STATE })),
  proposed: z.array(
    z.object({
      target: TARGET,
      current: STATE,
      proposed: STATE,
      methodCount: z.number().int().nonnegative(),
    })
  ),
  message: z.string(),
}) satisfies z.ZodType<ChangePermissionsResult>;

const POLICY_ENTRY = z.object({
  target: TARGET,
  state: STATE,
  setBy: z.enum(['person', 'agent']),
  updatedAt: z.string(),
});

export const AGENT_POLICY = z.object({
  agentId: z.string(),
  policyId: z.string(),
  entries: z.array(POLICY_ENTRY),
  sharedWith: z.array(z.string()),
  followsAgentId: z.string().nullish(),
});

/** A permission hold's program and asked methods, from its arguments. */
export function parsePermissionHold(args: unknown): PermissionHold | undefined {
  const parsed = HOLD.safeParse(args);
  if (!parsed.success) return undefined;
  return {
    executionId: parsed.data.executionId ?? undefined,
    sdk: parsed.data.sdk,
    module: parsed.data.module ?? undefined,
    methods: parsed.data.methods,
  };
}

/**
 * The approver a hold names (the session owner's email; `approver` on the
 * notice, Rust `ToolApprovalNotice`), read loosely: the fold's generated types
 * don't carry it yet.
 */
export function holdApprover(source: object): string | undefined {
  if (!('approver' in source)) return undefined;
  return typeof source.approver === 'string' && source.approver
    ? source.approver
    : undefined;
}

/** Why a program did or didn't run because of its permissions. */
export function parseExecutionPermission(
  raw: unknown
): ExecutionPermission | undefined {
  if (raw === null || raw === undefined) return undefined;
  const parsed = EXECUTION_PERMISSION.safeParse(raw);
  if (!parsed.success) return undefined;
  const data = parsed.data;
  if (data.status === 'blocked') {
    const known = data.methods.filter(
      (method): method is ResolvedMethod => 'kind' in method
    );
    // Only methods the SDK doesn't know: the ordinary failed call shows the
    // gate's text, which names them.
    if (known.length === 0 && data.methods.length > 0) return undefined;
    return { status: 'blocked', methods: known };
  }
  if (data.status !== 'allowed') return data;
  return {
    status: 'allowed',
    asked: data.asked,
    scope: data.scope,
    ...(data.answeredBy ? { answeredBy: data.answeredBy } : {}),
  };
}

/** A tool call's structured output, whichever detail carries it. */
function toolOutput(part: MessagePart): unknown {
  if (part.kind !== 'tool_use') return undefined;
  const detail = part.detail;
  const raw =
    detail.kind === 'other'
      ? (detail.result ?? detail.output)
      : detail.kind === 'macro'
        ? detail.output
        : undefined;
  if (typeof raw !== 'string') return raw;
  try {
    return JSON.parse(raw);
  } catch {
    return undefined;
  }
}

/** The `permission` record on an ExecuteCode call's receipt, if any. */
export function receiptPermission(
  part: MessagePart
): ExecutionPermission | undefined {
  const output = toolOutput(part);
  if (typeof output !== 'object' || output === null) return undefined;
  if (!('permission' in output)) return undefined;
  return parseExecutionPermission(output.permission);
}

function isPermissionTool(part: MessagePart, tool: string): boolean {
  return (
    part.kind === 'tool_use' &&
    part.name.kind === 'mcp' &&
    part.name.server === 'macro_internal' &&
    part.name.tool === tool
  );
}

/** Only Macro's session-authenticated internal server selects these cards. */
export function isShowPermissions(part: MessagePart): boolean {
  return isPermissionTool(part, 'ShowPermissions');
}

export function isChangePermissions(part: MessagePart): boolean {
  return isPermissionTool(part, 'ChangePermissions');
}

/** A ShowPermissions call's answer, once the server gave one. */
export function parseShowPermissions(
  part: MessagePart
): ShowPermissionsResult | undefined {
  const parsed = SHOW_RESULT.safeParse(toolOutput(part));
  if (!parsed.success) return undefined;
  const { reason, rows, ...rest } = parsed.data;
  return {
    ...rest,
    ...(reason ? { reason } : {}),
    rows: rows.map(({ methods, ...row }) =>
      methods ? { ...row, methods } : row
    ),
  };
}

/** A ChangePermissions call's answer, once the server gave one. */
export function parseChangePermissions(
  part: MessagePart
): ChangePermissionsResult | undefined {
  const parsed = CHANGE_RESULT.safeParse(toolOutput(part));
  return parsed.success ? parsed.data : undefined;
}

/** An agent's policy as the policy API answers it. */
export function parseAgentPolicy(raw: unknown): AgentPolicy | undefined {
  const parsed = AGENT_POLICY.safeParse(raw);
  if (!parsed.success) return undefined;
  const { followsAgentId, ...rest } = parsed.data;
  return followsAgentId ? { ...rest, followsAgentId } : rest;
}

const POLICY_ENTRIES = z.object({
  policyId: z.string(),
  entries: z.array(POLICY_ENTRY),
});

/** A policy's entries after an edit (`PUT /policies/{policyId}/entries`). */
export function parsePolicyEntries(
  raw: unknown
): z.infer<typeof POLICY_ENTRIES> | undefined {
  const parsed = POLICY_ENTRIES.safeParse(raw);
  return parsed.success ? parsed.data : undefined;
}

// A kind this build doesn't know is dropped, not the whole catalog.
const CATALOG = z.object({
  kinds: z.array(z.string()),
  entities: z.array(
    z.object({
      entity: z.string(),
      label: z.string(),
      methods: z.array(
        z.object({ method: z.string(), kind: z.string(), summary: z.string() })
      ),
    })
  ),
});

/** The policy vocabulary (`GET /agent-permissions/catalog`). */
export function parseCatalog(raw: unknown): PermissionCatalog | undefined {
  const parsed = CATALOG.safeParse(raw);
  if (!parsed.success) return undefined;
  const kind = (value: string) => {
    const known = KIND.safeParse(value);
    return known.success ? known.data : undefined;
  };
  return {
    kinds: parsed.data.kinds.flatMap((value) => kind(value) ?? []),
    entities: parsed.data.entities.map((entity) => ({
      entity: entity.entity,
      label: entity.label,
      methods: entity.methods.flatMap((method) => {
        const known = kind(method.kind);
        return known
          ? [{ method: method.method, kind: known, summary: method.summary }]
          : [];
      }),
    })),
  };
}

const POLICY_ERROR = z.object({ code: z.string(), message: z.string() });

/** The API's `{ code, message }` refusal body, if that's what came back. */
export function parsePolicyError(
  raw: unknown
): { code: string; message: string } | undefined {
  const parsed = POLICY_ERROR.safeParse(raw);
  return parsed.success ? parsed.data : undefined;
}
