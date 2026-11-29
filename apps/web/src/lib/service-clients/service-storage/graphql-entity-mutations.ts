import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { ThrownResultError } from '@core/util/result';
import { committedWithMissingRows } from '@graphql-cache/exchange/effect-errors';
import { networkRevalidated } from '@graphql-cache/exchange/network-revalidation-exchange';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import {
  optimisticMutationDispositionOf,
  type QueryRevalidation,
} from '@graphql-cache/exchange/optimistic';
import type { TypedDocumentNode } from '@graphql-typed-document-node/core';
import { type Span, Telemetry } from '@macro-inc/observability';
import type { AnyVariables, CombinedError, OperationContext } from '@urql/core';
import {
  DeleteEntitiesPermanentlyDocument,
  DuplicateEntitiesDocument,
  type DuplicateEntityInput,
  type EntityMutationPayloadFieldsFragment,
  type EntityRefInput,
  MoveEntitiesDocument,
  type MoveEntityInput,
  RestoreEntitiesDocument,
  TrashEntitiesDocument,
  UpdateEntitySharePoliciesDocument,
  type UpdateEntitySharePolicyInput,
} from './graphql/generated/graphql';
import { getEntityGraphqlClient } from './graphql-soup';

/** Moves resolve with their cache prediction once durably queued; the other
 * operations have no resolver and wait for the server's result. A result whose
 * effects failed to resolve, or whose rows or deletions the cache failed to
 * apply, says so (`effectsResolved: false`): the write committed, but its rows
 * did not all reach the cache. `effectsIncomplete` identifies a partial server
 * reply. `queued` says the cache queued the write with its
 * revalidations, which it reads once the write commits. `listsReadAgain` says the
 * client's exchange read every mounted list again, each successfully, before
 * the write settled (no live cache).
 * Never retry a failed/ambiguous GraphQL write through the REST transport. */
async function mutateEntities<Data, Variables extends AnyVariables>(
  operation: string,
  entities: readonly EntityRefInput[],
  document: TypedDocumentNode<Data, Variables>,
  variables: Variables,
  payload: (data: Data) => EntityMutationPayloadFieldsFragment,
  context: Partial<OperationContext> = {}
) {
  return Telemetry.span(`entity.${operation}`, async (span) => {
    span.setAttr('entity.count', entities.length);
    if (entities.length === 1) {
      span.setAttr('entity.id', entities[0].id);
      span.setAttr('entity.type', entities[0].type);
    }
    try {
      return await sendEntityMutations(
        span,
        operation,
        entities.length,
        document,
        variables,
        payload,
        context
      );
    } catch (error) {
      // A fixed message: server errors can echo entity names.
      span.error(`Entity ${operation} failed`);
      throw error;
    }
  });
}

type EntityMutationOutcome =
  EntityMutationPayloadFieldsFragment['results'][number];

function requireEntityMutationSuccess(outcome: EntityMutationOutcome) {
  if (outcome.__typename === 'GraphqlMutationError') {
    throw new ThrownResultError([
      { code: outcome.errorCode, message: outcome.message },
    ]);
  }
  return outcome;
}

async function mutateEntity<Data, Variables extends AnyVariables>(
  operation: string,
  entity: EntityRefInput,
  document: TypedDocumentNode<Data, Variables>,
  variables: Variables,
  payload: (data: Data) => EntityMutationPayloadFieldsFragment,
  context?: Partial<OperationContext>
) {
  const { results, ...status } = await mutateEntities(
    operation,
    [entity],
    document,
    variables,
    payload,
    context
  );
  return { ...requireEntityMutationSuccess(results[0]), ...status };
}

function isLegacySingletonCopyEffectsError(error: CombinedError): boolean {
  return (
    !error.networkError &&
    (error.response?.status ?? 0) < 500 &&
    error.graphQLErrors.length > 0 &&
    error.graphQLErrors.every(
      ({ path }) =>
        path?.[1] === 'results' && path[2] === 0 && path[3] === 'effects'
    )
  );
}

