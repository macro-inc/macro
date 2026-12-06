import * as Deferred from 'effect/Deferred';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  type DriveAccount,
  DriveAccountScope,
  type DriveTrashRef,
  DriveTrashWrites,
} from '../context/drive-services';
import type { DriveTrashReads } from '../context/drive-source';
import { DriveWriteError } from '../core/drive-errors';
import { recordingTelemetry } from './drive-telemetry.test-helpers';
import { createDriveTrashSource } from './drive-trash';

const ALICE: DriveAccount = { userId: 'alice', session: 1 };

const NO_READS: DriveTrashReads = {
  items: () => [],
  isLoading: () => false,
  isFetching: () => false,
  isLoadingMore: () => false,
  hasMore: () => false,
  error: () => undefined,
  loadMore: async () => {},
  refresh: async () => {},
};

/**
 * Trash's writes in memory: rows named in `refuse` fail, and every write
 * waits for `gate` when one is set.
 */
function fakeTrash(options: { refuse?: string[] } = {}) {
  const log: string[] = [];
  let signedIn: DriveAccount | undefined = ALICE;
  let gate: Deferred.Deferred<void> | undefined;
  const write = (operation: 'restore' | 'delete', item: DriveTrashRef) =>
    Effect.gen(function* () {
      if (gate) yield* Deferred.await(gate);
      if (options.refuse?.includes(item.id)) {
        return yield* new DriveWriteError({ operation });
      }
      log.push(`${operation} ${item.id}`);
    });
  const telemetry = recordingTelemetry();
  const layer = Layer.mergeAll(
    Layer.succeed(DriveTrashWrites, {
      restore: (item) => write('restore', item),
      deleteForever: (item) => write('delete', item),
      refresh: (folders) =>
        Effect.sync(() => {
          log.push(folders ? 'refresh trash and folders' : 'refresh trash');
        }),
    }),
    Layer.succeed(DriveAccountScope, {
      current: () => signedIn,
      isCurrent: (account) =>
        signedIn?.userId === account.userId &&
        signedIn.session === account.session,
    }),
    telemetry.layer
  );
  return createRoot((dispose) => ({
    source: createDriveTrashSource(NO_READS, layer),
    log,
    interactions: telemetry.interactions,
    signIn: (account: DriveAccount | undefined) => {
      signedIn = account;
    },
    hold: () => {
      const held = Deferred.makeUnsafe<void>();
      gate = held;
      return () => Deferred.doneUnsafe(held, Effect.void);
    },
    dispose,
  }));
}

describe('createDriveTrashSource', () => {
  it('writes every row, counts the refusals, and reads folders again when one came back', async () => {
    const trash = fakeTrash({ refuse: ['c1'] });

    const answer = await trash.source.restoreItems([
      { id: 'd1', itemType: 'document' },
      { id: 'f1', itemType: 'project' },
      { id: 'c1', itemType: 'chat' },
    ]);

    expect(answer).toEqual({ restored: 2, failed: 1 });
    expect(trash.log).toEqual([
      'restore d1',
      'restore f1',
      'refresh trash and folders',
    ]);
    expect(trash.interactions.map((span) => span.attributes)).toEqual([
      { 'drive.items': 3, 'drive.trash.done': 2, 'drive.trash.failed': 1 },
    ]);
    trash.dispose();
  });

  it('deletes forever and reads only Trash again when no folder changed', async () => {
    const trash = fakeTrash();

    const answer = await trash.source.permanentlyDeleteItems([
      { id: 'c1', itemType: 'chat' },
    ]);

    expect(answer).toEqual({ deleted: 1, failed: 0 });
    expect(trash.log).toEqual(['delete c1', 'refresh trash']);
    expect(trash.interactions[0].name).toBe('drive.trash_delete_forever');
    trash.dispose();
  });

  it('reads nothing again when every write was refused', async () => {
    const trash = fakeTrash({ refuse: ['d1'] });

    const answer = await trash.source.restoreItems([
      { id: 'd1', itemType: 'document' },
    ]);

    expect(answer).toEqual({ restored: 0, failed: 1 });
    expect(trash.log).toEqual([]);
    trash.dispose();
  });

  it('writes nothing for an account that is no longer signed in', async () => {
    const trash = fakeTrash();
    trash.signIn({ userId: 'alice', session: 2 });

    const answer = await trash.source.restoreItems(
      [{ id: 'd1', itemType: 'document' }],
      ALICE
    );

    expect(answer).toEqual({ restored: 0, failed: 1 });
    expect(trash.log).toEqual([]);
    expect(trash.interactions[0].errors).toHaveLength(1);

    trash.signIn(undefined);
    expect(
      await trash.source.permanentlyDeleteItems([
        { id: 'd1', itemType: 'document' },
      ])
    ).toEqual({ deleted: 0, failed: 1 });
    trash.dispose();
  });

  it('skips the refresh when the account changes while the writes run', async () => {
    const trash = fakeTrash();
    const release = trash.hold();

    const answer = trash.source.restoreItems([
      { id: 'f1', itemType: 'project' },
    ]);
    trash.signIn({ userId: 'bob', session: 3 });
    release();

    expect(await answer).toEqual({ restored: 1, failed: 0 });
    expect(trash.log).toEqual(['restore f1']);
    trash.dispose();
  });

  it('finishes a write Drive closed under, with its refresh, and answers nothing', async () => {
    const trash = fakeTrash();
    const release = trash.hold();

    const answer = trash.source.restoreItems([
      { id: 'd1', itemType: 'document' },
    ]);
    trash.dispose();
    release();

    expect(await answer).toEqual({ restored: 0, failed: 0 });
    expect(trash.log).toEqual(['restore d1', 'refresh trash']);
  });
});
