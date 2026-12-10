import {
  MockLiveSyncSource,
  makeTestWAL,
} from '@macro-inc/collaboration/collab/testing';
import { describe, expect, it } from 'vitest';
import { deliverEditorState } from './flush';

describe('deliverEditorState', () => {
  it('delivers the update its own write queues before reporting', async () => {
    const live = new MockLiveSyncSource();
    const { wal } = makeTestWAL(live);
    await wal.ready();
    const update = new Uint8Array([1, 2, 3]);
    let appended: Promise<void> | undefined;

    const delivered = await deliverEditorState({
      // The sync engine appends a local change without awaiting its store write.
      write: async () => {
        appended = wal.append(update);
      },
      wal,
    });
    await appended;

    expect(delivered).toBe(true);
    expect(live.pushUpdate).toHaveBeenCalledExactlyOnceWith([update]);
  });

  it('reports an update the server did not acknowledge', async () => {
    const live = new MockLiveSyncSource();
    live.setPushResult(false);
    const { wal } = makeTestWAL(live);
    await wal.ready();
    const update = new Uint8Array([1]);
    let appended: Promise<void> | undefined;

    const delivered = await deliverEditorState({
      write: async () => {
        appended = wal.append(update);
      },
      wal,
    });
    // Sent before reporting, not by the append's own flush afterwards.
    expect(live.pushUpdate).toHaveBeenCalledWith([update]);
    await appended;

    expect(delivered).toBe(false);
  });
});
