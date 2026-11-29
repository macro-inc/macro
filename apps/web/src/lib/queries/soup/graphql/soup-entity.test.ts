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
