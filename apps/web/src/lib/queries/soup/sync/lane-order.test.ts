import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { SYNC_LANE_ORDER, type SyncLaneOrderEntry } from './lane-order';

/** What the server's catalog tests expect each pass to plan, in order. */
const FIXTURE = resolve(
  __dirname,
  '../../../../../../../crates/graphql/soup_sync_stream/src/catalog/test/expected_lanes.json'
);

type FixtureLane = { id: string } | { calendar: string; months: number };

function fixtureOrder(pass: 'first' | 'second'): SyncLaneOrderEntry[] {
  const lanes: Record<string, FixtureLane[]> = JSON.parse(
    readFileSync(FIXTURE, 'utf8')
  );
  return (lanes[pass] ?? []).map((lane) =>
    'id' in lane ? lane.id : { calendar: lane.calendar }
  );
}

describe('sync lane order', () => {
  // The debug view lists lanes in this order; the server's catalog decides
  // it. Change `SYNC_LANE_ORDER` with the catalog and its fixture.
  it.each(['first', 'second'] as const)(
    'matches the server catalog’s %s pass',
    (pass) => {
      expect(SYNC_LANE_ORDER[pass]).toEqual(fixtureOrder(pass));
    }
  );
});
