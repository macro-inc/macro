import { crmSnapshotAuthorization } from '@app/lib/urql-solid/authorization';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { TaskDependencyRecipe } from '../authority.generated';
import {
  type EmailTrashRestoreSnapshot,
  type IdentityBindingWire,
  LOCAL_COMMIT_FAILED,
} from '../protocol';
/**
 * Typed entry point for durable optimistic GraphQL mutations.
 *
 * Callers describe relation changes through generated query documents. The
 * fluent selection is compiled to a constrained serializable recipe before
 * it crosses SharedWorker, Tauri IPC, WASM, or durable queue boundaries.
 */

import type { TypedDocumentNode } from '@graphql-typed-document-node/core';
import {
  type AnyVariables,
  type Client,
  CombinedError,
  makeOperation,
  type Operation,
  type OperationContext,
  type OperationResult,
  type OperationResultSource,
  stringifyDocument,
} from '@urql/core';
import type { DocumentNode } from 'graphql';
import { validate as validateUuid } from 'uuid';
import type {
  EmbeddedLinkPathSegment,
  OptimisticLinkPatchWire,
  QueryRevalidationWire,
} from '../protocol';
import {
  documentOperationName,
  type Present,
  type StringKey,
} from './generated-selection';
import { selectRecords } from './record-selection';

/** Private operation-context field carrying serializable optimistic data. */
const OPTIMISTIC_MUTATION_CONTEXT_KEY = 'normalizedCacheOptimistic';
// Page-local acknowledgement; deliberately excluded from durable queue data.
const OPTIMISTIC_ENQUEUED_CONTEXT_KEY = 'normalizedCacheOptimisticEnqueued';
/** Private operation-context field of a mutation that never passes its queue. */
const ONLY_QUEUED_CONTEXT_KEY = 'normalizedCacheOnlyQueued';
/** Private result-extension field carrying the queue disposition. */
const OPTIMISTIC_MUTATION_DISPOSITION_KEY =
  'normalizedCacheMutationDisposition';
declare const selectionType: unique symbol;
declare const optimisticUpdateType: unique symbol;

type JsonScalar = string | number | boolean | null;
type ScalarKey<T> = {
  [K in StringKey<T>]-?: Present<T[K]> extends JsonScalar ? K : never;
}[StringKey<T>];
type NumberKey<T> = {
  [K in StringKey<T>]-?: Present<T[K]> extends number ? K : never;
}[StringKey<T>];
type ScalarInsertFields<T, TExcluded extends StringKey<T>> = Partial<{
  [K in Exclude<ScalarKey<T>, TExcluded>]: Extract<
    Exclude<T[K], undefined>,
    JsonScalar
  >;
}>;
type SelectionState = {
  readonly document: TypedDocumentNode<unknown, AnyVariables>;
  readonly variables: AnyVariables;
  readonly path: readonly EmbeddedLinkPathSegment[];
  readonly recordRoot?: OptimisticLinkPatchWire['recordRoot'];
};

/** A type-generated path through one query result. */
export type Selection<T> = SelectionState & {
  /** Phantom result type retained across fluent path operations. */
  readonly [selectionType]: T;
} & (Present<T> extends readonly (infer TItem)[]
    ? {
        /** Selects exactly one list item by one generated scalar field. */
        item<K extends ScalarKey<Present<TItem>>>(
          field: K,
          equals: Present<Present<TItem>[K]>
        ): Selection<Present<TItem>>;
      }
    : Present<T> extends object
      ? {
          /** Selects a generated response field on the current object. */
          field<K extends StringKey<Present<T>>>(
            field: K
          ): Selection<Present<T>[K]>;
        }
      : object);

/** A generated selection whose current value is a list. */
export type ListSelection<TItem extends object> = Selection<readonly TItem[]>;

/** The only fields used to identify a normalized GraphQL entity. */
export type NormalizedEntityIdentity = {
  __typename: string;
  id: string;
};
type NormalizedEntityListKey<T> = {
  [K in StringKey<T>]-?: Present<T[K]> extends readonly (infer TItem)[]
    ? Present<TItem> extends NormalizedEntityIdentity
      ? K
      : never
    : never;
}[StringKey<T>];

/** An idempotent change to a normalized-link list. */
export type LinkDiff =
  | { kind: 'remove'; entity: NormalizedEntityIdentity }
  | { kind: 'prependUnique'; entity: NormalizedEntityIdentity };

