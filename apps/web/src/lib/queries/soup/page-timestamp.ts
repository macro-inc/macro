import type { EntityData } from '@entity/types/entity';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';

type SoupSortMethod = SoupInitialInput['sortMethod'];

/** Undefined means absent/unsupported; NaN retains an invalid timestamp as evidence. */
export function soupEntityTimestamp(
  entity: EntityData,
  sort: SoupSortMethod
): number | undefined {
  const timestamp = match(sort)
    .with('NOTIFIED_AT', () => entity.notifiedAt)
    .with('TOUCHED_BY_ME', () => entity.touchedAt)
    .with(
      'UPDATED_AT',
      () => entity.sortTs ?? entity.updatedAt ?? entity.createdAt
    )
    .otherwise(() => undefined);
  return timestamp == null ? undefined : new Date(timestamp).getTime();
}

/** Timestamp coverage of a fetched descending page, before local cache inserts
 * or view filters change its membership. Unsupported sorts have no time bound. */
export function soupPageTimestamp(
  entities: EntityData[],
  sort: SoupSortMethod
): number | undefined {
  let oldest = Infinity;
  for (const entity of entities) {
    const timestamp = soupEntityTimestamp(entity, sort);
    if (timestamp === undefined) continue;
    oldest = Math.min(oldest, timestamp);
  }
  return Number.isFinite(oldest) ? oldest : undefined;
}
