import { predictOptimisticMutation } from '@graphql-cache/exchange/optimistic-resolvers';
import {
  buildSchema,
  getNamedType,
  getOperationAST,
  isInputObjectType,
  Kind,
  type OperationDefinitionNode,
  parse,
  print,
  type TypeNode,
} from 'graphql';
import { expect, it } from 'vitest';
import schemaSource from '../../../../../static_assets/schema.graphql?raw';
import { soupOptimisticResolvers } from './optimistic-resolvers';

// New documents must choose a strategy. Exceptions describe a real server-owned
// outcome; adding an empty optimistic response does not satisfy this gate.
const policies = {
  CreateSavedView:
    'authoritative: server owns sharing; revalidate the loaded cursor chain',
  UpdateSavedView:
    'authoritative: revision and sharing need server confirmation',
  DeleteSavedView:
    'authoritative: revision-checked deletion and collection revalidation',
  ReorderSavedViews:
    'authoritative: per-viewer order; revalidate the ordered cursor chain',
  SavedViewAppearanceCacheWrite:
    'custom: cache-only identity patch; appearance writer owns rollback',
  MarkEmailThreadSeen: 'resolver',
  MarkEmailThreadSeenWithMessages: 'resolver',
  MarkEmailThreadUnread: 'resolver',
  SetEmailThreadArchived: 'resolver',
  SetEmailThreadFolderStates: 'resolver',
  SetEmailThreadsArchived: 'resolver',
  UpdateNotifications: 'resolver',
  RenameEntities: 'resolver',
  SetEntityAppearance: 'resolver',
  UpdateInitiative: 'resolver',
  DeleteEntityProperty: 'resolver',
  SaveEmailDraft: 'custom: draft identity and thread links',
  DeleteEmailDraft: 'custom: draft removal and thread links',
  SendEmailMessage:
    'custom: independent email outbox and fetch-only submission',
  CancelEmailSend: 'custom: independent outbox cancellation and atomic restore',
  SetFavorite: 'custom: favorite list membership',
  ReorderFavorites: 'custom: ordered favorite links',
  SetEntityProperty: 'custom: assignment identity and parent links',
  SetTaskProperty: 'custom: durable reciprocal task dependency recipes',
  UpdateEntityPropertyOptions: 'custom: ordered option deltas',
  UpdateSoupEntityPropertyOptions:
    'authoritative: durable option additions settle with the full parent row',
  CreateCalendarEvent: 'custom: client event identity and occurrences',
  CreateCrmCompany: 'custom: durable command with a server-assigned record ID',
  CreateCrmContact: 'custom: durable command with a server-assigned record ID',
  RenameCrmCompany: 'custom: durable company name change and Soup effects',
  EditCrmCompanyDomain:
    'custom: durable domain change and company Soup effects',
  CommitCrmMerge:
    'custom: durable reviewed merge, source tombstones and survivor',
  InsertCrmPipelineRows:
    'custom: bounded import with durable client-minted row IDs',
  RemoveCrmMailboxRecords:
    'custom: durable reviewed removal with record tombstones',
  RestoreCrmTrashRecords:
    'custom: durable restore whose returned records come back',
  UpdateCalendarEvent: 'custom: event and occurrence edits',
  DeleteCalendarEvent: 'custom: event and occurrence removal',
  RespondToCalendarEvent: 'custom: attendee response',
  InviteCalendarEventGuests: 'custom: added attendees',
  SetCalendarColor: "custom: the calendar's own color on its record",
  MarkWorkFeedItemsDone:
    'custom: feed rows stay hidden until the server removes them',
  CreateInitiative: 'authoritative: server assigns the project ID',
  DeleteInitiative:
    'authoritative: boolean response; membership refresh after success',
  EnsureInitiativeDescriptionSurface:
    'authoritative: server provisions the collaborative description surface',
  EnsureInitiativeFolder:
    'authoritative: server provisions the backing Drive folder for a project',
  SetEntityAccessInheritance:
    'authoritative: server reconciles parent-access grants and inheritance overrides',
  RenameDatabase:
    'authoritative: database metadata and SQL catalog reload after success',
  TrashDatabase:
    'authoritative: database list membership refreshes after success',
  RenameForm:
    'authoritative: form, database, and preview caches refresh after success',
  TrashForm: 'authoritative: form list membership refreshes after success',
  RecordChannelActivity: 'authoritative: server event identity and timestamps',
  UpdateNotificationsForEntity:
    'authoritative: exact affected notification IDs required for undo',
  UndoWorkFeedItemsDone:
    'authoritative: the server returns the restored feed entries',
  MarkNotificationInboxRowsDone:
    'custom: inbox rows stay hidden until the server removes them',
  ClearNotificationInbox:
    'custom: rows the stored clear covers stay hidden while the server works through it',
  UndoNotificationInboxClear:
    'custom: cleared rows show again at once; the server restores each state',
  MarkNotificationInboxNotificationDone:
    'custom: the notification stays hidden until the server returns its row',
  UndoNotificationInboxRowsDone:
    'authoritative: the server returns the restored inbox entries',
  MarkNotificationInboxRowsSeen:
    'custom: inbox rows read as seen until the server returns their entries',
  MoveEntities: 'resolver',
  UpdateEntitySharePolicies:
    'authoritative: permission changes require server confirmation',
  TrashEntities:
    'authoritative: existing UI deletion overlay settles per server result',
  RestoreEntities:
    'authoritative: server resolves restored ancestry and membership',
  DeleteEntitiesPermanently:
    'authoritative: irreversible deletion requires server confirmation',
  DuplicateEntities: 'authoritative: server assigns the copy identity',
  UpdatePropertyOption: 'resolver',
  DeletePropertyOption: 'resolver',
  DeletePropertyDefinition: 'resolver',
  AddPropertyOption:
    'custom: client option identity and catalog list links; resolves on commit',
  CreatePropertyDefinition:
    'authoritative: server orders definitions by collated name; lists refresh after success',
  EnsureTagSet:
    'authoritative: server provisions the tag definition; tag sets refresh when it is new',
  PromoteTag:
    'authoritative: name conflicts are found by the server; catalog refreshes after success',
  MergeTag:
    'authoritative: server retags entities and removes the label; catalog refreshes after success',
  SetEntityFavorite: 'inactive: UI uses SetFavorite',
  LogTime:
    'custom: client entry id, the task entry list link, and Time logged on the task',
  UpdateTimeEntry:
    'custom: whole-entry edit queued per entry, and Time logged on the task',
  DeleteTimeEntry: 'custom: entry list removal and Time logged on the task',
  PlanTime: 'custom: client session identity and task/session list links',
  UpdatePlannedSession: 'custom: queued session movement and list membership',
  DeletePlannedSession: 'custom: session removal and task/session list links',
  LogPlannedSession:
    'custom: session replacement by a time entry and task total',
  StartTimer:
    'authoritative: the server clock starts it and may stop and save another timer',
  StopTimer:
    'authoritative: the server clock decides the length, and a long timer needs a choice',
  SetPasswordItemFavorite: "custom: the viewer's own star on the item",
  MovePasswordItem: "custom: the item's folder, version-checked",
  SharePasswordItem: 'custom: sharing counts predicted from the grants sent',
  DeletePasswordItem: 'custom: item deletion and its vault list link',
  ClearPasswordItemCredentialUse: "custom: the item's agent pin cleared",
  CreatePasswordFolder:
    'custom: client-minted folder id and the vault folder list link',
  RenamePasswordFolder: "custom: the folder's name",
  MovePasswordFolder: "custom: the folder's parent",
  DeletePasswordFolder:
    'custom: subtree deletions and folder list links; unfiled items read again',
  DiscardTimer: 'authoritative: the server confirms which timer it removed',
  CreateTask:
    'custom: client task id, grouped bin links, and a complete Soup record',
  StartTimerWithoutSession:
    'authoritative: StartTimer resent without the replaced session it refused; the server clock starts it',
  StopTimerWithoutSession:
    'authoritative: StopTimer resent without the replaced session it refused; the server clock decides the length',
} satisfies Record<
  string,
  | 'resolver'
  | `custom: ${string}`
  | `authoritative: ${string}`
  | `inactive: ${string}`