/** Opaque serializable cache update produced only by {@link update}. */
export type OptimisticUpdate = OptimisticLinkPatchWire & {
  readonly [optimisticUpdateType]: true;
};

export type QueryRevalidation = {
  document: DocumentNode;
  variables: AnyVariables;
  /** Recover incomplete relations without refetching successful local edits. */
  onlyOnLinkFailure?: boolean;
};

/** Receipt of durable enqueue, with optional host-captured email preimages. */
export type OptimisticMutationEnqueued = {
  transactionId?: string;
  emailTrashRestore?: EmailTrashRestoreSnapshot;
};

export type OptimisticMutationOptions = {
  /** Authority epoch in which cached source records were read. */
  snapshotRejected?: boolean;
  authorizationEpoch?: string;
  /** Keep the caller waiting while this runner can advance the queue. */
  waitForQueue?: boolean;
  /** Required RFC UUID; reuse only when the newer intent safely replaces the older one. */
  uuid: string;
  /** Opaque durable client correlation; never included in GraphQL variables. */
  clientMetadata?: Record<string, unknown>;
  taskDependencyRecipe?: TaskDependencyRecipe;
  identityBindings?: readonly IdentityBindingWire[];
  /** Runs after durable layer installation, independently of HTTP settlement,
   * with the queue's transaction (none when a disabled cache sends it on). */
  onEnqueued?: (enqueued: OptimisticMutationEnqueued) => void;
  /**
   * Answers with a `MutationNotQueuedError` when the queue does not take the
   * mutation, instead of sending it straight out past the ones the queue keeps.
   */
  onlyQueued?: boolean;
  updates?: readonly OptimisticUpdate[];
  /** Relevant queries that cannot safely be updated still revalidate on success. */
  revalidations?: readonly QueryRevalidation[];
  /** Calendar events whose occurrence set the mutation cannot predict. */
  uncertainCalendarEventKeys?: readonly string[];
};

/** Existing records may be patched; newly created records must be complete. */
export type OptimisticResponse<T> = T extends readonly (infer Item)[]
  ? OptimisticResponse<Item>[]
  : T extends object
    ? { [Key in keyof T]?: OptimisticResponse<T[Key]> }
    : T;

/** Partial predicted records must retain their cache identity. */
export type OptimisticPatch<T> = T extends readonly (infer Item)[]
  ? OptimisticPatch<Item>[]
  : T extends { id: string }
    ? { id: string } & { [K in Exclude<keyof T, 'id'>]?: OptimisticPatch<T[K]> }
    : T extends object
      ? { [K in keyof T]?: OptimisticPatch<T[K]> }
      : T;

export type OptimisticMutationContext<TData = unknown> = {
  snapshotRejected?: boolean;
  authorizationEpoch?: string;
  waitForQueue?: boolean;
  uuid: string;
  optimisticResponse: TData;
  /** Opaque durable client correlation; never included in GraphQL variables. */
  clientMetadata?: Record<string, unknown>;
  taskDependencyRecipe?: TaskDependencyRecipe;
  identityBindings?: IdentityBindingWire[];
  linkPatches: OptimisticLinkPatchWire[];
  revalidations: QueryRevalidationWire[];
  uncertainCalendarEventKeys?: string[];
};

/** Caller-facing disposition of one durable optimistic mutation submission. */
export type OptimisticMutationDisposition<TData> =
  | { kind: 'committed'; data: TData | undefined }
  | {
      kind: 'queued';
      transactionId: string;
      /** The server's answer, which the device may not have stored yet. */
      confirmed?: TData;
    }
  | { kind: 'permanently-failed'; error: CombinedError };

/** Exchange-private metadata attached after queue routing or settlement. */
export type OptimisticMutationDispositionMetadata =
  | {
      kind: 'committed';
      transactionId?: string;
      cacheEffectsApplied?: boolean;
    }
  | { kind: 'queued'; transactionId: string; confirmed?: unknown }
  | {
      kind: 'superseded';
      transactionId: string;
      replacementTransactionId: string;
    }
  | { kind: 'permanently-failed'; transactionId?: string };

