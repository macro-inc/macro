import { readFile, writeFile } from 'node:fs/promises';
import { LIST_VIEWS } from '@app/constants/list-views';
import {
  entityMatchesProjectMembership,
  soupItemMatchesProjectMembership,
} from '@app/features/next-soup/filters/query-filters';
import {
  goldenFileText,
  readGoldenGroups,
} from '@queries/soup/graphql/golden-codec';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
import { fragmentRecordArbitraries } from '@queries/soup/graphql/soup-record-arbitrary';
import {
  clearOwnTouchFloors,
  ownTouchStamp,
} from '@queries/soup/normalized-cache/own-touch';
import { isDisplayableSoupItem } from '@queries/soup/transform-utils';
import type { GraphqlEmailView } from '@service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupItem,
  mapGraphqlSoupItem,
} from '@service-storage/graphql-soup';
import fc from 'fast-check';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createSoupViewEntityFilter,
  createSoupViewItemFilter,
  type SoupViewItemFilterSnapshot,
} from './soup-view-item-filter';

// The mappers' name and channel helpers pull in the app shell; the filters
// read neither.
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: (block: unknown) => `default ${String(block)}`,
  itemToSafeName: (item: unknown) => `safe ${JSON.stringify(item)}`,
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));

beforeEach(() => {
  vi.useFakeTimers({ now: new Date('2026-11-28T12:00:00Z') });
});

afterEach(() => {
  vi.useRealTimers();
  clearOwnTouchFloors();
});

const RUNS = Number(process.env.SOUP_ENTITY_RUNS ?? 300);

// Option and project ids from the generator's id and string pools.
const ids = fc.constantFrom<string>('a', 'b', 'viewer', '', 'Untitled');

const emailViews = fc.constantFrom<GraphqlEmailView | null | undefined>(
  undefined,
  null,
  'ALL',
  'DRAFTS',
  'IMPORTANT',
  'INBOX',
  'OTHER',
  'SENT',
  'STARRED'
);

const snapshots = fc.record({
  view: fc.constantFrom(...LIST_VIEWS, undefined),
  tab: fc.constantFrom(undefined, 'shared', 'mine'),
  userId: fc.constantFrom(undefined, 'viewer', 'a', ''),
  tagOptionIds: fc.uniqueArray(ids, { maxLength: 2 }),
  tagFilterMode: fc.constantFrom('any' as const, 'all' as const),
  membershipProject: fc.option(ids, { nil: undefined }),
  readFilter: fc.constantFrom('all' as const, 'unread' as const, 'read'),
  admitted: fc.uniqueArray(ids, { maxLength: 2 }),
  // A stand-in for the predicate store: any function of the entity.
  predicateIds: fc.option(fc.uniqueArray(ids, { maxLength: 2 }), {
    nil: undefined,
  }),
});

type SnapshotInput = typeof snapshots extends fc.Arbitrary<infer T> ? T : never;

function snapshotOf(input: SnapshotInput): SoupViewItemFilterSnapshot {
  const project = input.membershipProject;
  return {
    view: input.view,
    tab: input.tab,
    userId: input.userId,
    tagOptionIds: input.tagOptionIds,
    tagFilterMode: input.tagFilterMode,
    // As the project block builds it.
    membership:
      project === undefined
        ? undefined
        : {
            item: (item) => soupItemMatchesProjectMembership(item, project),
            entity: (entity) => entityMatchesProjectMembership(entity, project),
          },
    testPredicates: (entity) =>
      !input.predicateIds || input.predicateIds.includes(entity.id),
    filterContext: {},
    readFilter: input.readFilter,
    admittedIds: { current: new Set(input.admitted) },
  };
}

