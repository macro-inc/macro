import { notificationStatesForFilter } from '@notifications/notification-state';
import {
  type FilterTree,
  fileAssociationExpr,
  type GraphqlExpr,
  type GraphqlTargetLiterals,
  joinTrees,
  leafTree,
  mapBoolean,
  mapCallStatus,
  mapChannelType,
  mapDocumentSubType,
  mapEmailAttachment,
  mapEmailShared,
  mapGithubPullRequestReviewStatus,
  mapGithubPullRequestState,
  mapNotificationState,
  mapString,
  notTree,
  UnsupportedGraphqlSoupError,
  unsupported,
} from '@queries/soup/graphql/filter-ast';
import type { Leaf, TargetExpr } from './clause';
import {
  type DateRangeFilter,
  ENTITY_ID_BACKENDS,
  type EntityTarget,
  FILTER_TARGETS,
  type FilterFieldMeta,
  NIL_ID,
  type PropertyFilter,
  type Target,
} from './constants';

/** The GraphQL literal each facet target's filter holds. */
type FacetLiterals = Pick<GraphqlTargetLiterals, Target>;

/**
 * A target whose filter has no GraphQL translation. It is kept, not thrown,
 * because the REST translation it mirrors fails only when the target is sent:
 * a restricting facet or a caller can still replace or drop it.
 */
type RejectedTree = {
  readonly op: 'rejected';
  readonly error: UnsupportedGraphqlSoupError;
};

export type FacetTree<T extends Target> =
  | FilterTree<FacetLiterals[T]>
  | RejectedTree;

type LeafMapper<T extends Target> = (
  value: unknown
) => GraphqlExpr<FacetLiterals[T]>;

type LeafMappers = { [T in Target]: Record<string, LeafMapper<T>> };

const literal = <TLiteral>(value: TLiteral) => ({ literal: value });

/** A date bound, `{gt: '2026-…'}`; the first string bound wins, as on REST. */
function dateBound(value: unknown) {
  const bound = value as DateRangeFilter;
  if (typeof bound.gt === 'string') return { gt: bound.gt };
  if (typeof bound.gte === 'string') return { gte: bound.gte };
  if (typeof bound.lt === 'string') return { lt: bound.lt };
  if (typeof bound.lte === 'string') return { lte: bound.lte };
  unsupported('expected one of gt/gte/lt/lte date literal');
}

/** An email address value as the facet fields format it. */
function emailValue(value: unknown) {
  const formatted = value as Record<string, unknown>;
  if (typeof formatted.Partial === 'string')
    return { partial: formatted.Partial };
  if (typeof formatted.Complete === 'string')
    return { complete: formatted.Complete };
  if (typeof formatted.Domain === 'string') return { domain: formatted.Domain };
  unsupported('expected partial/complete/domain email value');
}

const AGENT_SESSION_SOURCES = {
  user: 'USER',
  agent: 'AGENT',
  routine: 'ROUTINE',
} as const;

const AGENT_SESSION_VISIBILITIES = {
  listed: 'LISTED',
  unlisted: 'UNLISTED',
  hidden: 'HIDDEN',
} as const;

function agentSessionLiteral<TValue>(
  values: Record<string, TValue>,
  value: unknown
): TValue {
  const known =
    typeof value === 'string' && Object.hasOwn(values, value)
      ? values[value]
      : undefined;
  if (known === undefined) unsupported('unsupported agent session literal');
  return known;
}

/**
 * Each target's GraphQL literal by the facet field's backend key, from the
 * value the field compiles to (`true` for a unit field or no value). The
 * checks are the REST translation's, so both reject the same values.
 */