/** Preserve command/identity intent while refusing copied optimistic response data. */
export function withoutOptimisticSnapshot(operation: Operation): Operation {
  const context = optimisticContextOf(operation);
  if (!context) return operation;
  const revalidations = [...context.revalidations];
  for (const {
    query,
    operationName,
    variablesJson,
    recordRoot,
  } of context.linkPatches) {
    // Query-rooted recipes normally derive this repair during enqueue. Keep
    // only that fresh read when stripping the recipe before it reaches storage.
    if (
      recordRoot ||
      revalidations.some(
        (repair) =>
          repair.query === query &&
          repair.operationName === operationName &&
          repair.variablesJson === variablesJson
      )
    )
      continue;
    revalidations.push({ query, operationName, variablesJson });
  }
  return makeOperation(operation.kind, operation, {
    ...operation.context,
    [OPTIMISTIC_MUTATION_CONTEXT_KEY]: {
      ...context,
      snapshotRejected: true,
      taskDependencyRecipe: undefined,
      optimisticResponse: undefined,
      linkPatches: [],
      revalidations,
      // Fresh server reads repair parents whose copied link recipes were retired.
      // Their request and response use the new generation like any other query.
      uncertainCalendarEventKeys: [],
    },
  });
}

/** Returns a copy of an operation result carrying its queue disposition. */
export function withOptimisticMutationDisposition(
  result: OperationResult,
  disposition: OptimisticMutationDispositionMetadata
): OperationResult {
  const optimistic = optimisticContextOf(result.operation);
  const authority = crmSnapshotAuthorization();
  const admitted =
    !optimistic?.snapshotRejected &&
    !authority.paused &&
    cacheSessionGeneration.isCurrent(
      optimistic?.authorizationEpoch ?? authority.epoch
    );
  const queuedData =
    admitted && disposition.kind === 'queued'
      ? optimisticContextOf(result.operation)?.optimisticResponse
      : undefined;
  return {
    ...result,
    ...(disposition.kind === 'queued'
      ? {
          data: admitted ? (queuedData ?? result.data) : undefined,
          // A durable queued mutation is an accepted local write. Preserve the
          // network failure in queue diagnostics, not as a caller-facing error
          // that would roll back UI state or block the next edit.
          error: undefined,
        }
      : disposition.kind === 'superseded'
        ? {
            // The replacement's optimistic payload is already visible in the
            // cache. Never expose this older operation's stale response.
            data: undefined,
            error: undefined,
          }
        : {}),
    extensions: {
      ...result.extensions,
      [OPTIMISTIC_MUTATION_DISPOSITION_KEY]: disposition,
    },
  };
}

function dispositionMetadata(result: Pick<OperationResult, 'extensions'>) {
  const value: unknown =
    result.extensions?.[OPTIMISTIC_MUTATION_DISPOSITION_KEY];
  if (value === null || typeof value !== 'object' || !('kind' in value)) {
    return undefined;
  }

  return value as OptimisticMutationDispositionMetadata;
}

/** A durable commit carried its own list revalidations through the queue. */
export function queuedMutationCommitOf(
  result: Pick<OperationResult, 'extensions'>
) {
  const metadata = dispositionMetadata(result);
  if (metadata?.kind === 'committed' && metadata.transactionId) return metadata;
}

/** Reads the typed caller-facing disposition attached by the cache exchange. */
export function optimisticMutationDispositionOf<
  TData,
  TVariables extends AnyVariables,
>(
  result: OperationResult<TData, TVariables>
): OptimisticMutationDisposition<TData> | undefined {
  const metadata = dispositionMetadata(result);
  if (!metadata) return undefined;
  if (metadata.kind === 'queued' && metadata.transactionId) {
    return {
      kind: 'queued',
      transactionId: metadata.transactionId,
      ...(metadata.confirmed != null && {
        confirmed: metadata.confirmed as TData,
      }),
    };
  }
  if (metadata.kind === 'superseded' && metadata.replacementTransactionId) {
    return {
      kind: 'queued',
      transactionId: metadata.replacementTransactionId,
    };
  }
  if (metadata.kind === 'committed') {
    return { kind: 'committed', data: result.data };
  }
  if (metadata.kind === 'permanently-failed') {
    return {
      kind: 'permanently-failed',
      error:
        result.error ??
        new CombinedError({
          graphQLErrors: [new Error('mutation returned no data')],
        }),
    };
  }
  return undefined;
}