describe.each(['SoupItemFields', 'MailItemFields'])(
  'createSoupViewEntityFilter over %s',
  (fragment) => {
    it.each([...fragmentRecordArbitraries(fragment)])(
      'admits a %s entity exactly when the item filter admits its item',
      (_type, records) => {
        fc.assert(
          fc.property(
            records,
            snapshots,
            fc.boolean(),
            emailViews,
            (raw, input, touched, emailView) => {
              const record = raw as GraphqlSoupItem;
              // The recent view reads own-touch floors at filter time.
              const seed = () => {
                clearOwnTouchFloors();
                if (touched) ownTouchStamp(record.id);
              };
              // A group reader holds an entity only for a record the parent
              // projection mapped; `soup-entity.test.ts` checks the item path
              // rejects the others alike.
              seed();
              let entity: ReturnType<typeof graphqlSoupEntity>;
              try {
                entity = graphqlSoupEntity(record, { emailView });
              } catch {
                return;
              }
              const item = mapGraphqlSoupItem(record, { emailView });
              if (!item || !isDisplayableSoupItem(item)) {
                expect(entity).toBeUndefined();
                return;
              }
              if (!entity) throw new Error('a displayable row has an entity');
              const snapshot = snapshotOf(input);
              seed();
              // The one intended difference: the REST row for a calendar event
              // keeps its properties under `extra`, where the item tag filter
              // never looked, so a tag filter dropped every event. The entity
              // filter reads the event's properties, as the rendered-row
              // backstop (`entityMatchesTagFilter`) already did.
              const before = createSoupViewItemFilter(snapshot)(
                item.tag === 'calendarEvent'
                  ? ({
                      ...item,
                      data: {
                        ...item.data,
                        properties: item.data.extra?.properties,
                      },
                    } as typeof item)
                  : item
              );
              expect(createSoupViewEntityFilter(snapshot)(entity)).toBe(before);
            }
          ),
          { numRuns: RUNS, seed: 12_406 }
        );
      }
    );
  }
);

describe('the calendar event tag filter', () => {
  it('admits a tagged event the REST item filter dropped', () => {
    const records = fragmentRecordArbitraries('SoupItemFields').get(
      'GraphqlSoupCalendarEvent'
    );
    if (!records) throw new Error('the schema has calendar events');
    const tagged = fc
      .sample(records, { numRuns: 50, seed: 12_406 })
      .map((raw) => ({
        ...(raw as GraphqlSoupItem & {
          __typename: 'GraphqlSoupCalendarEvent';
        }),
        properties: [
          {
            __typename: 'GraphqlSoupProperty' as const,
            id: 'property',
            propertyDefinitionId: 'tags',
            displayName: 'Tags',
            dataType: 'SELECT_STRING',
            isMultiSelect: true,
            specificEntityType: null,
            isSystem: false,
            isMetadata: false,
            value: {
              __typename: 'GraphqlSelectOptionPropertyValue' as const,
              optionIds: ['tag'],
            },
          },
        ],
      }))
      .find((record) => {
        try {
          return graphqlSoupEntity(record as GraphqlSoupItem) !== undefined;
        } catch {
          return false;
        }
      });
    if (!tagged) throw new Error('a generated event maps');
    const record = tagged as GraphqlSoupItem;
    const snapshot: SoupViewItemFilterSnapshot = {
      view: undefined,
      tab: undefined,
      userId: 'viewer',
      tagOptionIds: ['tag'],
      tagFilterMode: 'any',
      membership: undefined,
      testPredicates: () => true,
      filterContext: {},
      readFilter: 'all',
      admittedIds: { current: new Set() },
    };
    const entity = graphqlSoupEntity(record);
    const item = mapGraphqlSoupItem(record);
    if (!entity || !item) throw new Error('the event maps');
    expect(createSoupViewEntityFilter(snapshot)(entity)).toBe(true);
    expect(createSoupViewItemFilter(snapshot)(item)).toBe(false);
  });
});

// Goldens: the records of `soup-entity.goldens.json`, each under two
// generated filter states, with what the REST item filter answered, recorded
// once from that filter. Re-recording writes what `filterGoldenOracle`
// answers now, so review every changed case before committing one.
const FILTER_GOLDENS =
  'src/features/next-soup/soup-view/soup-view-entity-filter.goldens.json';
const ENTITY_GOLDENS = 'src/lib/queries/soup/graphql/soup-entity.goldens.json';
const FILTER_DOCUMENTS = ['SoupItemFields', 'MailItemFields'] as const;
const SNAPSHOTS_PER_RECORD = 2;

