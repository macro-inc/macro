import { nameAsTyped } from '@app/components/view-shell/search-terms';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import {
  type TaskStatusCategories,
  taskStatusIdsForCategory,
} from '@property/utils/task-status';
import { PROPERTY_OPTION_IDS } from '../../property/identifiers';
import {
  buildDocumentTypeQuery,
  type DocumentTypeFilterId,
} from '../filters/configs/document-type-query';
import {
  bothGraphqlFilterTrees,
  compileGraphqlFilterTrees,
  defineQueryFilters,
  type GraphqlFilterTrees,
  NIL_UUID,
  type Query,
  type QueryState,
  queryStateFrom,
} from '../filters/filter-store';
import { normalizeDocumentWhere } from '../filters/filter-store/compile';
import {
  DEFAULT_SECTIONS,
  type SearchFiltersState,
  type SearchIndexId,
} from './search-filters';
import {
  namesTooManyPeople,
  SEARCH_OPERATOR_TYPES,
  type SearchOperatorBinding,
  type SearchOperatorCallStatus,
  type SearchOperatorFileType,
  type SearchOperatorGroup,
  type SearchOperatorKnownNames,
  type SearchOperatorName,
  type SearchOperatorPriority,
  type SearchOperators,
  type SearchOperatorTag,
  type SearchOperatorTaskStatus,
  type SearchQueryParts,
  searchOperatorIndexes,
  searchOperatorTypesConflict,
} from './search-operators';
import {
  compileSearchQuery,
  SEARCH_INDEX_SEEDS,
  searchIndexesFilters,
  TAG_SEARCH_TYPES,
} from './search-query';

/**
 * Turns the operators read out of a Search query into the filters the
 * Search view's types and facets set, so a search of operators alone lists
 * through the view's own feed, as picking the same filters does, instead of
 * asking the search service, which reads operators only beside a word.
 */

const TASK_STATUS_IDS: Record<SearchOperatorTaskStatus, string> = {
  backlog: PROPERTY_OPTION_IDS.STATUS.BACKLOG,
  not_started: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
  in_progress: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
  in_review: PROPERTY_OPTION_IDS.STATUS.IN_REVIEW,
  completed: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
  canceled: PROPERTY_OPTION_IDS.STATUS.CANCELED,
  duplicate: PROPERTY_OPTION_IDS.STATUS.DUPLICATE,
};

const PRIORITY_IDS: Record<SearchOperatorPriority, string> = {
  urgent: PROPERTY_OPTION_IDS.PRIORITY.URGENT,
  high: PROPERTY_OPTION_IDS.PRIORITY.HIGH,
  medium: PROPERTY_OPTION_IDS.PRIORITY.MEDIUM,
  low: PROPERTY_OPTION_IDS.PRIORITY.LOW,
};

const CALL_STATUSES: Record<
  SearchOperatorCallStatus,
  NonNullable<SearchFiltersState['calls']['status']>
> = {
  missed: 'MISSED',
  attended: 'ATTENDED',
  unattended: 'UNATTENDED',
};

/** What the caller's names reach, from data the app already holds. */
export type SearchOperatorLookup = {
  /** Who `me` is. */
  userId: string;
  taskStatusCategories?: TaskStatusCategories;
  /** The caller's tag options with this label, ignoring case. */
  tags: (name: string) => SearchOperatorTag[];
  /** The caller's inboxes with this address, ignoring case. */
  inboxes: (address: string) => string[];
  /** The channels the caller is in whose whole name is this, ignoring case. */
  channels: (name: string) => string[];
  /**
   * Whether the names of a kind are still loading, so a name reaching none
   * of them may yet reach one. Undefined: every kind has loaded.
   */
  pending?: (kind: SearchOperatorNameKind) => boolean;
  /**
   * The lowercased user ids of the people a person's name names in the
   * caller's directory, as the search service resolves it
   * (`contactsNamedBy`), or undefined while its answer is coming.
   * Undefined: no name names anyone.
   */
  people?: (name: string) => readonly string[] | undefined;
  /**
   * The caller's mail labels with this name, ignoring case, or undefined
   * while they load. Undefined: labels unknown, so an `in:` without `#` that
   * reaches no channel is not called missing.
   */
  labels?: (name: string) => readonly string[] | undefined;
};

