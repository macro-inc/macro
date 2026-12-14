import type { EntityData } from '@entity/types/entity';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import type { SoupApiItem } from '@service-storage/generated/schemas/soupApiItem';
import type {
  EntityRefInput,
  GraphqlEntityFilterAst,
  SoupInput,
} from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';
import type { SoupEntityTag } from '../normalized-cache/types';

const NIL_ENTITY_ID = '00000000-0000-0000-0000-000000000000';

// The kinds a Soup filter selects when it names no filter for them, each
// excluded by a filter on the nil id. Initiatives, database rows, CRM
// contacts, agent sessions and pull requests are opt-in: a filter selects
// them only by naming them.
const NO_DEFAULT_KINDS = {
  calendarEventFilter: { literal: { id: NIL_ENTITY_ID } },
  documentFilter: { literal: { id: NIL_ENTITY_ID } },
  projectFilter: { literal: { projectIdSelf: NIL_ENTITY_ID } },
  chatFilter: { literal: { chatId: NIL_ENTITY_ID } },
  emailFilter: { tree: { literal: { threadId: NIL_ENTITY_ID } } },
  channelFilter: { literal: { channelId: NIL_ENTITY_ID } },
  channelThreadFilter: { literal: { threadId: NIL_ENTITY_ID } },
  callFilter: { literal: { callId: NIL_ENTITY_ID } },
  crmCompanyFilter: { literal: { id: NIL_ENTITY_ID } },
  foreignEntityFilter: { literal: { id: NIL_ENTITY_ID } },
} as const satisfies GraphqlEntityFilterAst;

const KIND_FILTERS = [
  ...(Object.keys(NO_DEFAULT_KINDS) as (keyof typeof NO_DEFAULT_KINDS)[]),
  'initiativeFilter',
  'databaseRowFilter',
  'crmContactFilter',
  'agentSessionFilter',
  'githubPullRequestFilter',
] as const satisfies readonly (keyof GraphqlEntityFilterAst)[];

type KindFilter = (typeof KIND_FILTERS)[number];

/** The filter field of each kind `soupEntityRefKey` names, by typename. */
const KIND_FILTER_BY_TYPENAME: Readonly<Record<string, KindFilter>> = {
  GraphqlSoupDocument: 'documentFilter',
  GraphqlSoupProject: 'projectFilter',
  GraphqlSoupChat: 'chatFilter',
  GraphqlSoupEmailThread: 'emailFilter',
  GraphqlSoupChannel: 'channelFilter',
  GraphqlSoupCall: 'callFilter',
  GraphqlSoupCrmCompany: 'crmCompanyFilter',
  GraphqlSoupCalendarEvent: 'calendarEventFilter',
  GraphqlSoupInitiative: 'initiativeFilter',
  GraphqlSoupDatabaseRow: 'databaseRowFilter',
  GraphqlSoupForeignEntity: 'foreignEntityFilter',
};

// A filter on the nil id selects nothing, and so does one that requires it.
function selectsNothing(expr: unknown): boolean {
  if (typeof expr !== 'object' || expr === null) return false;
  if ('tree' in expr) return selectsNothing(expr.tree);
  if ('literal' in expr)
    return (
      typeof expr.literal === 'object' &&
      expr.literal !== null &&
      Object.values(expr.literal).includes(NIL_ENTITY_ID)
    );
  if (
    'and' in expr &&
    typeof expr.and === 'object' &&
    expr.and !== null &&
    'left' in expr.and &&
    'right' in expr.and
  )
    return selectsNothing(expr.and.left) || selectsNothing(expr.and.right);
  return false;
}

/**
 * A list's filters narrowed to one kind of row, the one `typename` names:
 * that kind keeps the list's own filter and every other kind is excluded.
 * The cache can evaluate a list for one kind even where it cannot evaluate
 * the list's other kinds (Home names calendar events and initiatives beside
 * documents and channels). Undefined when the list selects no row of the
 * kind, or for a typename with no kind.
 */
