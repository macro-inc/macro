import { readFile, writeFile } from 'node:fs/promises';
import { isDeepStrictEqual } from 'node:util';
import type { EntityData } from '@entity';
import {
  clearNotifiedFloors,
  raiseNotifiedFloor,
} from '@queries/soup/normalized-cache/notified-floor';
import {
  clearOwnTouchFloors,
  ownTouchStamp,
} from '@queries/soup/normalized-cache/own-touch';
import type { GraphqlEmailView } from '@service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupItem,
  mapGraphqlSoupItem,
} from '@service-storage/graphql-soup';
import fc from 'fast-check';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { soupItemGroupProperties } from '../grouped/api';
import { groupCachedMailByDate } from '../grouped/mail-date-groups';
import {
  isDisplayableSoupItem,
  mapApiSoupItemToEntity,
  mapSoupPageToEntityList,
} from '../transform-utils';
import { soupEntityKey } from './entity-input';
import { goldenFileText, readGoldenGroups } from './golden-codec';
import {
  graphqlSoupEntity,
  graphqlSoupRecordDisplayable,
  graphqlSoupRecordHasRow,
  graphqlSoupRecordListed,
  graphqlSoupRecordProperties,
} from './soup-entity';
import {
  fragmentRecordArbitraries,
  soupItemRecordArbitraries,
} from './soup-record-arbitrary';

// Both mappers call these; stand-ins keep the UI barrels out and still show
// what each mapper passed.
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: (block: unknown) => `default ${String(block)}`,
  itemToSafeName: (item: unknown) => `safe ${JSON.stringify(item)}`,
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));

beforeEach(() => {
  // Own-touch stamps and floor expiry read the clock.
  vi.useFakeTimers({ now: new Date('2026-11-28T12:00:00Z') });
});

afterEach(() => {
  vi.useRealTimers();
  clearNotifiedFloors();
  clearOwnTouchFloors();
});

const emailViews: Array<GraphqlEmailView | null | undefined> = [
  undefined,
  null,
  'ALL',
  'DRAFTS',
  'IMPORTANT',
  'INBOX',
  'OTHER',
  'SENT',
  'STARRED',
];

type Outcome = { value: unknown } | { error: string };

const outcome = (run: () => unknown): Outcome => {
  try {
    return { value: run() };
  } catch (error) {
    return { error: String(error) };
  }
};

/** What the REST-item composition this replaces produced. */
function composed(
  record: GraphqlSoupItem,
  emailView: GraphqlEmailView | null | undefined,
  stamps?: Stamps
) {
  const item = mapGraphqlSoupItem(record, { emailView });
  if (!item || !isDisplayableSoupItem(item)) return undefined;
  // As the attention feeds set them on the item before mapping it.
  return mapApiSoupItemToEntity(
    stamps
      ? {
          ...item,
          notified_at: stamps.notifiedAt,
          touched_at: stamps.touchedAt,
        }
      : item
  );
}

/** The cached-Mail date group a thread lands in. */
const mailBucket = (entity: EntityData) =>
  groupCachedMailByDate(
    { entities: [], groups: undefined, entitiesById: { [entity.id]: entity } },
    new Date('2026-11-28T12:00:00Z')
  ).groups?.[0]?.key;

type Stamps = { touchedAt: string | null; notifiedAt: string | null };

// Feed stamps ahead of the record's own, behind them, absent or null.
const stampValues = fc.constantFrom(
  null,
  '2031-01-01T00:00:00.000Z',
  '2020-01-01T00:00:00.000Z',
  '2026-11-01T00:00:00.000Z'
);
const stampDraws = fc.option(
  fc.record({ touchedAt: stampValues, notifiedAt: stampValues }),
  { nil: undefined }
);

const RUNS = Number(process.env.SOUP_ENTITY_RUNS ?? 300);
const FETCHER_SEED = 20_261_129;