const LEAF_MAPPERS: LeafMappers = {
  df: {
    id: (value) => literal({ id: mapString(value, 'id') }),
    pid: (value) => literal({ projectId: mapString(value, 'projectId') }),
    ft: (value) => literal({ fileType: mapString(value, 'fileType') }),
    fa: (value) => fileAssociationExpr(value),
    dst: (value) => literal({ subType: mapDocumentSubType(value) }),
    o: (value) => literal({ owner: mapString(value, 'owner') }),
    ns: (value) => literal({ notificationState: mapNotificationState(value) }),
    imp: (value) => literal({ importance: mapBoolean(value, 'importance') }),
    iea: (value) =>
      literal({ isEmailAttachment: mapBoolean(value, 'isEmailAttachment') }),
    ca: (value) => literal({ createdAt: dateBound(value) }),
    ua: (value) => literal({ updatedAt: dateBound(value) }),
  },
  calf: {
    id: (value) => literal({ id: mapString(value, 'id') }),
    ns: (value) => literal({ notificationState: mapNotificationState(value) }),
  },
  ef: {
    ThreadId: (value) => literal({ threadId: mapString(value, 'threadId') }),
    Owner: (value) => literal({ owner: mapString(value, 'owner') }),
    ProjectId: (value) => literal({ projectId: mapString(value, 'projectId') }),
    Label: (value) => literal({ label: mapString(value, 'label') }),
    Sender: (value) => literal({ sender: emailValue(value) }),
    Recipient: (value) => literal({ recipient: emailValue(value) }),
    Cc: (value) => literal({ cc: emailValue(value) }),
    Bcc: (value) => literal({ bcc: emailValue(value) }),
    Subject: (value) => literal({ subject: mapString(value, 'subject') }),
    Read: (value) => literal({ read: mapBoolean(value, 'read') }),
    InboxVisible: (value) =>
      literal({ inboxVisible: mapBoolean(value, 'inboxVisible') }),
    Importance: (value) =>
      literal({ importance: mapBoolean(value, 'importance') }),
    Shared: (value) => literal({ shared: mapEmailShared(value) }),
    CalendarOnly: (value) =>
      literal({ calendarOnly: mapBoolean(value, 'calendarOnly') }),
    Attachment: (value) => literal({ attachment: mapEmailAttachment(value) }),
    ua: (value) => literal({ updatedAt: dateBound(value) }),
  },
  chanf: {
    ChannelId: (value) => literal({ channelId: mapString(value, 'channelId') }),
    ChannelType: (value) => literal({ channelType: mapChannelType(value) }),
    Sender: (value) => literal({ sender: mapString(value, 'sender') }),
    NotificationState: (value) =>
      literal({ notificationState: mapNotificationState(value) }),
    Importance: (value) =>
      literal({ importance: mapBoolean(value, 'importance') }),
    IsParticipant: (value) =>
      literal({ isParticipant: mapBoolean(value, 'isParticipant') }),
  },
  cthf: {
    ChannelId: (value) => literal({ channelId: mapString(value, 'channelId') }),
    ThreadId: (value) => literal({ threadId: mapString(value, 'threadId') }),
    RootSender: (value) =>
      literal({ rootSender: mapString(value, 'rootSender') }),
    Participant: (value) =>
      literal({ participant: mapString(value, 'participant') }),
    NotificationState: (value) =>
      literal({ notificationState: mapNotificationState(value) }),
    HasReplies: (value) =>
      literal({ hasReplies: mapBoolean(value, 'hasReplies') }),
  },
  cf: {
    cid: (value) => literal({ chatId: mapString(value, 'chatId') }),
    o: (value) => literal({ owner: mapString(value, 'owner') }),
    pid: (value) => literal({ projectId: mapString(value, 'projectId') }),
    ns: (value) => literal({ notificationState: mapNotificationState(value) }),
    ca: (value) => literal({ createdAt: dateBound(value) }),
    ua: (value) => literal({ updatedAt: dateBound(value) }),
  },
  pf: {
    pid: (value) => literal({ projectId: mapString(value, 'projectId') }),
    o: (value) => literal({ owner: mapString(value, 'owner') }),
    ns: (value) => literal({ notificationState: mapNotificationState(value) }),
    ca: (value) => literal({ createdAt: dateBound(value) }),
    ua: (value) => literal({ updatedAt: dateBound(value) }),
  },
  if: {
    id: (value) => literal({ id: mapString(value, 'id') }),
    ns: (value) => literal({ notificationState: mapNotificationState(value) }),
    inc: (value) =>
      value === true
        ? literal({ include: true })
        : unsupported('initiative literal with an unknown key', 'inc'),
  },
  callf: {
    CallId: (value) => literal({ callId: mapString(value, 'callId') }),
    ChannelId: (value) => literal({ channelId: mapString(value, 'channelId') }),
    Speaker: (value) => literal({ speaker: mapString(value, 'speaker') }),
    Status: (value) => literal({ status: mapCallStatus(value) }),
    Attended: (value) => literal({ attended: mapBoolean(value, 'attended') }),
  },
  fef: {
    id: (value) => literal({ id: mapString(value, 'id') }),
    fes: (value) =>
      literal({
        foreignEntitySource: mapString(value, 'foreignEntitySource'),
      }),
    ns: (value) => literal({ notificationState: mapNotificationState(value) }),
    me: (value) => literal({ includesMe: mapBoolean(value, 'includesMe') }),
  },
  ghprf: {
    repo: (value) =>
      literal({
        repositoryId:
          typeof value === 'number'
            ? String(value)
            : mapString(value, 'repositoryId'),
      }),
    au: (value) => literal({ author: mapString(value, 'author') }),
    st: (value) => literal({ status: mapGithubPullRequestState(value) }),
    inv: (value) => literal({ involves: mapString(value, 'involves') }),
    rr: (value) =>
      literal({ reviewRequested: mapString(value, 'reviewRequested') }),
    draft: (value) => literal({ draft: mapBoolean(value, 'draft') }),
    as: (value) => literal({ assignee: mapString(value, 'assignee') }),
    lbl: (value) => literal({ label: mapString(value, 'label') }),
    rs: (value) =>
      literal({ reviewStatus: mapGithubPullRequestReviewStatus(value) }),
    rb: (value) => literal({ reviewedBy: mapString(value, 'reviewedBy') }),
  },
  ccf: {
    id: (value) => literal({ id: mapString(value, 'id') }),
    hidden: (value) => literal({ hidden: mapBoolean(value, 'hidden') }),
  },
  asf: {
    id: (value) =>
      typeof value === 'string'
        ? literal({ id: value })
        : unsupported('unsupported agent session literal', 'id'),
    o: (value) =>
      typeof value === 'string'
        ? literal({ owner: value })
        : unsupported('unsupported agent session literal', 'o'),
    src: (value) =>
      literal({ source: agentSessionLiteral(AGENT_SESSION_SOURCES, value) }),
    vis: (value) =>
      literal({
        visibility: agentSessionLiteral(AGENT_SESSION_VISIBILITIES, value),
      }),
    inc: (value) =>
      value === true
        ? literal({ include: true })
        : unsupported('unsupported agent session literal', 'inc'),
  },
  // Property leaves are compiled by `propertyTree`, in any target.
  propf: {},
};

