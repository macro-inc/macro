import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { SoupChannelDirectoryBackfillDocument } from '@service-storage/graphql/generated/graphql';
import { print, stripIgnoredCharacters } from 'graphql';
import { describe, expect, it } from 'vitest';
import { syncLaneQueries } from './lane-queries';

/**
 * The server's catalog tests plan and validate every lane with exactly what
 * this build sends, read from this fixture.
 */
const FIXTURE = resolve(
  __dirname,
  '../../../../../../../crates/graphql/soup_sync_stream/src/catalog/test/client_queries.json'
);

function fixtureContents(): string {
  const queries = syncLaneQueries();
  const sorted = Object.fromEntries(
    Object.keys(queries)
      .sort()
      .map((operation) => [operation, queries[operation]])
  );
  return `${JSON.stringify(sorted, null, 2)}\n`;
}

describe('sync lane queries', () => {
  it('match the server catalog tests fixture', () => {
    const contents = fixtureContents();
    if (process.env.UPDATE_SYNC_LANE_QUERIES === '1') {
      writeFileSync(FIXTURE, contents);
    }
    // Run with UPDATE_SYNC_LANE_QUERIES=1 to rewrite the fixture.
    expect(readFileSync(FIXTURE, 'utf8')).toBe(contents);
  });

  // A channel record missing a field the directory reads is left out of it,
  // so a streamed channel page must write every one.
  it('write every field the channel directory reads', () => {
    for (const operation of [
      'SoupBackfillSyncChannels',
      'SoupBackfillSyncChannelsWithMembers',
    ]) {
      expect(syncLaneQueries()[operation], operation).toContain(
        '...ChannelDirectoryFields'
      );
      expect(syncLaneQueries()[operation], operation).toContain(
        'fragment ChannelDirectoryFields on GraphqlSoupChannel'
      );
    }
  });

  // Device search finds a channel by its outside members. Devices without the
  // streamed sync fill channels through the paged backfill's channel lane, so
  // both lanes write them.
  it('write outside members on the paged channel lane too', () => {
    const outsideMembers = 'outsideMembers{name email domain}';
    expect(syncLaneQueries().SoupBackfillSyncChannelsWithMembers).toContain(
      outsideMembers
    );
    expect(
      stripIgnoredCharacters(print(SoupChannelDirectoryBackfillDocument))
    ).toContain(outsideMembers);
  });

  it('carry no client-only directives', () => {
    for (const [operation, query] of Object.entries(syncLaneQueries())) {
      expect(query, operation).not.toMatch(/@cacheOnly/);
    }
  });
});
