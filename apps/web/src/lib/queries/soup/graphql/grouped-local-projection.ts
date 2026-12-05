import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { match } from 'ts-pattern';
import type {
  GroupedSoupInitialInput,
  GroupSoupQuery,
  SoupItemFieldsFragment,
} from '../../../service-clients/service-storage/graphql/generated/graphql';
import { propertyDateGroupKey } from '../grouped/date-ranges';
import {
  type GroupedSoupMembership,
  type ReconciledSoupBin,
  reconcileGroupedSoup,
} from '../grouped/reconciliation';
import type { LiveQuerySnapshot } from './create-predicate-query';
import { soupItemKey } from './reconciliation';

export type GroupedSoupBin =
  GroupSoupQuery['user']['groupSoup']['bins'][number];

/** Only complete selected grouping evidence can replace server membership. */
export function localSoupGroupKeys(
  item: SoupItemFieldsFragment,
  input: GroupedSoupInitialInput,
  now: Date
): string[] | undefined {
  return (
    match(input.groupBy.field)
      // Entity type cannot change for a normalized identity. Retain its server key.
      .with('ENTITY_TYPE', () => undefined)
      .with('PROJECT', () =>
        localSoupGroupKeys(
          item,
          {
            ...input,
            groupBy: {
              field: 'PROPERTY',
              propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
            },
          },
          now
        )
      )
      .with('PROPERTY', () => {
        if (!('properties' in item)) return undefined;
        const entityType = match(item)
          .with({ __typename: 'GraphqlSoupDocument' }, (item) =>
            item.subType?.__typename === 'GraphqlTaskSubType'
              ? 'TASK'
              : 'DOCUMENT'
          )
          .with({ __typename: 'GraphqlSoupEmailThread' }, () => 'THREAD')
          .with({ __typename: 'GraphqlSoupCrmCompany' }, () => 'COMPANY')
          .with({ __typename: 'GraphqlSoupCall' }, () => 'CALL_RECORD')
          .otherwise((item) => item.entityType);
        if (input.groupBy.entityType && input.groupBy.entityType !== entityType)
          return input.groupBy.bucketing ? [] : [''];
        const property = item.properties.find(
          (property) =>
            property.propertyDefinitionId === input.groupBy.propertyDefinitionId
        );
        const value = property?.value;
        if (input.groupBy.bucketing) {
          const date =
            value?.__typename === 'GraphqlDatePropertyValue'
              ? value
              : undefined;
          return [
            propertyDateGroupKey(date?.dateValue, input.groupBy.bucketing, {
              hasTime: date?.dateHasTime,
              timeZone: input.timeZone,
            }),
          ];
        }
        if (!value) return [''];
        const keys = match(value)
          .with(
            { __typename: 'GraphqlSelectOptionPropertyValue' },
            (value) => value.optionIds
          )
          .with(
            { __typename: 'GraphqlEntityReferencePropertyValue' },
            (value) => value.references.map((reference) => reference.entityId)
          )
          .with(
            { __typename: 'GraphqlLinkPropertyValue' },
            (value) => value.urls
          )
          // The server's lateral join puts scalar property values in Not Set.
          .otherwise(() => []);
        return keys.length ? [...new Set(keys)] : [''];
      })
      .with('DATE', () => {
        if (
          input.sortMethod !== 'CREATED_AT' &&
          input.sortMethod !== 'UPDATED_AT'
        )
          return undefined;
        const value =
          input.sortMethod === 'CREATED_AT'
            ? 'createdAt' in item
              ? item.createdAt
              : undefined
            : 'updatedAt' in item
              ? item.updatedAt
              : undefined;
        if (!value) return undefined;
        const timestamp = new Date(value);
        if (!Number.isFinite(timestamp.getTime())) return undefined;
        const day = (date: Date) =>
          Date.UTC(
            date.getUTCFullYear(),
            date.getUTCMonth(),
            date.getUTCDate()
          );
        const age = (day(now) - day(timestamp)) / 86_400_000;
        // Matches the grouped SQL CASE, including future timestamps (this_week).
        return [
          age === 0
            ? 'today'
            : age === 1
              ? 'yesterday'
              : age <= 6
                ? 'this_week'
                : age <= 13
                  ? 'last_week'
                  : age <= 30
                    ? 'this_month'
                    : age <= 60
                      ? 'last_month'
                      : 'older',
        ];
      })
      // An unknown grouping field (a newer server) keeps the server key.
      .exhaustive(() => undefined)
  );
}