/** The kinds of name a lookup resolves. */
export type SearchOperatorNameKind = 'tag' | 'inbox' | 'channel';

/** A lookup no name reaches, for operators that carry their own ids. */
export const NO_SEARCH_OPERATOR_NAMES: SearchOperatorLookup = {
  userId: '',
  tags: () => [],
  inboxes: () => [],
  channels: () => [],
};

/** The tag and channel names `lookup` reaches, read whole across words. */
export function searchOperatorKnownNames(
  lookup: SearchOperatorLookup
): SearchOperatorKnownNames {
  return (operator, name) =>
    operator === 'tag'
      ? lookup.tags(name).length > 0
      : lookup.channels(name).length > 0;
}

export type SearchOperatorFilters = {
  state: SearchFiltersState;
  /** Pure category operators refine, rather than replace, exact status choices. */
  statusCategoryIntent?: Query['taskStatusCategories'];
  /**
   * The types left to list, or undefined when the operators keep all. A name
   * the lookup can't resolve narrows them, so they fit what the client lists
   * itself; the search service's results go by `searchResultIndexes`.
   */
  indexes: SearchIndexId[] | undefined;
  /** The operators ask for something no item the client lists can be. */
  matchesNothing: boolean;
  /**
   * A `type:` operator (or the search's scope) chose the types, not the
   * other operators alone.
   */
  typeChosen: boolean;
  /**
   * A name reaches nothing while its kind is still loading: the view waits
   * for the names rather than listing, or saying it found nothing.
   */
  namesPending: boolean;
  /**
   * An `in:` name without a `#` names a Mail label too, which the view's
   * feed can't check: listed through it, the operators leave mail out, and
   * the search service's results keep the mail it matched.
   */
  labelsMail: boolean;
  /**
   * Tag groups beyond the one `state.tags` holds, each matched by any of its
   * tags, which every item must also meet (`searchOperatorTagFilterTrees`).
   */
  moreTagGroups: SearchFiltersState['tags'][];
  /**
   * Drive's file type filters for the file types `type:` names, any of
   * which a document listed must meet; none when `doc` keeps them all.
   */
  documentTypes: DocumentTypeFilterId[];
  /**
   * The people a minus before `author:`, `assignee:` or `from:` leaves out,
   * by user id: an item any of them made, is assigned to or sent is left
   * out, whichever operator names them.
   */
  leftOut: { createdBy: string[]; assignees: string[]; from: string[] };
};

/** Drive's file type filter for each file type `type:` names. */
const DOCUMENT_TYPE_IDS: Record<SearchOperatorFileType, DocumentTypeFilterId> =
  {
    markdown: 'doc-markdown',
    canvas: 'doc-canvas',
    spreadsheet: 'doc-spreadsheet',
    code: 'file-code',
    image: 'file-image',
    pdf: 'file-pdf',
    docx: 'file-docx',
    video: 'file-video',
    snippet: 'doc-snippet',
    skill: 'doc-skill',
    other: 'file-other',
  };

/** Drive's file type filters for the file types a `type:` names. */
function documentTypes(groups: SearchOperatorGroup[]): DocumentTypeFilterId[] {
  return groups.flatMap((group) => {
    if (
      group.values.some(
        (value) => value.kind === 'type' && value.type === 'doc'
      )
    )
      return [];
    return group.values.flatMap((value) =>
      value.kind === 'file-type' ? [DOCUMENT_TYPE_IDS[value.fileType]] : []
    );
  });
}

const unique = <T>(values: T[]) => [...new Set(values)];

/** The values every group shares, or undefined when no group gave any. */
function shared<T extends string>(groups: T[][]): T[] | undefined {
  const [first, ...rest] = groups;
  if (!first) return undefined;
  return unique(first).filter((value) =>
    rest.every((group) => group.includes(value))
  );
}

/**
 * The user ids of the people a group names: `me`, an address, or the people
 * a name names. Undefined while the answer for one of its names is coming.
 */
