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
import {
  isDisplayableSoupItem,
  mapApiSoupItemToEntity,
  mapSoupPageToEntityList,
} from '../transform-utils';
import { graphqlSoupEntity, graphqlSoupRecordListed } from './soup-entity';
import { fragmentRecordArbitraries } from './soup-record-arbitrary';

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
  emailView: GraphqlEmailView | null | undefined
) {
  const item = mapGraphqlSoupItem(record, { emailView });
  return item && isDisplayableSoupItem(item)
    ? mapApiSoupItemToEntity(item)
    : undefined;
}

const RUNS = Number(process.env.SOUP_ENTITY_RUNS ?? 300);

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
          (raw, emailView, touched, notifiedFloor, showForeign) => {
            clearNotifiedFloors();
            clearOwnTouchFloors();
            const record = raw as GraphqlSoupItem;
            if (touched) ownTouchStamp(record.id);
            if (notifiedFloor) raiseNotifiedFloor(record.id, notifiedFloor);
            const before = outcome(() => composed(record, emailView));
            const after = outcome(() =>
              graphqlSoupEntity(record, { emailView })
            );
            expect(after).toStrictEqual(before);

            if ('error' in before) return;
            const item = mapGraphqlSoupItem(record, { emailView });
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