export function soupFiltersForKind(
  filters: GraphqlEntityFilterAst,
  typename: string
): GraphqlEntityFilterAst | undefined {
  const field = KIND_FILTER_BY_TYPENAME[typename];
  if (!field) return undefined;
  const own = filters[field];
  const optIn = !(field in NO_DEFAULT_KINDS);
  if ((own == null && optIn) || selectsNothing(own)) return undefined;
  const scoped: GraphqlEntityFilterAst = { ...filters };
  for (const kind of KIND_FILTERS) delete scoped[kind];
  Object.assign(scoped, NO_DEFAULT_KINDS);
  delete scoped[field];
  return own == null ? scoped : { ...scoped, [field]: own };
}

export type OrExpr<T> = T | { or: { left: OrExpr<T>; right: OrExpr<T> } };

/** The entity types an exact Soup lookup takes, including internal foreign records. */
export type SoupLookupEntityType =
  | EntityType
  | 'AGENT_SESSION'
  | 'FOREIGN_ENTITY';

/** A Soup entity with a known identity, independent of list membership. */
export type SoupEntityRef = {
  entityType: Exclude<SoupLookupEntityType, 'USER' | 'CONTACT'>;
  entityId: string;
};

/**
 * The by-id entity type of a Soup entity tag, for the tags
 * `buildGraphqlEntitySoupInput` can read one entity of.
 */
export function soupTagEntityType(
  tag: SoupEntityTag
): SoupEntityRef['entityType'] | undefined {
  return (
    match(tag)
      .with('document', () => 'DOCUMENT' as const)
      .with('chat', () => 'CHAT' as const)
      .with('project', () => 'PROJECT' as const)
      .with('emailThread', () => 'THREAD' as const)
      .with('channel', () => 'CHANNEL' as const)
      .with('call', () => 'CALL_RECORD' as const)
      .with('calendarEvent', () => 'CALENDAR_EVENT' as const)
      .with('initiative', () => 'INITIATIVE' as const)
      .with('crmCompany', () => 'COMPANY' as const)
      .with('databaseRow', () => 'DATABASE_ROW' as const)
      // These sources use server-owned feed updates, not client insertion.
      .with('agentSession', 'foreignEntity', () => undefined)
      // No by-id Soup input reads these.
      .with(
        'channelThread',
        'crmContact',
        'harness',
        'team',
        'database',
        'form',
        () => undefined
      )
      // A tag from a newer server than this client: read nothing.
      .exhaustive(() => undefined)
  );
}

/** Match the normalized identity used by Soup records, including task documents. */
export function soupEntityRefKey(entity: SoupEntityRef): string | undefined {
  const typename = match(entity.entityType)
    .with('DOCUMENT', 'TASK', () => 'GraphqlSoupDocument')
    .with('PROJECT', () => 'GraphqlSoupProject')
    .with('CHAT', () => 'GraphqlSoupChat')
    .with('THREAD', () => 'GraphqlSoupEmailThread')
    .with('CHANNEL', () => 'GraphqlSoupChannel')
    .with('CALL_RECORD', () => 'GraphqlSoupCall')
    .with('COMPANY', () => 'GraphqlSoupCrmCompany')
    .with('CALENDAR_EVENT', () => 'GraphqlSoupCalendarEvent')
    .with('INITIATIVE', () => 'GraphqlSoupInitiative')
    .with('DATABASE_ROW', () => 'GraphqlSoupDatabaseRow')
    .with('FOREIGN_ENTITY', () => 'GraphqlSoupForeignEntity')
    .with('AGENT_SESSION', () => 'GraphqlSoupAgentSession')
    .exhaustive(() => undefined);
  return typename ? `${typename}:${entity.entityId}` : undefined;
}