function userIds(
  group: SearchOperatorGroup,
  lookup: SearchOperatorLookup
): string[] | undefined {
  const ids: string[] = [];
  for (const value of group.values) {
    if (value.kind !== 'person') continue;
    const { person } = value;
    if (person.me) ids.push(lookup.userId.toLowerCase());
    else if ('userId' in person) ids.push(person.userId);
    else {
      const named = lookup.people ? lookup.people(person.name) : [];
      if (named === undefined) return undefined;
      ids.push(...named);
    }
  }
  return unique(ids);
}

const names = (group: SearchOperatorGroup) =>
  group.values.flatMap((value) =>
    value.kind === 'name' || value.kind === 'channel-or-label'
      ? [value.name]
      : []
  );

/** The tags a group's bound tokens stand for. */
const boundTags = (group: SearchOperatorGroup) =>
  group.values.flatMap((value) => (value.kind === 'tags' ? value.tags : []));

/** The channels a group's bound tokens stand for. */
const boundChannels = (group: SearchOperatorGroup) =>
  group.values.flatMap((value) =>
    value.kind === 'channels' ? value.channelIds : []
  );

/** The inboxes a group's bound tokens stand for. */
const boundInboxes = (group: SearchOperatorGroup) =>
  group.values.flatMap((value) =>
    value.kind === 'inboxes' ? value.inboxIds : []
  );

/**
 * The types the search service's results can hold: those the typed operators
 * reach, or undefined when they keep all. The service resolves every name the
 * operators give itself, so a name this client's lookup hasn't resolved yet
 * (a channel list still loading) never narrows them, as it does `indexes`.
 */
export function searchResultIndexes(
  read: SearchOperators
): SearchIndexId[] | undefined {
  if (read.operators === 0) return undefined;
  const indexes = searchOperatorIndexes(read);
  return indexes.length === SEARCH_OPERATOR_TYPES.length ? undefined : indexes;
}

/**
 * The filters an item the client matches by name meets, any one of them:
 * the types `indexes` keeps, with documents kept to the file types `type:`
 * names, which the service and the feed's query apply themselves.
 */
export function searchNameMatchIndexes(
  read: SearchOperators,
  indexes: readonly SearchIndexId[] | undefined
): (SearchIndexId | DocumentTypeFilterId)[] | undefined {
  const fileTypes = documentTypes(
    read.groups.filter((group) => group.name === 'type')
  );
  if (fileTypes.length === 0) return indexes && [...indexes];
  return [
    ...(indexes ?? searchOperatorIndexes(read)).filter(
      (index) => index !== 'document-or-file'
    ),
    ...fileTypes,
  ];
}

/**
 * The filters `read` sets. Values joined by `OR` widen a filter; repeated
 * operators must all hold, so their values intersect, and a name that
 * reaches nothing, as for the search service, matches nothing.
 */