// Every fragment a Soup row is selected with.
describe.each([
  'SoupItemFields',
  'SoupItemPreviewFields',
  'MailItemFields',
  'ChannelListItemFields',
])('graphqlSoupEntity over %s', (fragment) => {
  const types = [...fragmentRecordArbitraries(fragment)];

  it.each(types)(
    'equals the REST-item composition for every %s record',
    (_type, records) => {
      fc.assert(
        fc.property(
          records,
          fc.constantFrom(...emailViews),
          fc.boolean(),
          // A notified floor ahead of every server stamp, behind them, or none.
          fc.constantFrom(
            undefined,
            '2031-01-01T00:00:00Z',
            '2020-01-01T00:00:00Z'
          ),
          fc.boolean(),
          stampDraws,
          (raw, emailView, touched, notifiedFloor, showForeign, stamps) => {
            const record = raw as GraphqlSoupItem;
            // Resolving a floor can clear it, so each side starts from the
            // same floors.
            const run = (side: () => unknown) => {
              clearNotifiedFloors();
              clearOwnTouchFloors();
              if (touched) ownTouchStamp(record.id);
              if (notifiedFloor) raiseNotifiedFloor(record.id, notifiedFloor);
              return outcome(side);
            };
            const before = run(() => composed(record, emailView));
            expect(
              run(() => graphqlSoupEntity(record, { emailView }))
            ).toStrictEqual(before);
            // The attention feeds' stamps, set on the item before.
            if (stamps)
              expect(
                run(() => graphqlSoupEntity(record, { emailView, stamps }))
              ).toStrictEqual(run(() => composed(record, emailView, stamps)));

            if ('error' in before) return;
            const item = mapGraphqlSoupItem(record, { emailView });
            // Page coverage maps hidden rows too, without the displayable gate.
            expect(
              run(() =>
                graphqlSoupEntity(record, { emailView, includeHidden: true })
              )
            ).toStrictEqual(
              run(() => (item ? mapApiSoupItemToEntity(item) : undefined))
            );
            expect(graphqlSoupRecordHasRow(record)).toBe(item !== null);
            expect(graphqlSoupRecordDisplayable(record)).toBe(
              item !== null && isDisplayableSoupItem(item)
            );
            expect(graphqlSoupRecordProperties(record)).toStrictEqual(
              soupItemGroupProperties(item ?? undefined)
            );
            const entity = ('value' in before ? before.value : undefined) as
              | EntityData
              | undefined;
            if (item && entity) {
              // Pending deletes key the row pool by entity type, not item tag.
              expect(soupEntityKey({ type: entity.type, id: record.id })).toBe(
                soupEntityKey({ type: item.tag, id: record.id })
              );
              // Cached Mail buckets by the entity's sort stamp, not the raw one.
              if (item.tag === 'emailThread')
                expect(mailBucket(entity)).toBe(
                  mailBucket({ ...entity, sortTs: item.data.sortTs })
                );
            }
            const listedBefore =
              item !== null &&
              mapSoupPageToEntityList(
                { items: [item], next_cursor: undefined },
                { showSupportedForeignEntities: showForeign }
              ).length === 1;
            expect(
              graphqlSoupRecordListed(record, {
                showSupportedForeignEntities: showForeign,
              })
            ).toBe(listedBefore);
          }
        ),
        { numRuns: RUNS, seed: 12_406 }
      );
    }
  );
});