>;

// A mutation that makes a record (FE-81). `clientId` is the variable path of
// the id the client chose for it; the test checks it is an ID the document
// sends; it cannot check that the code mints that id, queues under it or sends
// an optimistic record, so read the call site before removing a `gap`. `gap`
// says how the create departs from the rule. A new create has a `clientId` and
// no `gap`: the gaps are the older creates, and the list only shrinks.
const createVerb =
  /^(Create|Add|Insert|Log|Plan|Duplicate|Save|Send|Start)(?=[A-Z])/;
const creates = {
  CreateTask: { clientId: 'input.id' },
  CreatePasswordFolder: { clientId: 'id' },
  AddPropertyOption: { clientId: 'input.id' },
  LogTime: { clientId: 'input.id' },
  PlanTime: { clientId: 'input.id' },
  LogPlannedSession: {
    clientId: 'input.id',
    gap: "no new id: the entry takes the planned session's, and the queue key is derived from it",
  },
  SaveEmailDraft: { clientId: 'input.draftId' },
  CreateCalendarEvent: {
    clientId: 'input.idempotencyKey',
    gap: 'the key names the request; the server assigns the event id and the row is renamed',
  },
  InsertCrmPipelineRows: {
    clientId: 'input.rows.id',
    gap: 'queued without optimistic rows, under a key that is not a row id',
  },
  SendEmailMessage: {
    clientId: 'input.attempt.attemptId',
    gap: 'the email outbox shows the message, not the cached thread',
  },
  CreateCrmCompany: {
    clientId: 'input.requestId',
    gap: 'the id names the request; the server assigns the record id',
  },
  CreateCrmContact: {
    clientId: 'input.requestId',
    gap: 'the id names the request; the server assigns the record id',
  },
  CreateSavedView: {
    clientId: 'input.id',
    gap: 'sent without an optimistic record; the list is read again',
  },
  StartTimer: {
    clientId: 'input.id',
    gap: 'the server clock starts the timer',
  },
  StartTimerWithoutSession: {
    clientId: 'input.id',
    gap: 'the server clock starts the timer',
  },
  CreateInitiative: { gap: 'the server assigns the project id' },
  CreatePropertyDefinition: { gap: 'the server assigns the definition id' },
  DuplicateEntities: { gap: 'the server assigns the copy id' },
} satisfies Partial<
  Record<
    keyof typeof policies,
    { clientId: string; gap?: string } | { clientId?: undefined; gap: string }
  >