export function searchOperatorFilters(
  read: SearchOperators,
  lookup: SearchOperatorLookup
): SearchOperatorFilters {
  let matchesNothing = false;
  let namesPending = false;
  const groupsOf = (name: SearchOperatorName) =>
    read.groups.filter((group) => group.name === name);
  // A group with a name reaching nothing while its kind loads waits for it,
  // though its other alternatives already reach something.
  const waits = (
    group: SearchOperatorGroup,
    kind: SearchOperatorNameKind,
    resolve: (name: string) => readonly unknown[]
  ) => {
    const pending =
      lookup.pending?.(kind) === true &&
      names(group).some((name) => resolve(name).length === 0);
    if (pending) namesPending = true;
    return pending;
  };
  const narrowed = <T extends string>(groups: T[][]): T[] => {
    const values = shared(groups) ?? [];
    if (groups.length > 0 && values.length === 0) matchesNothing = true;
    return values;
  };

  const status = groupsOf('status');
  const semanticGroups = status.flatMap((group) => {
    const categories = group.values.flatMap((value) =>
      value.kind === 'task-status-category' ? [value.category] : []
    );
    return categories.length === group.values.length ? [categories] : [];
  });
  const semanticCategories =
    semanticGroups.length > 0 && semanticGroups.length === status.length
      ? shared(semanticGroups)
      : undefined;
  const taskStatus = narrowed(
    status
      .map((group) =>
        group.values.flatMap((value) => {
          if (value.kind === 'task-status')
            return [TASK_STATUS_IDS[value.status]];
          if (value.kind === 'task-status-category')
            return taskStatusIdsForCategory(
              value.category,
              lookup.taskStatusCategories
            );
          return [];
        })
      )
      .filter((ids) => ids.length > 0)
  );
  const callStatus = narrowed(
    status
      .map((group) =>
        group.values.flatMap((value) =>
          value.kind === 'call-status' ? [CALL_STATUSES[value.status]] : []
        )
      )
      .filter((ids) => ids.length > 0)
  );
  const priority = narrowed(
    groupsOf('priority').map((group) =>
      group.values.flatMap((value) =>
        value.kind === 'priority' ? [PRIORITY_IDS[value.priority]] : []
      )
    )
  );
  // A group whose people a name hasn't answered for yet waits for them.
  const people = (name: SearchOperatorName, exclude: boolean) =>
    groupsOf(name).flatMap((group) => {
      if (!!group.exclude !== exclude) return [];
      const ids = userIds(group, lookup);
      if (ids === undefined) namesPending = true;
      return ids === undefined ? [] : [ids];
    });
  // A minus leaves out each person it names, and the people required that
  // it leaves out no item can be from: none left matches nothing.
  const leftOut = (name: SearchOperatorName) =>
    unique(people(name, true).flat());
  const kept = (name: SearchOperatorName) => {
    const required = narrowed(people(name, false));
    const out = leftOut(name);
    const left = required.filter((id) => !out.includes(id));
    if (required.length > 0 && left.length === 0) matchesNothing = true;
    return left;
  };
  const assignees = kept('assignee');
  const createdBy = kept('author');
  const from = kept('from');
  const inGroups = groupsOf('in').flatMap((group) =>
    waits(group, 'channel', lookup.channels)
      ? []
      : [
          unique([
            ...names(group).flatMap(lookup.channels),
            ...boundChannels(group),
          ]),
        ]
  );
  const channels = shared(inGroups) ?? [];
  // `in:` reaching no channel leaves channels and calls out, as on the
  // service, and nothing else: a name without a `#` still names a Mail label.
  const namesNoChannel = inGroups.length > 0 && channels.length === 0;
  const inboxes = narrowed(
    groupsOf('inbox').flatMap((group) =>
      waits(group, 'inbox', lookup.inboxes)
        ? []
        : [
            unique([
              ...names(group).flatMap(lookup.inboxes),
              ...boundInboxes(group),
            ]),
          ]
    )
  );

  const tagGroups = groupsOf('tag').flatMap((group) =>
    waits(group, 'tag', lookup.tags)
      ? []
      : [[...names(group).flatMap(lookup.tags), ...boundTags(group)]]
  );
  if (tagGroups.some((group) => group.length === 0)) matchesNothing = true;
  // The view's tag filter is one list, any of it or all of it. Groups of
  // alternatives that must each hold (`tag:a OR tag:b tag:c`) put the first
  // group there and join the others to it, each by any of its tags.
  const allSingle = tagGroups.every((group) => group.length === 1);
  const oneList = tagGroups.length <= 1 || allSingle;
  const [firstGroup = [], ...otherGroups] = tagGroups;
  const tags = tagFilters(oneList ? tagGroups.flat() : firstGroup);

  const labelsMail = groupsOf('in').some((group) =>
    group.values.some((value) => value.kind === 'channel-or-label')
  );
  const indexes = searchOperatorIndexes(read).filter(
    (index) => !namesNoChannel || (index !== 'channels' && index !== 'calls')
  );
  if (indexes.length === 0) matchesNothing = true;
  // A file type and a task, snippet or skill can't be alternatives in one
  // document filter, so nothing lists them.
  if (searchOperatorTypesConflict(read)) matchesNothing = true;
  // The service refuses more names than it resolves; listing what the first
  // ones name would pass part of the answer off as all of it.
  if (namesTooManyPeople(read)) matchesNothing = true;
  const allIndexes = indexes.length === SEARCH_OPERATOR_TYPES.length;

  const state: SearchFiltersState = {
    type: indexes.length === 1 && indexes[0] ? indexes[0] : 'all',
    email: inboxes.length ? { inboxIds: inboxes } : DEFAULT_SECTIONS.email,
    channels: { in: channels, from },
    calls: {
      in: channels,
      from,
      status: callStatus[0] as SearchFiltersState['calls']['status'],
    },
    task: { status: taskStatus, priority, assignees, createdBy },
    tags,
    tagMode: oneList && tagGroups.length > 1 ? 'all' : 'any',
  };
  return {
    state,
    statusCategoryIntent: semanticCategories?.length
      ? { include: semanticCategories }
      : undefined,
    indexes: allIndexes ? undefined : indexes,
    matchesNothing,
    typeChosen: read.types !== undefined,
    // What already matches nothing needs no names to say so.
    namesPending: namesPending && !matchesNothing,
    labelsMail,
    moreTagGroups: oneList ? [] : otherGroups.map(tagFilters),
    documentTypes: documentTypes(groupsOf('type')),
    leftOut: {
      createdBy: leftOut('author'),
      assignees: leftOut('assignee'),
      from: leftOut('from'),
    },
  };
}

