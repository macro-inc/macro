import type { GraphqlGroupByInput } from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';
import type { GroupByField, PropertyEntityType } from './types';

/** A grouped Soup list's grouping, as the GraphQL input names it. */
export function graphqlGroupByInput(
  groupBy: GroupByField
): GraphqlGroupByInput {
  return match(groupBy)
    .with({ type: 'date' }, () => ({ field: 'DATE' as const }))
    .with({ type: 'entity_type' }, () => ({
      field: 'ENTITY_TYPE' as const,
    }))
    .with({ type: 'project' }, () => ({ field: 'PROJECT' as const }))
    .with({ type: 'property' }, (field) => ({
      field: 'PROPERTY' as const,
      propertyDefinitionId: field.propertyDefinitionId,
      entityType: field.entityType,
      ...(field.bucketing && {
        bucketing: {
          type: 'DATE_RANGES' as const,
          ranges: field.bucketing.ranges,
          missingValueBucketKey: field.bucketing.missingValueBucketKey,
        },
      }),
    }))
    .exhaustive(() => ({ field: 'ENTITY_TYPE' as const }));
}

/**
 * The grouping a GraphQL group-by input names, which labels and orders the
 * list's groups: the inverse of {@link graphqlGroupByInput}. A field this
 * build does not know groups by entity type, as that function falls back to.
 */
export function groupByFieldOf(input: GraphqlGroupByInput): GroupByField {
  return match(input.field)
    .with('DATE', () => ({ type: 'date' as const }))
    .with('ENTITY_TYPE', () => ({ type: 'entity_type' as const }))
    .with('PROJECT', () => ({ type: 'project' as const }))
    .with('PROPERTY', () => ({
      type: 'property' as const,
      propertyDefinitionId: String(input.propertyDefinitionId ?? ''),
      ...(input.entityType && {
        entityType: input.entityType as PropertyEntityType,
      }),
      ...(input.bucketing && {
        bucketing: {
          type: 'date_ranges' as const,
          ranges: input.bucketing.ranges.map((range) => ({
            key: range.key,
            ...(range.start != null && { start: range.start }),
            ...(range.end != null && { end: range.end }),
          })),
          missingValueBucketKey: input.bucketing.missingValueBucketKey,
        },
      }),
    }))
    .exhaustive(() => ({ type: 'entity_type' as const }));
}