// The documents imperative fetchers read: exports, previews and lookups by id
// (`SoupPreviewPage`), and a channel opened by id (`ChannelDetailSoup`, which
// adds the unread edges).
describe.each(['SoupPreviewPage', 'ChannelDetailSoup'])(
  'graphqlSoupEntity over %s items',
  (operation) => {
    const types = [...soupItemRecordArbitraries(operation)];

    it.each(types)(
      'equals the two-mapper composition for every %s record',
      (_type, records) => {
        fc.assert(
          fc.property(
            records,
            fc.boolean(),
            fc.constantFrom(
              undefined,
              '2031-01-01T00:00:00Z',
              '2020-01-01T00:00:00Z'
            ),
            (raw, touched, notifiedFloor) => {
              const record = raw as GraphqlSoupItem;
              const run = (side: () => unknown) => {
                clearNotifiedFloors();
                clearOwnTouchFloors();
                if (touched) ownTouchStamp(record.id);
                if (notifiedFloor) raiseNotifiedFloor(record.id, notifiedFloor);
                return outcome(side);
              };
              // The fetchers mapped every REST item, then dropped the ones no
              // view may show; `graphqlSoupEntity` returns none for those.
              expect(run(() => graphqlSoupEntity(record))).toStrictEqual(
                run(() => composed(record, undefined))
              );
            }
          ),
          { numRuns: RUNS, seed: FETCHER_SEED }
        );
      }
    );
  }
);

// Spam and Trash pages (`MailFolderSoup`) add each thread's folder message
// and date (`pagePreview`), which the row shows instead of the shared fields.
describe('graphqlSoupEntity over MailFolderSoup items', () => {
  const types = [...soupItemRecordArbitraries('MailFolderSoup')];

  it.each(types)(
    'equals the two-mapper composition for every %s record',
    (_type, records) => {
      fc.assert(
        fc.property(
          records,
          fc.constantFrom<GraphqlEmailView>('SPAM', 'TRASH'),
          (raw, emailView) => {
            const record = raw as GraphqlSoupItem;
            const run = (side: () => unknown) => {
              clearNotifiedFloors();
              clearOwnTouchFloors();
              return outcome(side);
            };
            expect(
              run(() => graphqlSoupEntity(record, { emailView }))
            ).toStrictEqual(run(() => composed(record, emailView)));
          }
        ),
        { numRuns: RUNS, seed: FETCHER_SEED }
      );
    }
  );
});

// Goldens: fixed records per Soup document with what the REST-item
// composition produced for them, recorded once from that composition. They
// pin the mapping without it. Re-recording writes what `goldenOracle` returns
// now, so review every changed case before committing one.
const GOLDENS = 'src/lib/queries/soup/graphql/soup-entity.goldens.json';
const GOLDEN_SEED = 12_406;
const GOLDENS_PER_TYPE = 12;
// The fetcher documents select the fragments above, plus unread edges.
const FETCHER_GOLDENS_PER_TYPE = 6;
// Spam and Trash pages (`MailFolderSoup`) read only those two views.
const FOLDER_VIEWS: GraphqlEmailView[] = ['SPAM', 'TRASH'];
const GOLDEN_DOCUMENTS = [
  ['SoupItemFields', fragmentRecordArbitraries, emailViews],
  ['SoupItemPreviewFields', fragmentRecordArbitraries, emailViews],
  ['MailItemFields', fragmentRecordArbitraries, emailViews],
  ['ChannelListItemFields', fragmentRecordArbitraries, emailViews],
  ['SoupPreviewPage', soupItemRecordArbitraries, emailViews],
  ['ChannelDetailSoup', soupItemRecordArbitraries, emailViews],
  ['MailFolderSoup', soupItemRecordArbitraries, FOLDER_VIEWS],
] as const;

type GoldenInput = {
  record: GraphqlSoupItem;
  emailView: GraphqlEmailView | null | undefined;
  touched: boolean;
  notifiedFloor: string | undefined;
  showForeign: boolean;
  stamps: Stamps | undefined;
};

type GoldenExpected = {
  entity: Outcome;
  stamped?: Outcome;
  /** With `includeHidden`, when it differs from `entity`. */
  hidden?: Outcome;
  hasRow?: boolean;
  displayable?: boolean;
  properties?: unknown;
  listed?: boolean;
  /** The pending-delete key of the row, by its REST item tag. */
  key?: string;
  /** The cached-Mail date group of the thread's raw sort stamp. */
  mailBucket?: string | undefined;
};