/** Normalized identity for display entities and unified mutation targets. */
export function soupEntityKey(entity: {
  type:
    | EntityData['type']
    | EntityRefInput['type']
    | SoupApiItem['tag']
    | UnifiedSearchResponseItem['type'];
  id: string | number;
}): string | undefined {
  const typename = match(entity.type)
    .with('document', 'DOCUMENT', () => 'GraphqlSoupDocument')
    .with('chat', 'CHAT', () => 'GraphqlSoupChat')
    .with('project', 'PROJECT', () => 'GraphqlSoupProject')
    .with('channel', 'CHANNEL', () => 'GraphqlSoupChannel')
    .with(
      'email',
      'emailThread',
      'EMAIL_THREAD',
      () => 'GraphqlSoupEmailThread'
    )
    .with('call', 'CALL', () => 'GraphqlSoupCall')
    .with(
      'agent_session',
      'agentSession',
      'AGENT_SESSION',
      () => 'GraphqlSoupAgentSession'
    )
    .with(
      'crm_company',
      'crmCompany',
      'company',
      'CRM_COMPANY',
      () => 'GraphqlSoupCrmCompany'
    )
    .with('calendar_event', 'calendarEvent', () => 'GraphqlSoupCalendarEvent')
    .with('foreign', 'foreignEntity', () => 'GraphqlSoupForeignEntity')
    .with('initiative', 'INITIATIVE', () => 'GraphqlSoupInitiative')
    .otherwise(() => undefined);
  return typename ? `${typename}:${entity.id}` : undefined;
}

// Balanced trees stay below the GraphQL filter ingress depth limit even for
// a full preview batch. A left-folded OR tree does not.
export function balancedOr<T>(items: T[]): OrExpr<T> | undefined {
  if (items.length < 2) return items[0];
  const middle = Math.floor(items.length / 2);
  return {
    or: {
      left: balancedOr(items.slice(0, middle))!,
      right: balancedOr(items.slice(middle))!,
    },
  };
}

/** Exact multi-entity lookup, with every non-target entity branch excluded. */
export function buildGraphqlEntitiesSoupInput(
  entities: ReadonlyArray<{
    entityType: SoupLookupEntityType;
    entityId: string;
  }>
): SoupInput | undefined {
  const ids = (...types: SoupLookupEntityType[]) =>
    [
      ...new Set(
        entities
          .filter((e) => types.includes(e.entityType))
          .map((e) => e.entityId)
      ),
    ].sort();
  const input = buildGraphqlEntitySoupInput('DOCUMENT', NIL_ENTITY_ID);
  if (!input || !('initial' in input) || !input.initial) return undefined;
  const base = input.initial.filters!;
  const initiativeFilter = balancedOr(
    ids('INITIATIVE').map((id) => ({ literal: { id } }))
  );
  const databaseRowFilter = balancedOr(
    ids('DATABASE_ROW').map((id) => ({ literal: { id } }))
  );
  const agentSessionFilter = balancedOr(
    ids('AGENT_SESSION').map((id) => ({ literal: { id } }))
  );
  const foreignEntityFilter = balancedOr(
    ids('FOREIGN_ENTITY').map((id) => ({ literal: { id } }))
  );
  const filters: GraphqlEntityFilterAst = {
    ...base,
    ...(databaseRowFilter ? { databaseRowFilter } : {}),
    ...(agentSessionFilter ? { agentSessionFilter } : {}),
    foreignEntityFilter: foreignEntityFilter ?? base.foreignEntityFilter,
    documentFilter:
      balancedOr(ids('DOCUMENT', 'TASK').map((id) => ({ literal: { id } }))) ??
      base.documentFilter,
    ...(initiativeFilter ? { initiativeFilter } : {}),
    projectFilter:
      balancedOr(
        ids('PROJECT').map((projectIdSelf) => ({ literal: { projectIdSelf } }))
      ) ?? base.projectFilter,
    chatFilter:
      balancedOr(ids('CHAT').map((chatId) => ({ literal: { chatId } }))) ??
      base.chatFilter,
    emailFilter: {
      tree:
        balancedOr(
          ids('THREAD').map((threadId) => ({ literal: { threadId } }))
        ) ?? base.emailFilter!.tree,
    },
    channelFilter:
      balancedOr(
        ids('CHANNEL').map((channelId) => ({ literal: { channelId } }))
      ) ?? base.channelFilter,
    callFilter:
      balancedOr(
        ids('CALL_RECORD').map((callId) => ({ literal: { callId } }))
      ) ?? base.callFilter,
    crmCompanyFilter:
      balancedOr(ids('COMPANY').map((id) => ({ literal: { id } }))) ??
      base.crmCompanyFilter,
    calendarEventFilter:
      balancedOr(ids('CALENDAR_EVENT').map((id) => ({ literal: { id } }))) ??
      base.calendarEventFilter,
  };
  const count = new Set(
    entities
      // Users and CRM contacts are not Soup items.
      .filter((e) => e.entityType !== 'USER' && e.entityType !== 'CONTACT')
      .map(
        (e) =>
          `${e.entityType === 'TASK' ? 'DOCUMENT' : e.entityType}:${e.entityId}`
      )
  ).size;
  if (!count) return undefined;
  return { initial: { ...input.initial, limit: count, filters } };
}

