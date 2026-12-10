import type { EntityData } from '@entity';
import { type Accessor, createMemo } from 'solid-js';
import { arrayEquals } from '../../../core/util/compareUtils';
import type { GroupSoupQuery } from '../../../service-clients/service-storage/graphql/generated/graphql';
import type { GraphqlSoupItem } from '../../../service-clients/service-storage/graphql-soup';
import { createKeyedProjection } from '../create-keyed-projection';
import { makeGroupComparator, resolveGroupMetaForKey } from '../grouped/api';
import type { GroupByField, GroupMeta } from '../grouped/types';
import type { SoupItemsData } from '../items';
import {
  groupedSoupBins,
  hasGroupedSoupBins,
} from './grouped-local-projection';
import { plainSoupRecord } from './plain-record';
import { soupItemKey } from './reconciliation';
import {
  graphqlSoupEntity,
  graphqlSoupRecordHasRow,
  graphqlSoupRecordListed,
  graphqlSoupRecordProperties,
} from './soup-entity';

// Only a property group reads these, and only for the first row of a bin.
const plainSoupProperties = (record: GraphqlSoupItem) =>
  graphqlSoupRecordProperties(plainSoupRecord(record));

/** Project each loaded row once; nested edits retain the other rows and bins. */
export function createGraphqlGroupedSoupProjection(
  source: Accessor<GroupSoupQuery | undefined>,
  groupBy: Accessor<GroupByField | undefined>,
  options: Accessor<{ showSupportedForeignEntities?: boolean }>
): Accessor<SoupItemsData | undefined> {
  const bins = createMemo(() => groupedSoupBins(source()));
  const records = createMemo(
    () => {
      const unique = new Map<string, GraphqlSoupItem>();
      for (const bin of bins())
        for (const item of bin.items) unique.set(soupItemKey(item), item);
      return [...unique.values()];
    },
    undefined,
    { equals: arrayEquals }
  );
  // Each record is mapped to its entity once, here; group readers and the
  // list both read that entity. `listed` is whether this view shows the row.
  const rows = createKeyedProjection(records, soupItemKey, (record) => {
    const rawRecord = plainSoupRecord(record);
    const entity = graphqlSoupEntity(rawRecord);
    return {
      id: rawRecord.id,
      hasRow: graphqlSoupRecordHasRow(rawRecord),
      entity,
      listed:
        entity !== undefined && graphqlSoupRecordListed(rawRecord, options()),
    };
  });
  const byId = createMemo(() => new Map(rows().map((row) => [row.id, row])));
  const recordsById = createMemo(
    () => new Map(records().map((record) => [record.id, record]))
  );
  const entitiesById = createMemo(() =>
    Object.fromEntries(
      rows().flatMap(({ id, entity }): [string, EntityData][] =>
        entity ? [[id, entity]] : []
      )
    )
  );
  const projectedGroups = createKeyedProjection(
    bins,
    (bin) => bin.key,
    (bin): GroupMeta => {
      const itemIds = bin.items.flatMap((record) =>
        byId().get(record.id)?.hasRow ? [record.id] : []
      );
      const field = groupBy();
      const first =
        field?.type === 'property'
          ? recordsById().get(itemIds[0] ?? '')
          : undefined;
      const resolved = resolveGroupMetaForKey(
        field,
        bin.key,
        first && plainSoupProperties(first)
      );
      return {
        key: bin.key,
        label: resolved?.label ?? bin.label ?? bin.key,
        displayOrder: bin.displayOrder ?? resolved?.displayOrder ?? null,
        totalCount: bin.totalCount,
        itemIds,
        nextCursor: bin.nextCursor ?? null,
      };
    }
  );
  const groups = createMemo(
    () => {
      const field = groupBy();
      return field
        ? [...projectedGroups()].sort(makeGroupComparator(field))
        : [];
    },
    undefined,
    { equals: arrayEquals }
  );
  const entities = createMemo(
    () =>
      groups().flatMap((group) =>
        group.itemIds.flatMap((id) => {
          const row = byId().get(id);
          return row?.listed && row.entity ? [row.entity] : [];
        })
      ),
    undefined,
    { equals: arrayEquals }
  );
  // Each result is a new snapshot: depend on whether there is one, not on it.
  const hasSource = createMemo(() => hasGroupedSoupBins(source()));
  return createMemo(() =>
    hasSource()
      ? {
          entities: entities(),
          groups: groups(),
          entitiesById: entitiesById(),
        }
      : undefined
  );
}