async function sendEntityMutations<Data, Variables extends AnyVariables>(
  span: Span,
  operation: string,
  count: number,
  document: TypedDocumentNode<Data, Variables>,
  variables: Variables,
  payload: (data: Data) => EntityMutationPayloadFieldsFragment,
  context: Partial<OperationContext>
) {
  // Its request, queue attempt and cache writes join this span's trace.
  const result = await getEntityGraphqlClient()
    .mutation(document, variables, {
      ...context,
      [TRACE_PARENT_CONTEXT_KEY]: span,
    })
    .toPromise();
  // A result's effects are its cache patches, resolved after the write
  // committed: failing to render them does not undo the mutation.
  // An older server can null the entire payload while resolving a committed
  // copy's effects. A singleton's effects resolver could only have run after
  // its sole write succeeded.
  const error = result.error;
  const committedSingletonCopy =
    result.data == null &&
    operation === 'duplicate' &&
    count === 1 &&
    error !== undefined &&
    isLegacySingletonCopyEffectsError(error);
  if (error && !committedWithMissingRows(result) && !committedSingletonCopy)
    throw error;
  const results: EntityMutationOutcome[] = result.data
    ? payload(result.data).results
    : committedSingletonCopy
      ? [{ __typename: 'GraphqlMutationSuccess', effects: [] }]
      : [];
  if (results.length !== count || results.some((outcome) => !outcome))
    throw new Error(`${operation} returned no unambiguous entity result`);
  const failures = results.filter(
    (outcome) => outcome.__typename === 'GraphqlMutationError'
  );
  span.setAttr('entity.failed_count', failures.length);
  if (failures[0]) {
    span.setAttr('entity.error_code', failures[0].errorCode);
    span.error(`Entity ${operation} failed`);
  }
  const listsReadAgain = networkRevalidated(result);
  if (result.error) {
    // The server returns the rows it could render and reports the others; the
    // caller keeps the returned rows and reads its lists again for the rest.
    span.setAttr('entity.effects_error', result.error.graphQLErrors[0].message);
    return {
      results: results.map((outcome) =>
        outcome.__typename === 'GraphqlMutationSuccess' && !outcome.effects
          ? { ...outcome, effects: [] }
          : outcome
      ),
      effectsIncomplete: true as const,
      effectsResolved: false,
      queued: false,
      listsReadAgain,
    };
  }
  const metadata = normalizedCacheResultMetadata(result);
  const cacheRejected =
    metadata?.source === 'live-network' &&
    metadata.cacheEffectsApplied === false;
  if (cacheRejected) span.setAttr('entity.cache_effects_applied', false);
  return {
    results,
    effectsResolved: !cacheRejected,
    queued: optimisticMutationDispositionOf(result)?.kind === 'queued',
    listsReadAgain,
  };
}

/** A move the cache predicts is queued, so the lists it cannot keep current are
 * named here and read again once the move commits, including on replay. */
export const moveGraphqlEntity = (
  input: MoveEntityInput,
  revalidations: readonly QueryRevalidation[]
) =>
  mutateEntity(
    'move',
    input.entity,
    MoveEntitiesDocument,
    { inputs: [input] },
    (data) => data.moveEntities,
    { optimisticMutation: { revalidations } }
  );

export const moveGraphqlEntities = (
  inputs: MoveEntityInput[],
  revalidations: readonly QueryRevalidation[],
  admissionTraceparent?: string,
  queueable = true
) =>
  mutateEntities(
    'move',
    inputs.map(({ entity }) => entity),
    MoveEntitiesDocument,
    { inputs },
    (data) => data.moveEntities,
    {
      optimisticMutation: queueable
        ? {
            revalidations,
            clientMetadata: admissionTraceparent
              ? { admissionTraceparent }
              : undefined,
          }
        : false,
    }
  );

export const trashGraphqlEntity = (entity: EntityRefInput) =>
  mutateEntity(
    'trash',
    entity,
    TrashEntitiesDocument,
    { entities: [entity] },
    (data) => data.trashEntities
  );

export const restoreGraphqlEntity = (entity: EntityRefInput) =>
  mutateEntity(
    'restore',
    entity,
    RestoreEntitiesDocument,
    { entities: [entity] },
    (data) => data.restoreEntities
  );

export const permanentlyDeleteGraphqlEntity = (entity: EntityRefInput) =>
  mutateEntity(
    'delete_permanently',
    entity,
    DeleteEntitiesPermanentlyDocument,
    { entities: [entity] },
    (data) => data.deleteEntitiesPermanently
  );

export const duplicateGraphqlEntity = (input: DuplicateEntityInput) =>
  mutateEntity(
    'duplicate',
    input.entity,
    DuplicateEntitiesDocument,
    { inputs: [input] },
    (data) => data.duplicateEntities
  );

export const duplicateGraphqlEntities = (inputs: DuplicateEntityInput[]) =>
  mutateEntities(
    'duplicate',
    inputs.map(({ entity }) => entity),
    DuplicateEntitiesDocument,
    { inputs },
    (data) => data.duplicateEntities
  );

export const updateGraphqlEntitySharePolicy = (
  input: UpdateEntitySharePolicyInput
) =>
  mutateEntity(
    'update_share_policy',
    input.entity,
    UpdateEntitySharePoliciesDocument,
    { inputs: [input] },
    (data) => data.updateEntitySharePolicies
  );