/**
 * What a golden file holds of `GoldenExpected`: the stamped entity as the
 * fields its stamps changed, and properties only where they differ from the
 * entity's.
 */
type PackedExpected = Omit<GoldenExpected, 'stamped' | 'properties'> & {
  stamped?:
    | { outcome: Outcome }
    | { changes: Record<string, unknown>; removed: string[] };
  properties?: { value: unknown };
};

type GoldenCase = GoldenInput & { expected: PackedExpected };

const plainObject = (result: Outcome | undefined) =>
  result &&
  'value' in result &&
  result.value &&
  typeof result.value === 'object'
    ? (result.value as Record<string, unknown>)
    : undefined;

function packExpected(expected: GoldenExpected): PackedExpected {
  const { stamped, properties, ...rest } = expected;
  const packed: PackedExpected = rest;
  const base = plainObject(expected.entity);
  const after = plainObject(stamped);
  if (base && after)
    packed.stamped = {
      changes: Object.fromEntries(
        Object.entries(after).filter(
          ([key, value]) =>
            !(key in base) || !isDeepStrictEqual(base[key], value)
        )
      ),
      removed: Object.keys(base).filter((key) => !(key in after)),
    };
  else if (stamped) packed.stamped = { outcome: stamped };
  if (
    'properties' in expected &&
    !isDeepStrictEqual(properties, base?.properties)
  )
    packed.properties = { value: properties };
  return packed;
}

function unpackExpected(packed: PackedExpected): GoldenExpected {
  const { stamped, properties, ...rest } = packed;
  const expected: GoldenExpected = rest;
  const base = plainObject(packed.entity);
  if (stamped && 'outcome' in stamped) expected.stamped = stamped.outcome;
  else if (stamped && base) {
    const value: Record<string, unknown> = { ...base, ...stamped.changes };
    for (const key of stamped.removed) delete value[key];
    expected.stamped = { value };
  }
  if ('hasRow' in packed)
    expected.properties = properties ? properties.value : base?.properties;
  return expected;
}

/** Floors as the case had them when each side ran. */
function replay(input: GoldenInput, side: () => unknown): Outcome {
  clearNotifiedFloors();
  clearOwnTouchFloors();
  if (input.touched) ownTouchStamp(input.record.id);
  if (input.notifiedFloor)
    raiseNotifiedFloor(input.record.id, input.notifiedFloor);
  return outcome(side);
}

/** What the goldens hold for an input. */
function goldenOracle(input: GoldenInput): GoldenExpected {
  const { record, emailView, stamps } = input;
  const entity = replay(input, () => composed(record, emailView));
  const stamped = stamps
    ? replay(input, () => composed(record, emailView, stamps))
    : undefined;
  if ('error' in entity) return { entity, stamped };
  const item = mapGraphqlSoupItem(record, { emailView });
  const displayable = item !== null && isDisplayableSoupItem(item);
  const value = entity.value as EntityData | undefined;
  return {
    entity,
    stamped,
    hidden: displayable
      ? undefined
      : replay(input, () => (item ? mapApiSoupItemToEntity(item) : undefined)),
    hasRow: item !== null,
    displayable,
    properties: soupItemGroupProperties(item ?? undefined),
    listed:
      item !== null &&
      mapSoupPageToEntityList(
        { items: [item], next_cursor: undefined },
        { showSupportedForeignEntities: input.showForeign }
      ).length === 1,
    key:
      item && value
        ? soupEntityKey({ type: item.tag, id: record.id })
        : undefined,
    ...(item?.tag === 'emailThread' && value
      ? { mailBucket: mailBucket({ ...value, sortTs: item.data.sortTs }) }
      : {}),
  };
}