/**
 * The text a query sends the search service: none when an `in:` name alone
 * is a channel the caller is in, which lists through the view's feed as
 * `in:#` alone does (its mail label waits for a word), or while the caller's
 * channels load, until it is known which the name is.
 */
export function searchServiceText(
  parts: SearchQueryParts,
  lookup: SearchOperatorLookup
): string {
  const namesChannel = parts.channelNamesAlone.some(
    (name) => lookup.channels(name).length > 0
  );
  const waits =
    parts.channelNamesAlone.length > 0 && lookup.pending?.('channel') === true;
  return namesChannel || waits ? '' : parts.serviceText;
}

/** `tags` as the view's tag filters, each option once. */
function tagFilters(tags: SearchOperatorTag[]): SearchFiltersState['tags'] {
  const byId = new Map(tags.map((tag) => [tag.optionId, tag.propertyId]));
  return [...byId].map(([value, propertyId]) => ({
    propertyId,
    type: 'select' as const,
    value,
  }));
}

/**
 * The tag groups `searchOperatorQuery` can't hold, as GraphQL filter trees to
 * join the query it compiles with `bothGraphqlFilterTrees`: each group matched
 * by any of its tags, every group required. Empty when there are none.
 */
export function searchOperatorTagFilterTrees({
  matchesNothing,
  moreTagGroups,
}: SearchOperatorFilters): GraphqlFilterTrees {
  if (matchesNothing) return {};
  let joined: GraphqlFilterTrees = {};
  for (const tags of moreTagGroups) {
    const { propf } = compileGraphqlFilterTrees(
      queryStateFrom({ include: { tagFilters: tags } })
    );
    if (propf) joined = bothGraphqlFilterTrees(joined, { propf });
  }
  return joined;
}

/**
 * `exclude` leaving out what the people a minus names made, are assigned or
 * sent too.
 */
function withPeopleLeftOut(
  exclude: NonNullable<Query['exclude']>,
  leftOut: SearchOperatorFilters['leftOut']
): NonNullable<Query['exclude']> {
  const joined = { ...exclude };
  const add = (
    field: 'documentOwnerId' | 'channelSenderId' | 'callSpeakerId',
    ids: string[]
  ) => {
    if (ids.length) joined[field] = unique([...(joined[field] ?? []), ...ids]);
  };
  add('documentOwnerId', leftOut.createdBy);
  add('channelSenderId', leftOut.from);
  add('callSpeakerId', leftOut.from);
  if (leftOut.assignees.length)
    joined.properties = [
      ...(joined.properties ?? []),
      ...leftOut.assignees.map((value) => ({
        propertyId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
        type: 'entity' as const,
        value,
      })),
    ];
  return joined;
}