function rejectedOr<T extends Target>(build: () => FacetTree<T>): FacetTree<T> {
  try {
    return build();
  } catch (error) {
    if (error instanceof UnsupportedGraphqlSoupError)
      return { op: 'rejected', error };
    throw error;
  }
}

/** One field's GraphQL leaf; `value` is what the REST literal would hold. */
function fieldTree<T extends Target>(
  target: T,
  backend: string,
  value: unknown
): FacetTree<T> {
  return rejectedOr(() => {
    const mapLeaf: LeafMapper<T> | undefined = (
      LEAF_MAPPERS[target] as Record<string, LeafMapper<T>>
    )[backend];
    if (!mapLeaf) unsupported('facet field with no GraphQL literal', backend);
    return leafTree(mapLeaf(value));
  });
}

/** The ID leaf a restricting facet uses to exclude a target it leaves out. */
export function nilIdTree<T extends EntityTarget>(target: T): FacetTree<T> {
  return fieldTree(target, ENTITY_ID_BACKENDS[target], NIL_ID);
}

function propertyTree<T extends Target>(
  target: T,
  property: PropertyFilter
): FacetTree<T> {
  // Read as the REST compiler reads them: a missing property throws here.
  const select = property.type === 'select';
  const propertyId = property.propertyId;
  const value = property.value;
  return rejectedOr(() => {
    if (target !== 'propf')
      unsupported('property filter outside the properties target');
    const propertyDefinitionId = mapString(propertyId, 'propertyDefinitionId');
    if (typeof value !== 'string')
      unsupported('expected property value so, er, or dr');
    const tree: FilterTree<FacetLiterals['propf']> = leafTree({
      literal: {
        propertyDefinitionId,
        value: select ? { selectOption: value } : { entityRef: value },
      },
    });
    return tree as FacetTree<T>;
  });
}

