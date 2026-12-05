/**
 * The channel directory reads whether the cache holds every channel from the
 * paged channel lane's checkpoint (`backfill-checkpoint.ts`, keyed by storage
 * generation and watched across tabs). The streamed sync keeps that same
 * checkpoint for its `channels` lane, so the directory needs no second source
 * and works the same whichever of the two filled the cache:
 *
 * - While the first pass runs and has not finished the lane, the leader
 *   touches the checkpoint as each stream starts and every
 *   `CHANNEL_TOUCH_MS`, through the waits between streams too, so the
 *   directory sees the lane alive (it pages the network itself after 30 s of
 *   silence). Touching ends when the sync stops to wait for a resume or hands
 *   over to the paged backfill.
 * - When a stream reports the lane done, or succeeds without it (the server
 *   leaves out a lane done since the pass began, so a result that reported
 *   it done was lost), the checkpoint completes with the pass's start, on
 *   this client's clock, as its watermark: a pass that began after the page
 *   loaded reread every channel.
 * - When the pass gives up on the lane, the lane is marked failed.
 *
 * The stream reports lanes when it ends, so a tab closed between the lane's
 * end and the stream's leaves the checkpoint for the next first pass.
 */
import type { CacheHost } from '@graphql-cache/host/types';
import { CHANNEL_DIRECTORY_LANE } from '../../channel/directory-lane';
import {
  initialSoupBackfillCheckpoint,
  loadSoupBackfillCheckpoint,
  markSoupBackfillLaneFailed,
  type SoupBackfillCheckpoint,
  saveSoupBackfillCheckpoint,
} from '../backfill-checkpoint';

/** The streamed sync's lane that lists every channel the viewer can see
 * (`crates/graphql/soup_sync_stream/src/catalog.rs`). */
export const STREAMED_CHANNEL_LANE = 'channels';

/** How often a running first pass touches the checkpoint: a third of the
 * directory's stall window. */
export const CHANNEL_TOUCH_MS = 10_000;

export type ChannelLaneCheckpoint = {
  /**
   * The lane is running. Resolves with the storage generation it touched,
   * which `complete` and `failed` must still find; `undefined` when the
   * cache cannot say.
   */
  touch(): Promise<string | undefined>;
  /** A pass that started at `startedAt` (ISO, this client's clock) finished
   * the lane in storage `generation`. */
  complete(generation: string, startedAt: string): Promise<void>;
  /** The pass gave up on the lane in storage `generation`. */
  failed(generation: string): Promise<void>;
};

/** The channel lane's checkpoint for `userId`, kept by the streamed sync.
 * Never rejects: a checkpoint it cannot keep reads as a stalled lane. */
export function channelLaneCheckpoint(
  userId: string,
  host: Pick<CacheHost, 'currentStorageGeneration'>
): ChannelLaneCheckpoint {
  const currentGeneration = async () => {
    try {
      return await host.currentStorageGeneration();
    } catch {
      return undefined;
    }
  };
  /** The saved checkpoint when it belongs to `generation`, else a new one. */
  const checkpointIn = (generation: string): SoupBackfillCheckpoint => {
    const saved = loadSoupBackfillCheckpoint(userId, CHANNEL_DIRECTORY_LANE);
    return saved.storageGeneration === generation
      ? saved
      : initialSoupBackfillCheckpoint(userId, generation);
  };
  return {
    async touch() {
      const generation = await currentGeneration();
      if (generation === undefined) return undefined;
      const checkpoint = checkpointIn(generation);
      // A pass in progress keeps the last completion, as a paged one does.
      // The count changes on every touch, so other tabs hear each one.
      saveSoupBackfillCheckpoint(
        {
          ...checkpoint,
          nextCursor: null,
          completed: false,
          pagesFetched: checkpoint.pagesFetched + 1,
        },
        CHANNEL_DIRECTORY_LANE
      );
      return generation;
    },
    async complete(generation, startedAt) {
      // A reset since the stream began wiped what it wrote.
      if ((await currentGeneration()) !== generation) return;
      const checkpoint = checkpointIn(generation);
      saveSoupBackfillCheckpoint(
        {
          ...checkpoint,
          nextCursor: null,
          completed: true,
          pagesFetched: checkpoint.pagesFetched + 1,
          scanStartedAt: null,
          updatedSince: startedAt,
          completedAt: new Date().toISOString(),
        },
        CHANNEL_DIRECTORY_LANE
      );
    },
    async failed(generation) {
      if ((await currentGeneration()) !== generation) return;
      markSoupBackfillLaneFailed(userId, CHANNEL_DIRECTORY_LANE, generation);
    },
  };
}