/**
 * The query the Search view lists with for `filters`: the one type's
 * narrowing when a single type is left, and every condition the operators
 * set, whichever types are left, since a type's facets are otherwise only
 * compiled for that type.
 */
export function searchOperatorQuery({
  state,
  indexes: searched,
  matchesNothing,
  typeChosen,
  namesPending,
  labelsMail,
  documentTypes,
  statusCategoryIntent,
  leftOut,
}: SearchOperatorFilters): Query {
  // The feed can't check a Mail label, so an `in:` name lists no mail here.
  const indexes = labelsMail
    ? searched?.filter((index) => index !== 'email')
    : searched;
  // Nothing can match, or the names aren't known yet, so the feed is asked
  // for nothing rather than paged through for rows that would be dropped.
  if (matchesNothing || namesPending || indexes?.length === 0)
    return defineQueryFilters({});
  const query = compileSearchQuery(
    statusCategoryIntent
      ? { ...state, task: { ...state.task, status: [] } }
      : state
  );
  // One type's compile keeps the feed to it. Several (`in:#` reads channels
  // and calls) are kept to their targets together, or the feed pages through
  // every other kind for rows the view then drops.
  const several = indexes && (indexes.length > 1 || state.type === 'all');
  const include = {
    ...(several ? searchIndexesFilters(indexes) : {}),
    ...query.include,
  };
  // Calendar events list beside other types only when `type:` names them
  // (all of them leaves no indexes): a tag alone keeps them out of the feed.
  const typesCalendar =
    typeChosen && (indexes === undefined || indexes.includes('calendar'));
  const exclude = withPeopleLeftOut(
    typesCalendar
      ? { ...query.exclude, ...SEARCH_INDEX_SEEDS.calendar.exclude }
      : { ...query.exclude },
    leftOut
  );
  // A tag narrows every kind that carries tags, as on the service, while a
  // type's own compile keeps tags to the types whose facets offer them.
  if (state.tags.length) {
    include.tagFilters = state.tags;
    if (state.tagMode === 'all') include.tagFilterMode = 'all';
    // The feed's calendar leg checks a tag by reading every item's
    // properties, so a tag keeps calendar events out of the feed.
    include.calendarEventId = [NIL_UUID];
  }
  if (state.email.inboxIds?.length) include.emailLinkId = state.email.inboxIds;
  if (state.channels.in.length) include.channelId = state.channels.in;
  if (state.channels.from.length) include.channelSenderId = state.channels.from;
  if (state.calls.in.length) include.callChannelId = state.calls.in;
  if (state.calls.from.length) include.callSpeakerId = state.calls.from;
  if (state.calls.status) include.callStatus = state.calls.status;
  if (state.task.createdBy.length)
    include.documentOwnerId = state.task.createdBy;
  const properties = [
    ...(statusCategoryIntent ? [] : state.task.status).map((value) => ({
      propertyId: SYSTEM_PROPERTY_IDS.STATUS,
      type: 'select' as const,
      value,
    })),
    ...state.task.priority.map((value) => ({
      propertyId: SYSTEM_PROPERTY_IDS.PRIORITY,
      type: 'select' as const,
      value,
    })),
    ...state.task.assignees.map((value) => ({
      propertyId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
      type: 'entity' as const,
      value,
    })),
  ];
  if (properties.length) include.properties = properties;
  const fileTypes =
    documentTypes.length > 0
      ? buildDocumentTypeQuery(documentTypes)?.documentWhere
      : undefined;
  // Tasks list from the documents' target, so beside a snippet or a skill
  // they need their own clause or the file type's filter drops them.
  const documentWhere: Query['documentWhere'] =
    fileTypes && indexes?.includes('task')
      ? { op: 'or', clauses: [fileTypes, { include: { subType: ['task'] } }] }
      : fileTypes;
  return {
    include,
    exclude,
    ...(documentWhere ? { documentWhere } : {}),
    ...(statusCategoryIntent
      ? { taskStatusCategories: statusCategoryIntent }
      : {}),
  };
}