function serializeRevalidation(
  revalidation: QueryRevalidation
): QueryRevalidationWire {
  return {
    query: stringifyDocument(revalidation.document),
    operationName: documentOperationName(revalidation.document),
    variablesJson: JSON.stringify(revalidation.variables ?? {}),
    ...(revalidation.onlyOnLinkFailure ? { onlyOnLinkFailure: true } : {}),
  };
}

function definedScalarFields(
  fields: Readonly<Record<string, JsonScalar | undefined>>
): Record<string, JsonScalar> {
  return Object.fromEntries(
    Object.entries(fields).filter(
      (entry): entry is [string, JsonScalar] => entry[1] !== undefined
    )
  );
}

function createSelection<T>(state: SelectionState): Selection<T> {
  const selection = {
    ...state,
    field(field: string) {
      return createSelection({
        ...state,
        path: [...state.path, { field }],
      });
    },
    item(field: string, equals: JsonScalar) {
      return createSelection({
        ...state,
        path: [...state.path, { listItem: { whereField: field, equals } }],
      });
    },
  };
  return selection as unknown as Selection<T>;
}

/**
 * Starts a strongly typed graph selection at a generated query operation.
 * Variables and every subsequent path segment are inferred from the
 * `TypedDocumentNode` generated by GraphQL Code Generator.
 */
export function select<TData, TVariables extends AnyVariables>(
  document: TypedDocumentNode<TData, TVariables>,
  variables: TVariables
): Selection<TData> {
  return createSelection<TData>({
    document: document as TypedDocumentNode<unknown, AnyVariables>,
    variables,
    path: [],
  });
}

/**
 * Starts a fragment-typed relation update at one explicit normalized record.
 * It requires no cached query path and never enumerates unrelated query variants.
 */
export function selectRecord<
  TData extends NormalizedEntityIdentity,
  TVariables,
>(
  document: TypedDocumentNode<TData, TVariables>,
  entity: { __typename: TData['__typename']; id: string }
): Selection<TData> {
  const fragment = selectRecords(document);
  return createSelection<TData>({
    document: document as TypedDocumentNode<unknown, AnyVariables>,
    variables: {},
    path: [],
    recordRoot: {
      fragmentName: fragment.fragmentName,
      entityKey: normalizedEntityKey(entity),
    },
  });
}

/** Construct the wire key for one normalized `id: ID!` GraphQL entity. */
export function normalizedEntityKey(entity: NormalizedEntityIdentity): string {
  return `${entity.__typename}:${entity.id}`;
}

/** Removes every occurrence of one normalized entity from a selected list. */
export function remove(entity: NormalizedEntityIdentity): LinkDiff {
  return { kind: 'remove', entity };
}

/** Uniquely prepends one normalized entity to a selected list. */
export function prependUnique(entity: NormalizedEntityIdentity): LinkDiff {
  return { kind: 'prependUnique', entity };
}

/** Compiles a generated graph selection and list diff into a durable update. */
export function update<TItem extends object>(
  selection: ListSelection<TItem>,
  operation: LinkDiff
): OptimisticUpdate {
  return {
    query: stringifyDocument(selection.document),
    operationName: documentOperationName(selection.document),
    variablesJson: JSON.stringify(selection.variables ?? {}),
    path: [...selection.path],
    ...(selection.recordRoot ? { recordRoot: selection.recordRoot } : {}),
    operation: {
      kind: operation.kind,
      entityKey: normalizedEntityKey(operation.entity),
    },
  } as OptimisticUpdate;
}

/**
 * Upserts a logical list member using its matching mutation-response record.
 * Settlement resolves the server's ID rather than persisting a temporary ID.
 */
export function upsertByField<TItem extends object, K extends ScalarKey<TItem>>(
  selection: ListSelection<TItem>,
  args: {
    entity: NormalizedEntityIdentity;
    whereField: K;
    equals: Extract<Present<TItem[K]>, JsonScalar>;
  }
): OptimisticUpdate {
  const patch: OptimisticLinkPatchWire = {
    query: stringifyDocument(selection.document),
    operationName: documentOperationName(selection.document),
    variablesJson: JSON.stringify(selection.variables ?? {}),
    path: [...selection.path],
    ...(selection.recordRoot ? { recordRoot: selection.recordRoot } : {}),
    operation: {
      kind: 'upsertByField',
      entityKey: normalizedEntityKey(args.entity),
      whereField: args.whereField,
      equals: args.equals,
    },
  };
  return patch as OptimisticUpdate;
}

