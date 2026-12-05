import type {
  DocumentFilterExpression,
  FieldFilters,
  FieldName,
  PropertyFilter,
  Query,
  QueryState,
} from './types';

export const NIL_UUID = '00000000-0000-0000-0000-000000000000';

export type QueryTarget =
  | 'df'
  | 'calf'
  | 'ef'
  | 'chanf'
  | 'cthf'
  | 'cf'
  | 'pf'
  | 'if'
  | 'callf'
  | 'fef'
  | 'ccf'
  | 'crmf'
  | 'asf'
  | 'propf';

export type DateRangeFieldName =
  | 'documentCreatedAt'
  | 'documentUpdatedAt'
  | 'chatCreatedAt'
  | 'chatUpdatedAt'
  | 'folderCreatedAt'
  | 'folderUpdatedAt'
  | 'emailUpdatedAt';

export type CompiledFieldName = Exclude<
  FieldName,
  'properties' | 'tagFilters' | 'tagFilterMode' | DateRangeFieldName
>;

/** The target each compiled field filters. */
const FIELD_TARGETS: Record<CompiledFieldName, QueryTarget> = {
  documentId: 'df',
  fileType: 'df',
  fileAssoc: 'df',
  subType: 'df',
  projectId: 'df',
  documentOwnerId: 'df',
  documentSeen: 'df',
  documentDone: 'df',
  documentImportance: 'df',
  isEmailAttachment: 'df',
  calendarEventId: 'calf',
  calendarEventSeen: 'calf',
  calendarEventDone: 'calf',
  threadId: 'ef',
  emailLinkId: 'ef',
  emailSeen: 'ef',
  emailDone: 'ef',
  emailImportance: 'ef',
  emailProjectId: 'ef',
  emailSender: 'ef',
  emailShared: 'ef',
  emailCalendarOnly: 'ef',
  channelId: 'chanf',
  channelType: 'chanf',
  channelSeen: 'chanf',
  channelDone: 'chanf',
  channelImportance: 'chanf',
  channelIsParticipant: 'chanf',
  channelSenderId: 'chanf',
  channelMessageThreadId: 'chanf',
  channelThreadId: 'cthf',
  channelThreadRootSenderId: 'cthf',
  channelThreadParticipantId: 'cthf',
  channelThreadSeen: 'cthf',
  channelThreadDone: 'cthf',
  chatId: 'cf',
  chatOwnerId: 'cf',
  chatProjectId: 'cf',
  chatSeen: 'cf',
  chatDone: 'cf',
  folderId: 'pf',
  folderOwnerId: 'pf',
  folderSeen: 'pf',
  folderDone: 'pf',
  // Projects are opt-in server-side, so a notification-state literal is also
  // what includes them in a query.
  initiativeSeen: 'if',
  initiativeDone: 'if',
  callId: 'callf',
  callChannelId: 'callf',
  callSpeakerId: 'callf',
  callStatus: 'callf',
  callAttended: 'callf',
  foreignEntityRecordId: 'fef',
  foreignEntitySource: 'fef',
  foreignEntitySeen: 'fef',
  foreignEntityDone: 'fef',
  foreignEntityIncludesMe: 'fef',
  crmCompanyId: 'ccf',
  crmCompanyHidden: 'ccf',
  crmCompanySearch: 'ccf',
  crmContactHidden: 'crmf',
  crmContactTeamId: 'crmf',
  crmContactSearch: 'crmf',
  agentSessionId: 'asf',
  agentSessionOwnerId: 'asf',
  includeAgentSessions: 'asf',
};

const DATE_RANGE_TARGETS: Record<DateRangeFieldName, QueryTarget> = {
  documentCreatedAt: 'df',
  documentUpdatedAt: 'df',
  chatCreatedAt: 'cf',
  chatUpdatedAt: 'cf',
  folderCreatedAt: 'pf',
  folderUpdatedAt: 'pf',
  emailUpdatedAt: 'ef',
};

const fieldTarget = (field: string): QueryTarget | undefined =>
  field in FIELD_TARGETS
    ? FIELD_TARGETS[field as CompiledFieldName]
    : field in DATE_RANGE_TARGETS
      ? DATE_RANGE_TARGETS[field as DateRangeFieldName]
      : undefined;

export const propertyEquals = (a: PropertyFilter, b: PropertyFilter): boolean =>
  a.propertyId === b.propertyId && a.type === b.type && a.value === b.value;

export const normalizeDocumentWhere = (
  documentWhere: Query['documentWhere']
): DocumentFilterExpression[] | undefined => {
  if (!documentWhere) return undefined;
  return Array.isArray(documentWhere) ? documentWhere : [documentWhere];
};

export const queryStateFrom = (query: Query): QueryState => ({
  include: { ...(query.include ?? {}) },
  exclude: { ...(query.exclude ?? {}) },
  documentWhere: normalizeDocumentWhere(query.documentWhere),
  emailView: query.emailView,
  ...(query.taskStatusCategories && {
    taskStatusCategories: {
      include: query.taskStatusCategories.include?.slice(),
      exclude: query.taskStatusCategories.exclude?.slice(),
    },
  }),
});

const ID_FIELD_NAMES: Partial<Record<QueryTarget, FieldName>> = {
  df: 'documentId',
  calf: 'calendarEventId',
  ef: 'threadId',
  chanf: 'channelId',
  cthf: 'channelThreadId',
  cf: 'chatId',
  pf: 'folderId',
  callf: 'callId',
  fef: 'foreignEntityRecordId',
  ccf: 'crmCompanyId',
};

type DefineQueryFiltersOptions = {
  skipTargets?: QueryTarget[];
  skipTargetsFrom?: Query;
};

const extractQueryTargets = (query: Query): QueryTarget[] => {
  const targets = new Set<QueryTarget>();

  if (query.documentWhere) {
    targets.add('df');
  }

  if (
    query.taskStatusCategories?.include?.length ||
    query.taskStatusCategories?.exclude?.length
  ) {
    targets.add('df');
  }

  // An email view scopes the query to emails even when no ef field is set,
  // so don't stuff the match-nothing threadId filter onto the email target.
  if (query.emailView) {
    targets.add('ef');
  }

  for (const field of Object.keys(query.include ?? {})) {
    const target = fieldTarget(field);
    if (target) targets.add(target);
  }

  for (const field of Object.keys(query.exclude ?? {})) {
    const target = fieldTarget(field);
    if (target) targets.add(target);
  }

  return [...targets];
};

export function defineQueryFilters(
  input: Query,
  options: DefineQueryFiltersOptions = {}
): Query {
  const referencedTargets = new Set<QueryTarget>([
    ...(options.skipTargets ?? []),
    ...(options.skipTargetsFrom
      ? extractQueryTargets(options.skipTargetsFrom)
      : []),
    ...extractQueryTargets(input),
  ]);

  const include: FieldFilters = { ...input.include };

  for (const [target, idFieldName] of Object.entries(ID_FIELD_NAMES)) {
    if (referencedTargets.has(target as QueryTarget)) continue;

    if (idFieldName) {
      (include as Record<string, unknown[]>)[idFieldName] = [NIL_UUID];
    }
  }

  return { ...input, include };
}