/**
 * The view's own filters with the conditions a query's operators set: an
 * operator's field replaces the view's, its exclusions add to them.
 */
export function withSearchOperatorQuery(
  state: QueryState,
  operators: Query
): QueryState {
  const exclude: QueryState['exclude'] = { ...state.exclude };
  for (const [key, values] of Object.entries(operators.exclude ?? {})) {
    const field = key as keyof QueryState['exclude'];
    const current = exclude[field];
    exclude[field] = (
      Array.isArray(current) && Array.isArray(values)
        ? [...new Set([...current, ...values])]
        : values
    ) as never;
  }
  // Every document expression holds, the view's and the operators' file types.
  const documentWhere = [
    ...(state.documentWhere ?? []),
    ...(normalizeDocumentWhere(operators.documentWhere) ?? []),
  ];
  const include = { ...state.include, ...operators.include };
  const exactStatusOperator = operators.include?.properties?.some(
    (property) => property.propertyId === SYSTEM_PROPERTY_IDS.STATUS
  );
  if (operators.taskStatusCategories?.include?.length && !exactStatusOperator) {
    const statuses = state.include.properties?.filter(
      (property) => property.propertyId === SYSTEM_PROPERTY_IDS.STATUS
    );
    if (statuses?.length) {
      include.properties = [
        ...(include.properties?.filter(
          (property) => property.propertyId !== SYSTEM_PROPERTY_IDS.STATUS
        ) ?? []),
        ...statuses,
      ];
    }
  }
  const categories =
    state.taskStatusCategories || operators.taskStatusCategories
      ? {
          include:
            operators.taskStatusCategories?.include ??
            (exactStatusOperator
              ? undefined
              : state.taskStatusCategories?.include),
          exclude: unique([
            ...(state.taskStatusCategories?.exclude ?? []),
            ...(operators.taskStatusCategories?.exclude ?? []),
          ]),
        }
      : undefined;
  return {
    ...state,
    include,
    exclude,
    documentWhere: documentWhere.length > 0 ? documentWhere : undefined,
    ...(categories ? { taskStatusCategories: categories } : {}),
  };
}

/** The `type:` value for each of the Search view's types. */
/** `value` as an operator's value: quoted when it holds whitespace. */
const asValue = (value: string) => (/\s/.test(value) ? `"${value}"` : value);

const INDEX_TYPES: Record<SearchIndexId, string> = {
  'document-or-file': 'doc',
  task: 'task',
  email: 'email',
  channels: 'channel',
  calls: 'call',
  folders: 'folder',
  agent: 'agent',
  calendar: 'calendar',
};

/**
 * A name as the value of a token the field shows: without quotes, which no
 * value can hold, and quoted when it holds whitespace.
 */
const shownValue = (name: string) => asValue(nameAsTyped(name));

/** Operator text an opener writes, with the ids its bound tokens stand for. */
export type SearchOperatorText = {
  text: string;
  bindings: SearchOperatorBinding[];
};

/**
 * The `tag:` token Search opens on for `tag`, bound to it by id, so a name
 * the field can't search by (an emoji-only tag, a teammate's tag) still
 * reaches it.
 */
export function searchTagOperator(
  tag: SearchOperatorTag & { label: string }
): SearchOperatorText {
  const token = `tag:${shownValue(tag.label)}`;
  return {
    text: token,
    bindings: [
      {
        token,
        tags: [{ propertyId: tag.propertyId, optionId: tag.optionId }],
      },
    ],
  };
}

/** The `type:` operator that narrows a search to `index`. */
export const searchTypeOperator = (index: SearchIndexId) =>
  `type:${INDEX_TYPES[index]}`;

/** What ids in a filter state are called, to write them as operators. */
export type SearchFilterNames = {
  /** Who `me` is, so the searcher's own id is written as `me`. */
  userId?: string;
  tag: (optionId: string) => string | undefined;
  channel: (channelId: string) => string | undefined;
  inbox: (linkId: string) => string | undefined;
};

const invert = (map: Record<string, string>) =>
  new Map(Object.entries(map).map(([name, id]) => [id, name]));
