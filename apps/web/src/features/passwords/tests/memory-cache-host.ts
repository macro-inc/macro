import type {
  AffectedOperationsListener,
  CacheHost,
  EnqueueOptimisticMutationArgs,
} from '@graphql-cache/host/types';
import {
  type ClaimedMutation,
  INITIAL_CACHE_REVISION,
  type MutationSettlement,
  type OptimisticLinkPatchWire,
  parseCacheRevision,
  type WriteResult,
} from '@graphql-cache/protocol';
import {
  type FieldNode,
  type FragmentDefinitionNode,
  type GraphQLSchema,
  getOperationAST,
  isAbstractType,
  isObjectType,
  Kind,
  parse,
  type SelectionSetNode,
  valueFromASTUntyped,
} from 'graphql';

/** A link from a stored value to an entity record. */
type Ref = { __ref: string };

type QueueEntry = {
  transactionId: string;
  args: EnqueueOptimisticMutationArgs;
  attemptCount: number;
  serverFailureCount: number;
  leased: boolean;
  leaseExpiresAtMs?: number;
  nextAttemptAtMs?: number;
  enqueuedAtMs: number;
};

/** What a persisted queue entry carries to the device's storage. */
export type PersistedMutation = Pick<
  EnqueueOptimisticMutationArgs,
  | 'uuid'
  | 'query'
  | 'operationName'
  | 'variables'
  | 'data'
  | 'linkPatches'
  | 'revalidations'
  | 'clientMetadata'
  | 'identityBindings'
>;

export type MemoryCacheHost = CacheHost & {
  /** Every normalized record held now, keyed `Type:id`, with the query root. */
  records(): Record<string, unknown>;
  /** Every entry the queue holds now. */
  queue(): PersistedMutation[];
  /** Every entry the queue ever held, sent or not. */
  everQueued(): PersistedMutation[];
};

const ROOT_QUERY = 'ROOT_QUERY';
const DELETION_TYPENAME = 'GraphqlCacheDeletion';

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const isRef = (value: unknown): value is Ref =>
  isObject(value) && typeof value.__ref === 'string';

/** Raised while reading a query whose fields the cache does not hold. */
class Miss extends Error {}

type Compiled = {
  kind: 'query' | 'mutation' | 'subscription';
  selectionSet: SelectionSetNode;
  fragments: Map<string, FragmentDefinitionNode>;
};

function compile(query: string, operationName?: string): Compiled {
  const document = parse(query);
  const operation = getOperationAST(document, operationName);
  if (!operation) throw new Error(`No operation in ${operationName ?? query}`);
  const fragments = new Map<string, FragmentDefinitionNode>();
  for (const definition of document.definitions)
    if (definition.kind === Kind.FRAGMENT_DEFINITION)
      fragments.set(definition.name.value, definition);
  return {
    kind: operation.operation,
    selectionSet: operation.selectionSet,
    fragments,
  };
}

/**
 * An in-memory stand-in for the cache engine: it normalizes what it is given
 * by the selection of the document that asks, as the engine does, so a field
 * no document selects never reaches a record, and keeps the durable mutation
 * queue (strict head, coalescing by UUID, leases). Optimistic answers are
 * written straight into the records rather than into a layer, which is all a
 * test that inspects what is held needs.
 */