const isRejected = <T extends Target>(
  tree: FacetTree<T>
): tree is RejectedTree => tree.op === 'rejected';

export function joinFacetTrees<T extends Target>(
  op: 'and' | 'or',
  left: FacetTree<T>,
  right: FacetTree<T>
): FacetTree<T> {
  if (isRejected(left)) return left;
  if (isRejected(right)) return right;
  return joinTrees(op, left, right);
}

/** Joins `trees` right-nested, `a op (b op c)`, as the REST compiler does. */
export function chainFacetTrees<T extends Target>(
  op: 'and' | 'or',
  trees: FacetTree<T>[]
): FacetTree<T> | undefined {
  if (trees.length === 0) return undefined;
  return trees.reduceRight((acc, tree) => joinFacetTrees(op, tree, acc));
}

const fieldMeta = (
  target: Target,
  field: string
): FilterFieldMeta | undefined => {
  const targetFields = FILTER_TARGETS[target];
  return targetFields[field as keyof typeof targetFields];
};

const DATE_BOUNDS = ['gt', 'gte', 'lt', 'lte'] as const;

function compileGraphqlLeaf<T extends Target>(
  target: T,
  { field, value }: Leaf
): FacetTree<T> | undefined {
  if (field === 'properties')
    return propertyTree(target, value as PropertyFilter);

  const config = fieldMeta(target, field);
  if (!config) return undefined;

  if (config.compile === 'unit') {
    return value === true ? fieldTree(target, config.backend, true) : undefined;
  }

  if (config.compile === 'dateRange') {
    const range = value as DateRangeFilter;
    return chainFacetTrees(
      'and',
      DATE_BOUNDS.flatMap((bound) =>
        range[bound]
          ? [fieldTree(target, config.backend, { [bound]: range[bound] })]
          : []
      )
    );
  }

  if (config.notification) {
    return chainFacetTrees(
      'or',
      notificationStatesForFilter(config.notification, value).map((state) =>
        fieldTree(target, config.backend, state)
      )
    );
  }

  const formatted = config.formatValue ? config.formatValue(value) : value;
  // A REST literal with no value names its field alone, which reads as true.
  return fieldTree(
    target,
    config.backend,
    formatted === undefined ? true : formatted
  );
}

/**
 * The GraphQL twin of `compileExpr`: the same tree, step for step, with
 * GraphQL literals at the leaves. A value the REST compiler throws on throws
 * here too; a value only the REST translation rejects becomes a rejected
 * tree.
 */
export function compileGraphqlExpr<T extends Target>(
  target: T,
  expr: TargetExpr
): FacetTree<T> | undefined {
  if ('and' in expr) {
    return chainFacetTrees(
      'and',
      expr.and.flatMap((child) => compileGraphqlExpr(target, child) ?? [])
    );
  }

  if ('or' in expr) {
    return chainFacetTrees(
      'or',
      expr.or.flatMap((child) => compileGraphqlExpr(target, child) ?? [])
    );
  }

  if ('not' in expr) {
    const child = compileGraphqlExpr(target, expr.not);
    if (!child) return undefined;
    return isRejected(child) ? child : notTree(child);
  }

  return compileGraphqlLeaf(target, expr);
}