/** Builds an exact single-entity Soup query with every non-target branch excluded. */
export function buildGraphqlEntitySoupInput(
  entityType: SoupLookupEntityType,
  entityId: string
): SoupInput | undefined {
  const targetFilter: Partial<GraphqlEntityFilterAst> | undefined = match(
    entityType
  )
    .with('DOCUMENT', 'TASK', () => ({
      documentFilter: { literal: { id: entityId } },
    }))
    .with('PROJECT', () => ({
      projectFilter: { literal: { projectIdSelf: entityId } },
    }))
    .with('CHAT', () => ({
      chatFilter: { literal: { chatId: entityId } },
    }))
    .with('THREAD', () => ({
      emailFilter: { tree: { literal: { threadId: entityId } } },
    }))
    .with('CHANNEL', () => ({
      channelFilter: { literal: { channelId: entityId } },
    }))
    .with('CALL_RECORD', () => ({
      callFilter: { literal: { callId: entityId } },
    }))
    .with('COMPANY', () => ({
      crmCompanyFilter: { literal: { id: entityId } },
    }))
    .with('CALENDAR_EVENT', () => ({
      calendarEventFilter: { literal: { id: entityId } },
    }))
    .with('INITIATIVE', () => ({
      initiativeFilter: { literal: { id: entityId } },
    }))
    .with('DATABASE_ROW', () => ({
      databaseRowFilter: { literal: { id: entityId } },
    }))
    .with('AGENT_SESSION', () => ({
      agentSessionFilter: { literal: { id: entityId } },
    }))
    .with('FOREIGN_ENTITY', () => ({
      foreignEntityFilter: { literal: { id: entityId } },
    }))
    // Users and CRM contacts are not Soup items.
    .with('USER', 'CONTACT', () => undefined)
    .exhaustive(() => undefined);
  if (!targetFilter) return undefined;
  return exactEntitySoupInput(targetFilter);
}

/**
 * An exact single-entity Soup query for a kind that is not email, without a
 * mail view. The server reads no mail for it, and a cached mail view would
 * send a cache-first read down the Mail path, which evaluates the filter
 * locally again on every cache change.
 */
export function buildGraphqlNonEmailEntitySoupInput(
  entityType: Exclude<SoupLookupEntityType, 'THREAD'>,
  entityId: string
): SoupInput | undefined {
  const input = buildGraphqlEntitySoupInput(entityType, entityId);
  if (!input || !('initial' in input) || !input.initial) return input;
  const { emailView: _, ...initial } = input.initial;
  return { initial };
}

/**
 * An exact one-contact Soup query. CRM contacts join Soup only through their
 * opt-in filter, so the query selects nothing else.
 */
export function buildGraphqlCrmContactSoupInput(contactId: string): SoupInput {
  return exactEntitySoupInput({
    crmContactFilter: { literal: { id: contactId } },
  });
}

function exactEntitySoupInput(
  targetFilter: Partial<GraphqlEntityFilterAst>
): SoupInput {
  const filters: GraphqlEntityFilterAst = {
    ...NO_DEFAULT_KINDS,
    ...targetFilter,
  };

  return {
    initial: {
      limit: 1,
      expand: true,
      sortMethod: 'UPDATED_AT',
      emailView: 'ALL',
      filters,
    },
  };
}