export function createMemoryCacheHost(schema: GraphQLSchema): MemoryCacheHost {
  const records = new Map<string, Record<string, unknown>>([[ROOT_QUERY, {}]]);
  const watched = new Set<number>();
  const affectedListeners = new Set<AffectedOperationsListener>();
  const settledListeners = new Set<(settlement: MutationSettlement) => void>();
  const entries: QueueEntry[] = [];
  const everQueued: PersistedMutation[] = [];
  let revision = 0;
  let nextTransaction = 0;

  function typeMatches(condition: string | undefined, typename: unknown) {
    if (condition === undefined) return true;
    if (typeof typename !== 'string') return false;
    if (condition === typename) return true;
    const abstract = schema.getType(condition);
    const concrete = schema.getType(typename);
    return (
      isAbstractType(abstract) &&
      isObjectType(concrete) &&
      schema.isSubType(abstract, concrete)
    );
  }

  /** Fields a selection asks for of a value of `typename`, fragments flattened. */
  function fieldsOf(
    selectionSet: SelectionSetNode,
    fragments: Compiled['fragments'],
    typename: unknown
  ): FieldNode[] {
    return selectionSet.selections.flatMap((selection) => {
      if (selection.kind === Kind.FIELD) return [selection];
      if (selection.kind === Kind.INLINE_FRAGMENT)
        return typeMatches(selection.typeCondition?.name.value, typename)
          ? fieldsOf(selection.selectionSet, fragments, typename)
          : [];
      const fragment = fragments.get(selection.name.value);
      if (!fragment)
        throw new Error(`Unknown fragment ${selection.name.value}`);
      return typeMatches(fragment.typeCondition.name.value, typename)
        ? fieldsOf(fragment.selectionSet, fragments, typename)
        : [];
    });
  }

  function storageKey(field: FieldNode, variables: Record<string, unknown>) {
    if (!field.arguments?.length) return field.name.value;
    const args = Object.fromEntries(
      field.arguments.map((argument) => [
        argument.name.value,
        valueFromASTUntyped(argument.value, variables),
      ])
    );
    return `${field.name.value}(${JSON.stringify(args)})`;
  }

  function write(
    compiled: Compiled,
    variables: Record<string, unknown>,
    data: unknown
  ) {
    const writeValue = (
      selectionSet: SelectionSetNode | undefined,
      value: unknown
    ): unknown => {
      if (value === null || value === undefined) return null;
      if (Array.isArray(value))
        return value.map((entry) => writeValue(selectionSet, entry));
      if (!selectionSet || !isObject(value)) return structuredClone(value);
      if (
        value.__typename === DELETION_TYPENAME &&
        typeof value.graphqlTypeName === 'string' &&
        typeof value.entityId === 'string'
      )
        records.delete(`${value.graphqlTypeName}:${value.entityId}`);
      if (typeof value.__typename === 'string' && value.id != null) {
        const key = `${value.__typename}:${String(value.id)}`;
        const record = records.get(key) ?? {};
        writeFields(selectionSet, value, record);
        records.set(key, record);
        return { __ref: key };
      }
      const embedded: Record<string, unknown> = {};
      writeFields(selectionSet, value, embedded);
      return embedded;
    };
    const writeFields = (
      selectionSet: SelectionSetNode,
      value: Record<string, unknown>,
      target: Record<string, unknown>
    ) => {
      for (const field of fieldsOf(
        selectionSet,
        compiled.fragments,
        value.__typename
      )) {
        const responseKey = field.alias?.value ?? field.name.value;
        if (!(responseKey in value)) continue;
        target[storageKey(field, variables)] = writeValue(
          field.selectionSet,
          value[responseKey]
        );
      }
    };
    if (!isObject(data)) return;
    // Only a query's root fields are kept; a mutation or subscription
    // answer leaves only the entities it carries.
    const root: Record<string, unknown> =
      compiled.kind === 'query' ? (records.get(ROOT_QUERY) ?? {}) : {};
    writeFields(compiled.selectionSet, data, root);
  }

  function read(
    compiled: Compiled,
    variables: Record<string, unknown>
  ): unknown {
    const readValue = (
      selectionSet: SelectionSetNode | undefined,
      stored: unknown
    ): unknown => {
      if (stored === null || stored === undefined) return null;
      if (Array.isArray(stored))
        return stored
          .filter((entry) => !isRef(entry) || records.has(entry.__ref))
          .map((entry) => readValue(selectionSet, entry));
      if (isRef(stored)) {
        const record = records.get(stored.__ref);
        return record && selectionSet ? readFields(selectionSet, record) : null;
      }
      if (selectionSet && isObject(stored))
        return readFields(selectionSet, stored);
      return structuredClone(stored);
    };
    const readFields = (
      selectionSet: SelectionSetNode,
      source: Record<string, unknown>
    ) => {
      const result: Record<string, unknown> = {};
      for (const field of fieldsOf(
        selectionSet,
        compiled.fragments,
        source.__typename
      )) {
        const key = storageKey(field, variables);
        if (!(key in source)) throw new Miss();
        result[field.alias?.value ?? field.name.value] = readValue(
          field.selectionSet,
          source[key]
        );
      }
      return result;
    };
    return readFields(compiled.selectionSet, records.get(ROOT_QUERY) ?? {});
  }

  function applyLinkPatch(patch: OptimisticLinkPatchWire) {
    if (patch.recordRoot) throw new Error('Record-rooted patches unsupported');
    const compiled = compile(patch.query, patch.operationName);
    const variables: Record<string, unknown> = JSON.parse(patch.variablesJson);
    let container: Record<string, unknown> | undefined =
      records.get(ROOT_QUERY);
    let selectionSet: SelectionSetNode | undefined = compiled.selectionSet;
    let list: { owner: Record<string, unknown>; key: string } | undefined;
    for (const segment of patch.path) {
      if (!('field' in segment) || !container || !selectionSet)
        throw new Error('Unsupported link patch path');
      const field: FieldNode | undefined = fieldsOf(
        selectionSet,
        compiled.fragments,
        container.__typename
      ).find(
        (candidate) =>
          (candidate.alias?.value ?? candidate.name.value) === segment.field
      );
      if (!field) throw new Error(`No field ${segment.field} on the path`);
      const key = storageKey(field, variables);
      const next = container[key];
      list = { owner: container, key };
      selectionSet = field.selectionSet;
      container = isRef(next)
        ? records.get(next.__ref)
        : isObject(next)
          ? next
          : undefined;
    }
    const current = list ? list.owner[list.key] : undefined;
    if (!list || !Array.isArray(current))
      throw new Error('The cache holds no list on this path');
    const { operation } = patch;
    const others = current.filter(
      (entry) => !isRef(entry) || entry.__ref !== operation.entityKey
    );
    if (operation.kind === 'remove') list.owner[list.key] = others;
    else if (operation.kind === 'prependUnique')
      list.owner[list.key] = [{ __ref: operation.entityKey }, ...others];
    else throw new Error(`Unsupported link patch ${operation.kind}`);
  }

  function changed(origin?: number): WriteResult {
    revision += 1;
    const keys = [...watched].filter((key) => key !== origin);
    if (keys.length > 0)
      queueMicrotask(() => {
        for (const listener of affectedListeners) listener(keys);
      });
    return {
      revision: parseCacheRevision(String(revision)),
      revisionAdvanced: true,
      changed: [],
      affectedOps: [],
      reset: false,
    };
  }

  function readArgs(args: {
    opKey?: number;
    query: string;
    operationName?: string;
    variables?: Record<string, unknown>;
  }) {
    if (args.opKey !== undefined) watched.add(args.opKey);
    try {
      return {
        kind: 'hit' as const,
        data: read(
          compile(args.query, args.operationName),
          args.variables ?? {}
        ),
      };
    } catch (error) {
      if (error instanceof Miss) return { kind: 'miss' as const };
      throw error;
    }
  }

  function claimHead(
    nowMs: number,
    leaseExpiresAtMs: number
  ): ClaimedMutation | undefined {
    const head = entries[0];
    if (
      !head ||
      (head.leased && (head.leaseExpiresAtMs ?? Infinity) > nowMs) ||
      (head.nextAttemptAtMs !== undefined && head.nextAttemptAtMs > nowMs)
    )
      return undefined;
    head.leased = true;
    head.leaseExpiresAtMs = leaseExpiresAtMs;
    head.nextAttemptAtMs = undefined;
    head.attemptCount += 1;
    return {
      transactionId: head.transactionId,
      uuid: head.args.uuid,
      clientMetadata: head.args.clientMetadata,
      superseded: false,
      requiresConfirmation: false,
      leaseGeneration: String(head.attemptCount),
      query: head.args.query,
      operationName: head.args.operationName,
      variables: head.args.variables ?? {},
      attemptCount: head.attemptCount,
      serverFailureCount: head.serverFailureCount,
      enqueuedAtMs: head.enqueuedAtMs,
    };
  }

  function settle(
    transactionId: string,
    settlement: MutationSettlement
  ): QueueEntry | undefined {
    const index = entries.findIndex(
      (entry) => entry.transactionId === transactionId
    );
    const [entry] = index >= 0 ? entries.splice(index, 1) : [];
    queueMicrotask(() => {
      for (const listener of settledListeners) listener(settlement);
    });
    return entry;
  }

  const persisted = (args: EnqueueOptimisticMutationArgs): PersistedMutation =>
    structuredClone({
      uuid: args.uuid,
      query: args.query,
      operationName: args.operationName,
      variables: args.variables,
      data: args.data,
      linkPatches: args.linkPatches,
      revalidations: args.revalidations,
      clientMetadata: args.clientMetadata,
      identityBindings: args.identityBindings,
    });

  const host: MemoryCacheHost = {
    clientId: 'passwords-memory-cache',
    disabled: false,
    records: () => structuredClone(Object.fromEntries(records)),
    queue: () => entries.map((entry) => persisted(entry.args)),
    everQueued: () => structuredClone(everQueued),
    async currentRevision() {
      return parseCacheRevision(String(revision));
    },
    async currentStorageGeneration() {
      return '00000000-0000-4000-8000-0000000000aa';
    },
    async readQuery(args) {
      return readArgs(args);
    },
    async watchQuery(args) {
      const result = readArgs(args);
      const current = parseCacheRevision(String(revision));
      return result.kind === 'hit'
        ? { kind: 'hit', data: result.data, revision: current }
        : { kind: 'miss', revision: current };
    },
    async readRecordsByKeys() {
      return { revision: INITIAL_CACHE_REVISION, records: [] };
    },
    async search() {
      return { documents: [], nextCursor: null };
    },
    async entityFilter() {
      return { kind: 'unsupported' };
    },
    async calendarRange() {
      return { kind: 'unsupported' };
    },
    async calendarCommit() {
      return { kind: 'unsupported' };
    },
    async channelTimeline() {
      return { kind: 'unsupported' };
    },
    async channelTimelineCommit() {
      return { kind: 'unsupported' };
    },
    async channelTimelineEvict() {
      return { kind: 'unsupported' };
    },
    async channelTimelineStats() {
      return { kind: 'unsupported' };
    },
    async writeQuery(args) {
      if (args.opKey !== undefined) watched.add(args.opKey);
      write(
        compile(args.query, args.operationName),
        args.variables ?? {},
        args.data
      );
      return changed(args.opKey);
    },
    async hydrateQuery(args) {
      write(
        compile(args.query, args.operationName),
        args.variables ?? {},
        args.data
      );
      changed();
      return {
        kind: 'data',
        data: args.data,
        revision: parseCacheRevision(String(revision)),
      };
    },
    async enqueueOptimisticMutation(args, claim) {
      const replaced = entries.findIndex(
        (entry) => entry.args.uuid === args.uuid && !entry.leased
      );
      const transactionId = String(++nextTransaction);
      const entry: QueueEntry = {
        transactionId,
        args,
        attemptCount: 0,
        serverFailureCount: 0,
        leased: false,
        enqueuedAtMs: Date.now(),
      };
      const removed = replaced >= 0 ? entries[replaced] : undefined;
      if (removed) entries[replaced] = entry;
      else entries.push(entry);
      everQueued.push(persisted(args));
      write(
        compile(args.query, args.operationName),
        args.variables ?? {},
        args.data
      );
      for (const patch of args.linkPatches ?? []) applyLinkPatch(patch);
      const result = changed();
      const mutation = claimHead(claim.nowMs, claim.leaseExpiresAtMs);
      return {
        ...result,
        transactionId,
        upsertKind: removed
          ? {
              kind: 'replaced-pending',
              removedTransactionId: removed.transactionId,
            }
          : { kind: 'inserted' },
        initialClaim: mutation
          ? { kind: 'claimed', mutation }
          : { kind: 'not-runnable' },
      };
    },
    async inspectQueryVariants() {
      return [];
    },
    async inspectQuery() {
      return [];
    },
    async inspectMutations() {
      return entries.map((entry) => ({
        transactionId: entry.transactionId,
        uuid: entry.args.uuid,
        superseded: false,
        query: entry.args.query,
        operationName: entry.args.operationName,
        variables: entry.args.variables ?? {},
        clientMetadata: entry.args.clientMetadata,
        enqueuedAtMs: entry.enqueuedAtMs,
        optimisticData: entry.args.data,
      }));
    },
    async claimNextMutation(_owner, nowMs, leaseExpiresAtMs) {
      return claimHead(nowMs, leaseExpiresAtMs);
    },
    async deferOptimisticWrite(
      transactionId,
      _claim,
      nextAttemptAtMs,
      _error,
      serverFailure = false
    ) {
      const entry = entries.find(
        (candidate) => candidate.transactionId === transactionId
      );
      if (entry) {
        entry.leased = false;
        entry.nextAttemptAtMs = nextAttemptAtMs;
        if (serverFailure) entry.serverFailureCount += 1;
      }
      return { kind: 'deferred' };
    },
    async commitOptimisticWrite(transactionId, _claim, args) {
      const entry = settle(transactionId, {
        transactionId,
        status: 'committed',
      });
      write(
        compile(args.query, args.operationName),
        args.variables ?? {},
        args.data
      );
      return {
        kind: 'committed',
        revalidations: entry?.args.revalidations,
        ...changed(),
      };
    },
    async rollbackOptimisticWrite(transactionId, _claim, error) {
      const entry = settle(transactionId, {
        transactionId,
        status: 'permanently-failed',
        error,
      });
      return {
        kind: 'rolled-back',
        revalidations: entry?.args.revalidations,
        ...changed(),
      };
    },
    async invalidate(keys) {
      for (const key of keys) records.delete(key);
      return { revision: changed().revision, affectedOps: [] };
    },
    async deleteRecords(keys) {
      for (const key of keys) records.delete(key);
      return { revision: changed().revision, affectedOps: [] };
    },
    async teardown(opKey) {
      watched.delete(opKey);
    },
    async clear() {
      records.clear();
      records.set(ROOT_QUERY, {});
      return changed().revision;
    },
    onOpsAffected(listener) {
      affectedListeners.add(listener);
      return () => affectedListeners.delete(listener);
    },
    onCacheChanged() {
      return () => undefined;
    },
    onCacheGenerationChanged() {
      return () => undefined;
    },
    onChannelChanged() {
      return () => undefined;
    },
    onMutationSettled(listener) {
      settledListeners.add(listener);
      return () => settledListeners.delete(listener);
    },
    dispose() {},
  };
  return host;
}