/** Merge page evidence once per normalized identity; initial metadata wins. */
export function mergeGroupedSoupBins(
  pages: readonly GroupSoupQuery[]
): GroupedSoupBin[] {
  const bins = new Map<
    string,
    { metadata: GroupedSoupBin; items: Map<string, SoupItemFieldsFragment> }
  >();
  for (const page of pages) {
    for (const bin of page.user.groupSoup.bins) {
      let merged = bins.get(bin.key);
      if (!merged) {
        merged = { metadata: bin, items: new Map() };
        bins.set(bin.key, merged);
      }
      for (const item of bin.items) {
        const key = soupItemKey(item);
        if (!merged.items.has(key)) merged.items.set(key, item);
      }
    }
  }
  return [...bins.values()].map(({ metadata, items }) => ({
    ...metadata,
    items: [...items.values()],
  }));
}

/**
 * Apply the maintained filter result without treating bounded candidates as
 * complete bins. A candidate outside the baseline is shown only when a write
 * linked it into the list's cached pages (a create): that link proves it
 * adds one row to its group's total.
 */
export function projectLocalGroupedSoup(
  baseline: readonly GroupedSoupBin[],
  currentItems: ReadonlyMap<string, SoupItemFieldsFragment>,
  snapshot: LiveQuerySnapshot<SoupItemFieldsFragment>,
  input: GroupedSoupInitialInput,
  now: Date,
  untrustedKeys: ReadonlySet<string> = new Set()
): GroupedSoupBin[] {
  const displayOrders = new Map(
    baseline.map((bin) => [bin.key, bin.displayOrder])
  );
  const original = new Map(
    baseline.flatMap((bin) =>
      bin.items.map((item) => [soupItemKey(item), item] as const)
    )
  );
  const oldKeys = new Map<string, string[]>();
  for (const bin of baseline)
    for (const item of bin.items) {
      const key = soupItemKey(item);
      oldKeys.set(key, [...(oldKeys.get(key) ?? []), bin.key]);
    }
  const previousKeys = (key: string, item: SoupItemFieldsFragment) =>
    input.groupBy.field === 'PROPERTY' && !input.groupBy.bucketing
      ? untrustedKeys.has(key)
        ? undefined
        : localSoupGroupKeys(item, input, now)
      : oldKeys.get(key);
  const selected = new Map(
    snapshot.records.map((row) => [row.recordKey, row.record])
  );
  const surviving = new Set(snapshot.keys);
  // Rows a write linked into the cached pages (a create) that no server page
  // lists yet. Each joins the groups its own facts name, adding one to each
  // total. The cache cannot evaluate a record that has no server projection
  // facts yet, so one it does not select stays first until the list reads
  // again.
  const linked: ReconciledSoupBin[] = [];
  const linkedMembership = (
    key: string,
    item: SoupItemFieldsFragment
  ): GroupedSoupMembership[] => {
    const groupKeys = localSoupGroupKeys(item, input, now);
    if (!groupKeys?.length) return [];
    for (const groupKey of groupKeys)
      linked.push({
        key: groupKey,
        totalCount: 0,
        itemIds: [key],
        nextCursor: null,
      });
    return [{ id: key, previousGroupKeys: [], groupKeys }];
  };
  const unselected = [...currentItems].flatMap(([key, item]) =>
    original.has(key) || surviving.has(key) ? [] : linkedMembership(key, item)
  );
  const selectedEvidence = snapshot.keys.flatMap((key) => {
    const previous = original.get(key);
    const current = selected.get(key);
    if (!previous) {
      const item = currentItems.get(key);
      return item ? linkedMembership(key, current ?? item) : [];
    }
    return [
      {
        id: key,
        previousGroupKeys: previousKeys(key, previous),
        groupKeys: current
          ? localSoupGroupKeys(current, input, now)
          : undefined,
      },
    ];
  });
  const evidence = [...unselected, ...selectedEvidence];
  for (const [key, item] of original) {
    if (!surviving.has(key))
      evidence.push({
        id: key,
        previousGroupKeys: previousKeys(key, item),
        groupKeys: [],
      });
  }
  const bins = reconcileGroupedSoup(
    [
      ...baseline.map((bin) => ({
        ...bin,
        itemIds: bin.items.map(soupItemKey),
      })),
      ...linked,
    ],
    evidence
  );
  return bins.map((bin) => ({
    key: bin.key,
    displayOrder: displayOrders.get(bin.key) ?? null,
    label: bin.label ?? null,
    totalCount: bin.totalCount,
    nextCursor: bin.nextCursor,
    items: bin.itemIds.flatMap((key) => {
      const item =
        selected.get(key) ?? currentItems.get(key) ?? original.get(key);
      return item ? [item] : [];
    }),
  }));
}
