import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
import type { SoupItemPreviewFieldsFragment } from '@service-storage/graphql/generated/graphql';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';

/**
 * The entity an attention feed row renders, or undefined when the app does
 * not list it. The feed's own notifications replace the entity's notification
 * edge, which would read every notification of a channel, including its
 * threads'. `stamps` are the feed's touched and attention stamps.
 */
export function attentionFeedEntity(
  entity: SoupItemPreviewFieldsFragment,
  stamps?: { touchedAt?: string | null; notifiedAt?: string | null }
) {
  return graphqlSoupEntity(
    { ...entity, notifications: [] } as GraphqlSoupItem,
    { stamps }
  );
}