// Half the filter states leave out the view, predicates and read filter, so
// the goldens hold admitted rows too: most generated states admit none.
const goldenSnapshots = fc.oneof(
  snapshots,
  snapshots.map((input) => ({
    ...input,
    view: undefined,
    predicateIds: undefined,
    readFilter: 'all' as const,
  }))
);

type EntityGolden = {
  record: GraphqlSoupItem;
  emailView: GraphqlEmailView | null | undefined;
  touched: boolean;
};

type FilterGolden = {
  /** The record's index in its document's entity goldens. */
  record: number;
  snapshot: SnapshotInput;
  admitted: boolean;
  /** What the REST item filter answered, where the entity filter differs. */
  restItemFilter?: boolean;
};

const seedTouch = (golden: EntityGolden) => {
  clearOwnTouchFloors();
  if (golden.touched) ownTouchStamp(golden.record.id);
};

const filterEntity = (golden: EntityGolden) => {
  seedTouch(golden);
  try {
    return graphqlSoupEntity(golden.record, { emailView: golden.emailView });
  } catch {
    return undefined;
  }
};

/** What the goldens hold for a displayable record under a filter state. */
function filterGoldenOracle(
  golden: EntityGolden,
  input: SnapshotInput
): Pick<FilterGolden, 'admitted' | 'restItemFilter'> | undefined {
  const item = mapGraphqlSoupItem(golden.record, {
    emailView: golden.emailView,
  });
  if (!item || !isDisplayableSoupItem(item) || !filterEntity(golden)) return;
  const snapshot = snapshotOf(input);
  seedTouch(golden);
  const rest = createSoupViewItemFilter(snapshot)(item);
  seedTouch(golden);
  // The REST row for a calendar event keeps its properties under `extra`,
  // where the item tag filter never looked; the entity filter reads them.
  const admitted = createSoupViewItemFilter(snapshot)(
    item.tag === 'calendarEvent'
      ? ({
          ...item,
          data: { ...item.data, properties: item.data.extra?.properties },
        } as typeof item)
      : item
  );
  return admitted === rest ? { admitted } : { admitted, restItemFilter: rest };
}

describe('the recorded soup view entity filter goldens', () => {
  it.each(FILTER_DOCUMENTS)(
    'admits each %s entity as the goldens say',
    async (document) => {
      const records = readGoldenGroups<EntityGolden>(
        await readFile(ENTITY_GOLDENS, 'utf8')
      ).groups[document];
      if (!records?.length) throw new Error('the entity goldens hold records');
      if (process.env.RECORD_SOUP_ENTITY_GOLDENS) {
        const inputs = fc.sample(goldenSnapshots, {
          numRuns: records.length * SNAPSHOTS_PER_RECORD,
          seed: 12_406,
        });
        const cases = inputs.flatMap((snapshot, index): FilterGolden[] => {
          const record = Math.floor(index / SNAPSHOTS_PER_RECORD);
          const golden = records[record];
          const answer = golden && filterGoldenOracle(golden, snapshot);
          return answer ? [{ record, snapshot, ...answer }] : [];
        });
        const path = FILTER_GOLDENS;
        const text = await readFile(path, 'utf8').catch(() => undefined);
        const groups = text ? readGoldenGroups<FilterGolden>(text).groups : {};
        await writeFile(
          path,
          goldenFileText(
            { seed: 12_406, snapshotsPerRecord: SNAPSHOTS_PER_RECORD },
            { ...groups, [document]: cases }
          )
        );
        return;
      }
      const cases = readGoldenGroups<FilterGolden>(
        await readFile(FILTER_GOLDENS, 'utf8')
      ).groups[document];
      expect(cases?.length).toBeGreaterThan(0);
      for (const golden of cases ?? []) {
        const source = records[golden.record];
        if (!source) throw new Error('a filter golden names its record');
        const entity = filterEntity(source);
        if (!entity) throw new Error('a filter golden has an entity');
        seedTouch(source);
        expect(
          createSoupViewEntityFilter(snapshotOf(golden.snapshot))(entity),
          `${source.record.__typename} ${source.record.id}`
        ).toBe(golden.admitted);
      }
    }
  );
});