function goldenInputs(
  records: fc.Arbitrary<unknown>,
  views: ReadonlyArray<GraphqlEmailView | null | undefined>,
  perType: number
): GoldenInput[] {
  return fc
    .sample(
      fc.tuple(
        records,
        fc.constantFrom(...views),
        fc.boolean(),
        fc.constantFrom(
          undefined,
          '2031-01-01T00:00:00Z',
          '2020-01-01T00:00:00Z'
        ),
        fc.boolean(),
        stampDraws
      ),
      { numRuns: perType, seed: GOLDEN_SEED }
    )
    .map(
      ([record, emailView, touched, notifiedFloor, showForeign, stamps]) => ({
        record: record as GraphqlSoupItem,
        emailView,
        touched,
        notifiedFloor,
        showForeign,
        stamps,
      })
    );
}

describe('the recorded Soup entity goldens', () => {
  it('records or reads one case set per document', async () => {
    if (process.env.RECORD_SOUP_ENTITY_GOLDENS) {
      const groups = Object.fromEntries(
        GOLDEN_DOCUMENTS.map(([document, arbitraries, views]) => [
          document,
          [...arbitraries(document)].flatMap(([, records]) =>
            goldenInputs(
              records,
              views,
              arbitraries === soupItemRecordArbitraries
                ? FETCHER_GOLDENS_PER_TYPE
                : GOLDENS_PER_TYPE
            ).map(
              (input): GoldenCase => ({
                ...input,
                expected: packExpected(goldenOracle(input)),
              })
            )
          ),
        ])
      );
      await writeFile(
        GOLDENS,
        goldenFileText(
          {
            seed: GOLDEN_SEED,
            perType: GOLDENS_PER_TYPE,
            fetcherPerType: FETCHER_GOLDENS_PER_TYPE,
          },
          groups
        )
      );
      return;
    }
    const { groups } = readGoldenGroups<GoldenCase>(
      await readFile(GOLDENS, 'utf8')
    );
    expect(Object.keys(groups)).toEqual(
      GOLDEN_DOCUMENTS.map(([document]) => document)
    );
  });

  describe.each(GOLDEN_DOCUMENTS.map(([document]) => document))(
    '%s',
    (document) => {
      it('maps every recorded record as the goldens say', async () => {
        const { groups } = readGoldenGroups<GoldenCase>(
          await readFile(GOLDENS, 'utf8')
        );
        const cases = groups[document] ?? [];
        expect(cases.length).toBeGreaterThan(0);
        for (const { expected: packed, ...input } of cases) {
          const expected = unpackExpected(packed);
          const { record, emailView, stamps } = input;
          const at = `${record.__typename} ${record.id}`;
          expect(
            replay(input, () => graphqlSoupEntity(record, { emailView })),
            at
          ).toStrictEqual(expected.entity);
          if (stamps)
            expect(
              replay(input, () =>
                graphqlSoupEntity(record, { emailView, stamps })
              ),
              at
            ).toStrictEqual(expected.stamped);
          if ('error' in expected.entity) continue;
          expect(
            replay(input, () =>
              graphqlSoupEntity(record, { emailView, includeHidden: true })
            ),
            at
          ).toStrictEqual(expected.hidden ?? expected.entity);
          expect(graphqlSoupRecordHasRow(record), at).toBe(expected.hasRow);
          expect(graphqlSoupRecordDisplayable(record), at).toBe(
            expected.displayable
          );
          expect(graphqlSoupRecordProperties(record), at).toStrictEqual(
            expected.properties
          );
          expect(
            graphqlSoupRecordListed(record, {
              showSupportedForeignEntities: input.showForeign,
            }),
            at
          ).toBe(expected.listed);
          const entity = (
            'value' in expected.entity ? expected.entity.value : undefined
          ) as EntityData | undefined;
          if (!entity) continue;
          // Pending deletes key the row pool by entity type.
          expect(soupEntityKey({ type: entity.type, id: record.id }), at).toBe(
            expected.key
          );
          // Cached Mail buckets by the entity's sort stamp.
          if ('mailBucket' in expected)
            expect(mailBucket(entity), at).toBe(expected.mailBucket);
        }
      });
    }
  );
});