/**
 * Removes an entity link from a selected embedded list item and decrements
 * its count only when the link was present.
 */
export function removeEmbeddedLink<
  TItem extends object,
  TSelectorField extends ScalarKey<TItem>,
  TLinkField extends NormalizedEntityListKey<TItem>,
  TCountField extends NumberKey<TItem>,
>(
  selection: ListSelection<TItem>,
  args: {
    listItem: {
      whereField: TSelectorField;
      equals: Extract<Present<TItem[TSelectorField]>, JsonScalar>;
    };
    linkField: TLinkField;
    countField: TCountField;
    entity: NormalizedEntityIdentity;
  }
): OptimisticUpdate {
  const update: OptimisticLinkPatchWire = {
    query: stringifyDocument(selection.document),
    operationName: documentOperationName(selection.document),
    variablesJson: JSON.stringify(selection.variables ?? {}),
    path: [...selection.path],
    ...(selection.recordRoot ? { recordRoot: selection.recordRoot } : {}),
    operation: {
      kind: 'removeEmbeddedLink',
      listItem: args.listItem,
      linkField: args.linkField,
      countField: args.countField,
      entityKey: normalizedEntityKey(args.entity),
    },
  };
  return update as OptimisticUpdate;
}

/**
 * Prepends an entity link inside a selected embedded list item, creating the
 * embedded item from scalar fields when its selector does not exist. Its
 * count is initialized or incremented only when the link is newly inserted.
 */
export function upsertEmbeddedLink<
  TItem extends object,
  TSelectorField extends ScalarKey<TItem>,
  TLinkField extends NormalizedEntityListKey<TItem>,
  TCountField extends NumberKey<TItem>,
>(
  selection: ListSelection<TItem>,
  args: {
    listItem: {
      whereField: TSelectorField;
      equals: Extract<Present<TItem[TSelectorField]>, JsonScalar>;
    };
    linkField: TLinkField;
    countField: TCountField;
    entity: NormalizedEntityIdentity;
    insertFields: ScalarInsertFields<
      TItem,
      TSelectorField | TCountField | TLinkField
    >;
  }
): OptimisticUpdate {
  const update: OptimisticLinkPatchWire = {
    query: stringifyDocument(selection.document),
    operationName: documentOperationName(selection.document),
    variablesJson: JSON.stringify(selection.variables ?? {}),
    path: [...selection.path],
    ...(selection.recordRoot ? { recordRoot: selection.recordRoot } : {}),
    operation: {
      kind: 'upsertEmbeddedLink',
      listItem: args.listItem,
      linkField: args.linkField,
      countField: args.countField,
      entityKey: normalizedEntityKey(args.entity),
      insertFields: definedScalarFields(args.insertFields),
    },
  };
  return update as OptimisticUpdate;
}

/**
 * Executes `document` with one durable optimistic entity/link transaction.
 * The source resolves with the head's network result or a synthetic queued
 * disposition when an older mutation currently blocks the operation.
 */
export function executeOptimisticMutation<
  TData,
  TVariables extends AnyVariables,
>(
  client: Client,
  document: TypedDocumentNode<TData, TVariables>,
  variables: TVariables,
  optimisticData: OptimisticResponse<NoInfer<TData>>,
  options: OptimisticMutationOptions
): OperationResultSource<OperationResult<TData, TVariables>> {
  return client.mutation(
    document,
    variables,
    optimisticMutationContext(optimisticData, options)
  );
}

/** Defaults to a fresh transaction; UUID reuse remains an explicit decision. */
export type OptimisticCallOptions = Omit<OptimisticMutationOptions, 'uuid'> & {
  uuid?: string;
};

declare module '@urql/core' {
  interface OperationContext {
    /** Options for automatic optimistic recipes; false explicitly opts out. */
    optimisticMutation?: OptimisticCallOptions | false;
  }
}

