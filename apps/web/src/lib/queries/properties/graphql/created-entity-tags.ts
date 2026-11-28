import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { committedWithMissingRows } from '@graphql-cache/exchange/effect-errors';
import {
  optimisticMutationContext,
  optimisticMutationDispositionOf,
} from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { invalidateSoupEntity } from '@queries/soup/cache';
import { getActiveGraphqlSoupRevalidations } from '@queries/soup/graphql/active-queries';
import {
  type UpdateEntityPropertyOptionsInput,
  UpdateSoupEntityPropertyOptionsDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';

type CreatedEntityTagsInput = UpdateEntityPropertyOptionsInput & {
  entityType: 'DOCUMENT' | 'PROJECT';
};

/** The queue preserves the option additions and the Soup pages to reconcile. */
export async function saveCreatedEntityTags(input: CreatedEntityTagsInput) {
  const generation = cacheSessionGeneration.capture();
  await Telemetry.span('entity.set_creation_tags', async (span) => {
    span.setAttr('entity.id', input.entityId);
    span.setAttr('entity.type', input.entityType);
    const client = getGraphqlSoupClient();
    const result = await client
      .mutation(
        UpdateSoupEntityPropertyOptionsDocument,
        { input },
        {
          [TRACE_PARENT_CONTEXT_KEY]: span,
          ...optimisticMutationContext(
            {},
            {
              uuid: crypto.randomUUID(),
              authorizationEpoch: generation,
              // The preview effect lacks the notification snapshot required to
              // admit an unseen row, even for a normally maintained page.
              revalidations: getGraphqlCacheHost()
                ? getActiveGraphqlSoupRevalidations(client)
                : undefined,
            }
          ),
        }
      )
      .toPromise();

    if (!cacheSessionGeneration.isCurrent(generation)) return;

    if (optimisticMutationDispositionOf(result)?.kind === 'queued') return;
    if (result.error && !committedWithMissingRows(result)) throw result.error;
    if (!result.data?.updateSoupEntityPropertyOptions)
      throw new Error('The tag update returned no result');

    // The legacy REST list cache is independent of the normalized GraphQL row.
    invalidateSoupEntity(input.entityId);
  });
}