const STATUS_NAMES = invert(TASK_STATUS_IDS);
const PRIORITY_NAMES = invert(PRIORITY_IDS);
const CALL_STATUS_NAMES = invert(CALL_STATUSES);

/** One operator per value, joined by `OR` so any of them matches. */
/** Whole tokens, any of which may hold. */
const joined = (tokens: string[]) =>
  tokens.length ? [tokens.join(' OR ')] : [];

const anyOf = (name: string, values: (string | undefined)[]) =>
  joined(
    values
      .filter((value): value is string => Boolean(value))
      .map((value) => `${name}:${value}`)
  );

/**
 * The operators that ask for what `state` filters, to write into the Search
 * field in place of picked filters, so the field shows the whole search. As
 * when the filters are compiled, only the active type's facets are written.
 * Tags, channels and inboxes are written by the name the person sees and
 * bound to their ids, so one whose name the field can't search by (an
 * emoji-only tag, a DM) still reaches what was picked; an id with no name
 * is written as it is.
 */
export function searchFiltersOperatorText(
  state: SearchFiltersState,
  names: SearchFilterNames
): SearchOperatorText {
  const person = (id: string) => {
    if (names.userId && id.toLowerCase() === names.userId.toLowerCase())
      return 'me';
    // A name no one was matched to is written as typed, quoted if spaced.
    return id.startsWith('macro|') ? id.slice('macro|'.length) : shownValue(id);
  };
  const bindings: SearchOperatorBinding[] = [];
  const written = new Set<string>();
  const boundTag = (tag: SearchFiltersState['tags'][number]) => {
    const named = `tag:${shownValue(names.tag(tag.value) ?? tag.value)}`;
    // Tags that must all hold need tokens of their own: a token bound twice
    // stands for either tag, so a second tag of the same name is written by
    // its id.
    const token =
      state.tagMode === 'all' && written.has(named)
        ? `tag:${shownValue(tag.value)}`
        : named;
    written.add(token);
    bindings.push({
      token,
      tags: [{ propertyId: tag.propertyId, optionId: tag.value }],
    });
    return token;
  };
  const boundChannel = (id: string) => {
    const token = `in:#${shownValue(names.channel(id) ?? id)}`;
    bindings.push({ token, channelIds: [id] });
    return token;
  };
  const boundInbox = (id: string) => {
    const token = `inbox:${names.inbox(id) ?? id}`;
    bindings.push({ token, inboxIds: [id] });
    return token;
  };
  const tasks = state.type === 'task';
  const email = state.type === 'email';
  const scope = state.type === 'calls' ? state.calls : state.channels;
  const parts = [
    ...(state.type === 'all' ? [] : [searchTypeOperator(state.type)]),
    ...(tasks
      ? [
          ...anyOf(
            'status',
            state.task.status.map((id) => STATUS_NAMES.get(id))
          ),
          ...anyOf(
            'priority',
            state.task.priority.map((id) => PRIORITY_NAMES.get(id))
          ),
          ...anyOf('assignee', state.task.assignees.map(person)),
        ]
      : []),
    // `author:` is a task's creator or a document's owner.
    ...(tasks || state.type === 'document-or-file'
      ? anyOf('author', state.task.createdBy.map(person))
      : []),
    ...(state.type === 'calls' && state.calls.status
      ? [`status:${CALL_STATUS_NAMES.get(state.calls.status)}`]
      : []),
    ...(state.type === 'channels' || state.type === 'calls'
      ? [
          ...joined(scope.in.map(boundChannel)),
          ...anyOf('from', scope.from.map(person)),
        ]
      : []),
    ...(email ? joined((state.email.inboxIds ?? []).map(boundInbox)) : []),
    // Importance is Mail's Signal and Noise.
    ...(email && state.email.importance !== undefined
      ? [state.email.importance ? 'in:signal' : 'in:noise']
      : []),
  ];
  const tags = TAG_SEARCH_TYPES.has(state.type) ? state.tags.map(boundTag) : [];
  parts.push(...(state.tagMode === 'all' ? tags : joined(tags)));
  return { text: parts.join(' '), bindings };
}