/** Shared compiler used by mutation authoring interfaces and the legacy API. */
export function optimisticMutationContext<TData>(
  optimisticData: TData,
  options: OptimisticCallOptions = {}
): Partial<OperationContext> {
  const uuid = options.uuid ?? crypto.randomUUID();
  if (!validateUuid(uuid)) {
    throw new TypeError(`invalid optimistic mutation UUID: ${uuid}`);
  }
  const context: OptimisticMutationContext<TData> = {
    uuid,
    snapshotRejected: options.snapshotRejected,
    taskDependencyRecipe: options.taskDependencyRecipe,
    waitForQueue: options.waitForQueue,
    clientMetadata: options.clientMetadata,
    optimisticResponse: optimisticData,
    authorizationEpoch:
      options.authorizationEpoch ?? crmSnapshotAuthorization().epoch,
    identityBindings: options.identityBindings
      ? [...options.identityBindings]
      : undefined,
    linkPatches: [...(options.updates ?? [])],
    revalidations: (options.revalidations ?? []).map(serializeRevalidation),
    ...(options.uncertainCalendarEventKeys?.length
      ? { uncertainCalendarEventKeys: [...options.uncertainCalendarEventKeys] }
      : {}),
  };
  return {
    [OPTIMISTIC_MUTATION_CONTEXT_KEY]: context,
    ...(options.onEnqueued
      ? { [OPTIMISTIC_ENQUEUED_CONTEXT_KEY]: options.onEnqueued }
      : {}),
    ...(options.onlyQueued ? { [ONLY_QUEUED_CONTEXT_KEY]: true } : {}),
  };
}

/** Whether a mutation must not pass its queue (`onlyQueued`). */
export function isOnlyQueued(op: Operation): boolean {
  return op.context[ONLY_QUEUED_CONTEXT_KEY] === true;
}

/** An `onlyQueued` mutation's answer: neither the queue nor the server got it. */
export class MutationNotQueuedError extends Error {
  constructor(options?: ErrorOptions) {
    super('the cache queue did not take the mutation', options);
    this.name = 'MutationNotQueuedError';
  }
}

/** The server took the mutation and the device could not store its answer. */
export class LocalCommitFailedError extends Error {
  readonly errorCode = LOCAL_COMMIT_FAILED;
  // Private, so nothing that reports the error reports the answer with it.
  readonly #confirmed: unknown;

  constructor(message: string, confirmed: unknown) {
    super(message);
    this.name = 'LocalCommitFailedError';
    this.#confirmed = confirmed;
  }

  /** The server's answer, the mutation's data. */
  get confirmed(): unknown {
    return this.#confirmed;
  }
}

/** Acknowledge installation without allowing caller code to interrupt queue routing. */
export function notifyOptimisticMutationEnqueued(
  op: Operation,
  transactionId?: string,
  emailTrashRestore?: EmailTrashRestoreSnapshot
): void {
  const notify: unknown = op.context[OPTIMISTIC_ENQUEUED_CONTEXT_KEY];
  if (typeof notify !== 'function') return;
  try {
    notify({
      transactionId,
      ...(emailTrashRestore ? { emailTrashRestore } : {}),
    });
  } catch (error) {
    console.warn('Optimistic enqueue acknowledgement failed', error);
  }
}

/** Reads and defensively validates the private context at the exchange edge. */
export function optimisticContextOf(
  op: Operation
): OptimisticMutationContext | undefined {
  const value: unknown = op.context[OPTIMISTIC_MUTATION_CONTEXT_KEY];
  if (
    value !== null &&
    typeof value === 'object' &&
    'optimisticResponse' in value
  ) {
    const context = value as Partial<OptimisticMutationContext> & {
      optimisticResponse: unknown;
    };
    if (typeof context.uuid !== 'string' || !validateUuid(context.uuid)) {
      throw new TypeError(
        'invalid optimistic mutation UUID in operation context'
      );
    }
    return {
      uuid: context.uuid,
      snapshotRejected: context.snapshotRejected,
      taskDependencyRecipe: context.taskDependencyRecipe,
      waitForQueue: context.waitForQueue === true,
      clientMetadata: context.clientMetadata,
      optimisticResponse: context.optimisticResponse,
      authorizationEpoch: context.authorizationEpoch,
      identityBindings: context.identityBindings,
      linkPatches: Array.isArray(context.linkPatches)
        ? context.linkPatches
        : [],
      revalidations: Array.isArray(context.revalidations)
        ? context.revalidations
        : [],
      uncertainCalendarEventKeys: Array.isArray(
        context.uncertainCalendarEventKeys
      )
        ? context.uncertainCalendarEventKeys
        : undefined,
    };
  }
  return undefined;
}