>;

// Resolvers are keyed by mutation field, so these documents reach one but must
// stay unpredicted. A prediction for a sample means its policy has changed.
const declinedByResolver = {
  RenameDatabase: { id: 'database', displayName: 'Renamed' },
  RenameForm: { id: 'form', displayName: 'Renamed' },
} satisfies Partial<Record<keyof typeof policies, Record<string, unknown>>>;

const mutations = Object.values(
  import.meta.glob(
    [
      '../service-clients/service-storage/graphql/*.graphql',
      '../../features/passwords/graphql/*.graphql',
    ],
    {
      query: '?raw',
      import: 'default',
      eager: true,
    }
  )
).flatMap((source) =>
  parse(String(source)).definitions.filter(
    (definition): definition is OperationDefinitionNode =>
      definition.kind === Kind.OPERATION_DEFINITION &&
      definition.operation === 'mutation'
  )
);
const schema = buildSchema(schemaSource);
const policyOf = (operation: OperationDefinitionNode) =>
  policies[operation.name?.value as keyof typeof policies];
const resolvedFields = new Set(
  soupOptimisticResolvers.map((resolver) => resolver.field)
);
const reachesResolvers = (operation: OperationDefinitionNode) =>
  operation.selectionSet.selections.every(
    (selection) =>
      selection.kind === Kind.FIELD &&
      !selection.directives?.length &&
      (selection.name.value === '__typename' ||
        resolvedFields.has(selection.name.value))
  );
