/**
 * The agent-permissions vocabulary the chat cards speak: SDK methods keyed the
 * way a program calls them (`tasks.create`, `Task.rename`), their entity and
 * kind, and the allow / ask / deny states a policy gives them.
 *
 * These mirror Rust types that are not generated for the web yet (each names
 * its source). When the harness's OpenAPI carries them, swap these for the
 * generated ones; `queries/wire.ts` is the only decoder.
 */

/** What a method does, from its SDK tag (`sdk_catalog::Kind`). */
export type PermissionKind = 'read' | 'write' | 'send' | 'delete';

export const PERMISSION_KINDS: readonly PermissionKind[] = [
  'read',
  'write',
  'send',
  'delete',
];

/** A policy's answer for a method (`agent_permissions::State`). */
export type PermissionState = 'allow' | 'ask' | 'deny';

export const PERMISSION_STATES: readonly PermissionState[] = [
  'allow',
  'ask',
  'deny',
];

/**
 * Which setting decided a method (`agent_permissions::Level`): the session's
 * own entry, the policy's method / entity × kind / kind entry, the constant
 * default, or an SDK method nobody knows (always denied).
 */
export type ResolvedLevel =
  | 'session'
  | 'method'
  | 'entity_kind'
  | 'kind'
  | 'default'
  | 'unknown';

/** One SDK method as the catalog describes it (`sdk_catalog::MethodInfo`). */
export type MethodInfo = {
  /** The method key, e.g. `tasks.create` or `Task.rename`. */
  method: string;
  /** The SDK entity folder, e.g. `tasks`. */
  entity: string;
  /** What a person calls the entity, e.g. `Tasks`. */
  entityLabel: string;
  kind: PermissionKind;
  /** One line on what the method does, from its SDK doc comment. */
  summary: string;
};

/** A method with how the policy resolved it (gate receipt, blocked). */
export type ResolvedMethod = MethodInfo & {
  state: PermissionState;
  level: ResolvedLevel;
};

/** What a policy entry applies to (`agent_permissions::Target`). */
export type PermissionTarget =
  | { method: string }
  | { entity: string; kind: PermissionKind }
  | { kind: PermissionKind };

/**
 * The arguments of a `macro-sdk` tool approval: a program held because a
 * method it calls is set to ask (agent_code_mode gate, `HoldArguments`).
 */
export type PermissionHold = {
  executionId?: string;
  /** The analyzed program, the only code that touches Macro. */
  sdk: string;
  /** Plain TypeScript the sdk program calls as `module.<fn>()`. */
  module?: string;
  /** The methods set to ask, which the answer covers. */
  methods: MethodInfo[];
};

/** Why a held program ended without running (`DeclineReason`). */
export type DeclineReason = 'denied' | 'cancelled' | 'expired';

/**
 * The `permission` field of an ExecuteCode receipt and record
 * (agent_code_mode `ExecutionPermission`); absent when nothing was checked
 * or nothing needed asking.
 */
export type ExecutionPermission =
  | { status: 'blocked'; methods: ResolvedMethod[] }
  | { status: 'declined'; reason: DeclineReason; methods: MethodInfo[] }
  | {
      status: 'allowed';
      asked: MethodInfo[];
      answeredBy?: string;
      scope: 'once' | 'session';
    };

/** One row of a ShowPermissions result. */
export type ShowPermissionsRow = {
  target: PermissionTarget;
  state: PermissionState;
  level: ResolvedLevel;
  methods?: MethodInfo[];
};

/** A ShowPermissions tool result (agent_code_mode permission tools). */
export type ShowPermissionsResult = {
  agentId: string;
  policyId: string;
  sessionId: string;
  reason?: string;
  rows: ShowPermissionsRow[];
  message: string;
};

/** A stricter entry ChangePermissions applied at once. */
export type AppliedChange = {
  target: PermissionTarget;
  from: PermissionState;
  to: PermissionState;
};

/** A looser entry ChangePermissions only proposes, for the person to apply. */
export type ProposedChange = {
  target: PermissionTarget;
  current: PermissionState;
  proposed: PermissionState;
  methodCount: number;
};

/** A ChangePermissions tool result (agent_code_mode permission tools). */
export type ChangePermissionsResult = {
  agentId: string;
  policyId: string;
  sessionId: string;
  reason: string;
  applied: AppliedChange[];
  proposed: ProposedChange[];
  message: string;
};

/** A saved policy entry (`GET /agent-permissions/agents/{agentId}`). */
export type PolicyEntry = {
  target: PermissionTarget;
  state: PermissionState;
  setBy: 'person' | 'agent';
  updatedAt: string;
};

/** An agent's policy (`GET /agent-permissions/agents/{agentId}`). */
export type AgentPolicy = {
  agentId: string;
  policyId: string;
  entries: PolicyEntry[];
  sharedWith: string[];
  followsAgentId?: string;
};
