/**
 * @vitest-environment jsdom
 */

import { beforeEach, expect, it, vi } from 'vitest';
import { CHANNEL_DIRECTORY_LANE } from '../../channel/directory-lane';
import {
  loadSoupBackfillCheckpoint,
  soupBackfillLaneCompleted,
  soupBackfillLaneFailed,
} from '../backfill-checkpoint';
import { soupBackfillCheckpointKey } from '../backfill-contract';
import { channelLaneCheckpoint } from './channel-checkpoint';

const USER = 'macro|viewer@example.com';

function cache(generation: string) {
  const host = { currentStorageGeneration: vi.fn(async () => generation) };
  return { host, checkpoint: channelLaneCheckpoint(USER, host) };
}

beforeEach(() => localStorage.clear());

// The channel directory reads only this checkpoint, whichever sync ran.
it('completes the paged lane checkpoint with the pass start as its watermark', async () => {
  const { checkpoint } = cache('g1');
  expect(await checkpoint.touch()).toBe('g1');
  expect(soupBackfillLaneCompleted(USER, CHANNEL_DIRECTORY_LANE, 'g1')).toBe(
    false
  );

  await checkpoint.complete('g1', '2026-11-02T12:00:00.000Z');
  expect(soupBackfillLaneCompleted(USER, CHANNEL_DIRECTORY_LANE, 'g1')).toBe(
    true
  );
  expect(
    loadSoupBackfillCheckpoint(USER, CHANNEL_DIRECTORY_LANE)
  ).toMatchObject({
    storageGeneration: 'g1',
    completed: true,
    updatedSince: '2026-11-02T12:00:00.000Z',
  });

  // A later pass in progress keeps the lane complete.
  await checkpoint.touch();
  expect(soupBackfillLaneCompleted(USER, CHANNEL_DIRECTORY_LANE, 'g1')).toBe(
    true
  );
});

it('changes the stored checkpoint on every touch, so other tabs hear each one', async () => {
  const { checkpoint } = cache('g1');
  const key = soupBackfillCheckpointKey(USER, CHANNEL_DIRECTORY_LANE);
  await checkpoint.touch();
  const first = localStorage.getItem(key);
  await checkpoint.touch();
  // A storage event fires only for a value that changed.
  expect(localStorage.getItem(key)).not.toBe(first);
});

it('completes nothing in a storage the cache has since reset', async () => {
  const { host, checkpoint } = cache('g1');
  await checkpoint.touch();
  host.currentStorageGeneration.mockResolvedValue('g2');
  await checkpoint.complete('g1', '2026-11-02T12:00:00.000Z');
  expect(soupBackfillLaneCompleted(USER, CHANNEL_DIRECTORY_LANE, 'g1')).toBe(
    false
  );
  expect(soupBackfillLaneCompleted(USER, CHANNEL_DIRECTORY_LANE, 'g2')).toBe(
    false
  );
});

it('marks the lane failed until it runs again', async () => {
  const { checkpoint } = cache('g1');
  await checkpoint.failed('g1');
  expect(soupBackfillLaneFailed(USER, CHANNEL_DIRECTORY_LANE, 'g1')).toBe(true);
  await checkpoint.touch();
  expect(soupBackfillLaneFailed(USER, CHANNEL_DIRECTORY_LANE, 'g1')).toBe(
    false
  );
});