const names = (operations: OperationDefinitionNode[]) =>
  operations.map((operation) => operation.name?.value).sort();

it('requires an explicit optimistic strategy for every GraphQL mutation', () => {
  expect(names(mutations)).toEqual(Object.keys(policies).sort());
  expect(new Set(names(mutations)).size).toBe(mutations.length);
});

it('routes exactly the resolver policies through mutation field resolvers', () => {
  expect(
    names(
      mutations.filter(
        (operation) =>
          (policyOf(operation) === 'resolver') !== reachesResolvers(operation)
      )
    )
  ).toEqual(Object.keys(declinedByResolver).sort());
  expect(
    soupOptimisticResolvers.map(
      (resolver) =>
        policies[
          getOperationAST(resolver.document)?.name
            ?.value as keyof typeof policies
        ]
    )
  ).toEqual(soupOptimisticResolvers.map(() => 'resolver'));
});

it.each(Object.entries(declinedByResolver))(
  'keeps %s unpredicted although it reaches a field resolver',
  (name, variables) => {
    const operation = mutations.find(
      (mutation) => mutation.name?.value === name
    );
    expect(operation && reachesResolvers(operation)).toBe(true);
    expect(
      predictOptimisticMutation(
        soupOptimisticResolvers,
        { kind: Kind.DOCUMENT, definitions: [operation!] },
        variables
      )
    ).toBeUndefined();
  }
);

it('declares how every create mutation names the record it makes', () => {
  expect(
    names(
      mutations.filter((operation) =>
        createVerb.test(operation.name?.value ?? '')
      )
    )
  ).toEqual(Object.keys(creates).sort());
});

const namedTypeOf = (type: TypeNode): string =>
  type.kind === Kind.NAMED_TYPE ? type.name.value : namedTypeOf(type.type);

// The type a variable path such as `input.rows.id` ends on.
function variablePathType(operation: OperationDefinitionNode, path: string) {
  const [variable, ...fields] = path.split('.');
  const definition = operation.variableDefinitions?.find(
    (candidate) => candidate.variable.name.value === variable
  );
  return fields.reduce<string | undefined>((typeName, field) => {
    const type = typeName ? schema.getType(typeName) : undefined;
    const next = isInputObjectType(type) ? type.getFields()[field] : undefined;
    return next && getNamedType(next.type).name;
  }, definition && namedTypeOf(definition.type));
}

it.each(Object.entries<{ clientId?: string; gap?: string }>(creates))(
  'creates %s under an id the client chose, or says why not',
  (name, create) => {
    const operation = mutations.find(
      (mutation) => mutation.name?.value === name
    );
    const policy = policies[name as keyof typeof policies];
    expect(operation).toBeDefined();
    if (create.clientId) {
      expect(variablePathType(operation!, create.clientId)).toBe('ID');
    }
    // A create that follows the rule shows its record, so it is never
    // authoritative; one that is authoritative says what it waits for.
    expect(
      policy.startsWith('authoritative:') ? create.gap : 'optimistic'
    ).toBeTruthy();
    expect(create.clientId ?? create.gap).toBeTruthy();
  }
);

it('types resolver arguments with every schema argument of their field', () => {
  const fields = schema.getMutationType()?.getFields();
  for (const resolver of soupOptimisticResolvers) {
    const variables = getOperationAST(resolver.document)?.variableDefinitions;
    expect(
      Object.fromEntries(
        variables?.map(({ variable, type }) => [
          variable.name.value,
          print(type),
        ]) ?? []
      ),
      resolver.field
    ).toEqual(
      Object.fromEntries(
        fields?.[resolver.field]?.args.map(({ name, type }) => [
          name,
          String(type),
        ]) ?? []
      )
    );
  }
});
