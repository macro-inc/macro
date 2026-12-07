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
import type { CodeReviewStack } from '@service-storage/generated/schemas';
import type { GraphqlEmailView } from '@service-storage/graphql/generated/graphql';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import fc from 'fast-check';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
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

// The mapper calls these; stand-ins keep the UI barrels out and still show
// what it passed.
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

// Goldens: fixed records per Soup document with what the REST-item
// composition (`mapGraphqlSoupItem`, `isDisplayableSoupItem`,
// `mapApiSoupItemToEntity`) produced for them, recorded from that composition
// before it was deleted. Re-recording writes what `goldenOracle` returns now,
// so review every changed case before committing one.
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
  /** The pending-delete key of the row. */
  key?: string;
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
/** What the goldens hold for an input. */
function goldenOracle(input: GoldenInput): GoldenExpected {
  const { record, emailView, stamps } = input;
  const entity = replay(input, () => graphqlSoupEntity(record, { emailView }));
  const stamped = stamps
    ? replay(input, () => graphqlSoupEntity(record, { emailView, stamps }))
    : undefined;
  if ('error' in entity) return { entity, stamped };
  const hasRow = graphqlSoupRecordHasRow(record);
  const displayable = graphqlSoupRecordDisplayable(record);
  const value = entity.value as EntityData | undefined;
  return {
    entity,
    stamped,
    hidden: displayable
      ? undefined
      : replay(input, () =>
          graphqlSoupEntity(record, { emailView, includeHidden: true })
        ),
    hasRow,
    displayable,
    properties: graphqlSoupRecordProperties(record),
    listed:
      hasRow &&
      graphqlSoupRecordListed(record, {
        showSupportedForeignEntities: input.showForeign,
      }),
    key: value ? soupEntityKey({ type: value.type, id: record.id }) : undefined,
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

describe('stored PR stack snapshots', () => {
  it('keeps source-scoped IDs and provider order, including a confirmed removal', async () => {
    const { groups } = readGoldenGroups<GoldenCase>(
      await readFile(GOLDENS, 'utf8')
    );
    const record = groups.SoupItemFields.find(
      ({ record }) => record.__typename === 'GraphqlSoupForeignEntity'
    )?.record;
    if (!record || record.__typename !== 'GraphqlSoupForeignEntity') {
      throw new Error('The recorded corpus must include a PR record');
    }
    const stack: CodeReviewStack = {
      id: 'native-stack',
      source: 'provider_native',
      position: 2,
      items: [
        {
          providerId: 'provider-base',
          number: 1,
          title: 'Base change',
          status: 'merged',
          url: 'https://github.com/owner/repo/pull/1',
        },
        {
          providerId: 'provider-tip',
          macroPrId: '00000000-0000-7000-8000-000000000002',
          number: 2,
          title: 'Tip change',
          status: 'draft',
          url: 'https://github.com/owner/repo/pull/2',
        },
      ],
    };
    expect(
      graphqlSoupEntity({ ...record, sourceMetadata: { stack } })
    ).toMatchObject({
      metadata: { stack },
    });
    expect(
      graphqlSoupEntity({ ...record, sourceMetadata: { stack: null } })
    ).toMatchObject({
      metadata: { stack: null },
    });
    expect(graphqlSoupEntity({ ...record, sourceMetadata: {} })).toMatchObject({
      metadata: { stack: undefined },
    });
  });
});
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
        }
      });
    }
  );
});
