/**
 * Pure reasoning over methods, targets and policy entries for the chat cards:
 * how asked methods group into plain phrases, which policy entries a proposal
 * already matches, and who may answer a hold.
 */

import {
  type AgentPolicy,
  type MethodInfo,
  PERMISSION_KINDS,
  type PermissionKind,
  type PermissionState,
  type PermissionTarget,
  type PolicyEntry,
  type ProposedChange,
} from './model';

export type EntityName = { entity: string; label: string };

/** Methods of one kind, by the entities they touch (in first-seen order). */
export type KindGroup = { kind: PermissionKind; entities: EntityName[] };

/**
 * Asked methods as one group per kind, in the kinds' fixed order (read,
 * write, send, delete), each naming its entities once.
 */
export function groupByKind(methods: readonly MethodInfo[]): KindGroup[] {
  return PERMISSION_KINDS.flatMap((kind) => {
    const entities: EntityName[] = [];
    for (const method of methods) {
      if (method.kind !== kind) continue;
      if (entities.some((known) => known.entity === method.entity)) continue;
      entities.push({ entity: method.entity, label: method.entityLabel });
    }
    return entities.length > 0 ? [{ kind, entities }] : [];
  });
}

/**
 * An entity label as it reads inside a sentence: `Tasks` → `tasks`, but an
 * acronym (`CRM`) or a name (`GitHub` keeps its inner capital) stays.
 */
export function labelInSentence(label: string): string {
  if (label.length < 2) return label.toLowerCase();
  const second = label.charAt(1);
  if (second !== second.toLowerCase()) return label;
  if (/[A-Z]/.test(label.slice(1))) return label;
  return label.charAt(0).toLowerCase() + label.slice(1);
}

/** `contact-profiles` → `Contact profiles`, for an entity with no label. */
export function humanizeEntity(entity: string): string {
  const words = entity.replace(/[-_]+/g, ' ').trim();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** A one-method run's title: its summary without the closing period. */
export function summaryTitle(summary: string): string {
  return summary.trim().replace(/\.$/, '');
}

export function sameTarget(a: PermissionTarget, b: PermissionTarget): boolean {
  if ('method' in a || 'method' in b) {
    return 'method' in a && 'method' in b && a.method === b.method;
  }
  const aEntity = 'entity' in a ? a.entity : undefined;
  const bEntity = 'entity' in b ? b.entity : undefined;
  return aEntity === bEntity && a.kind === b.kind;
}

function entryFor(
  entries: readonly PolicyEntry[],
  target: PermissionTarget
): PolicyEntry | undefined {
  return entries.find((entry) => sameTarget(entry.target, target));
}

/** The fallback for anything a policy doesn't list (one constant in Rust). */
export const DEFAULT_STATE: PermissionState = 'allow';

/**
 * What a policy gives an entity × kind or a kind, ignoring per-method
 * exceptions: its own entry, else the kind's entry, else the default. A
 * method target has no fallback the card can know, so only its own entry.
 */
export function effectiveState(
  entries: readonly PolicyEntry[],
  target: PermissionTarget
): PermissionState | undefined {
  const own = entryFor(entries, target);
  if (own) return own.state;
  if ('method' in target) return undefined;
  if ('entity' in target) {
    return entryFor(entries, { kind: target.kind })?.state ?? DEFAULT_STATE;
  }
  return DEFAULT_STATE;
}

/**
 * Whether the live policy already holds what was proposed, entry for entry
 * (a person applied it here, in settings, or from another card).
 */
export function isProposalApplied(
  policy: Pick<AgentPolicy, 'entries'>,
  proposed: readonly Pick<ProposedChange, 'target' | 'proposed'>[]
): boolean {
  if (proposed.length === 0) return false;
  return proposed.every(
    (change) =>
      entryFor(policy.entries, change.target)?.state === change.proposed
  );
}

/**
 * The entity every proposed change is about, when they all name the same one
 * by entity × kind (design 21's "Task action" table); else undefined.
 */
export function proposalEntity(
  proposed: readonly Pick<ProposedChange, 'target'>[]
): string | undefined {
  const [first] = proposed;
  if (!first || !('entity' in first.target)) return undefined;
  const entity = first.target.entity;
  return proposed.every(
    (change) => 'entity' in change.target && change.target.entity === entity
  )
    ? entity
    : undefined;
}

/**
 * For a one-entity proposal, the other kinds the live policy already allows
 * on that entity ("Read is already allowed.").
 */
export function alreadyAllowedKinds(
  policy: Pick<AgentPolicy, 'entries'>,
  proposed: readonly Pick<ProposedChange, 'target'>[]
): PermissionKind[] {
  const entity = proposalEntity(proposed);
  if (!entity) return [];
  const asked = new Set(
    proposed.map((change) =>
      'kind' in change.target ? change.target.kind : undefined
    )
  );
  return PERMISSION_KINDS.filter(
    (kind) =>
      !asked.has(kind) &&
      effectiveState(policy.entries, { entity, kind }) === 'allow'
  );
}

/** A Macro user id (`macro|<email>`) or an email, as the email. */
function emailOf(id: string): string {
  return id.startsWith('macro|') ? id.slice('macro|'.length) : id;
}

/**
 * Whether the viewer is the hold's approver. A hold names its approver by
 * email; without one (an older harness), the session owner answers.
 */
export function isApprover(options: {
  approver: string | null | undefined;
  ownerId: string | undefined;
  userId: string | undefined;
}): boolean {
  const { approver, ownerId, userId } = options;
  if (!userId) return false;
  if (approver) return emailOf(approver) === emailOf(userId);
  return ownerId !== undefined && ownerId === userId;
}
