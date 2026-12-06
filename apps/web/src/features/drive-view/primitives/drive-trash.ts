import * as Effect from 'effect/Effect';
import * as Exit from 'effect/Exit';
import type * as Layer from 'effect/Layer';
import { match } from 'ts-pattern';
import {
  CurrentDriveSpan,
  type DriveAccount,
  DriveAccountScope,
  type DriveTelemetry,
  type DriveTrashRef,
  DriveTrashWrites,
} from '../context/drive-services';
import type {
  DriveTrashReads,
  DriveTrashSource,
} from '../context/drive-source';
import { DriveStaleAccountError } from '../core/drive-errors';
import { driveInteraction } from './drive-host-programs';
import { createDriveRuntime } from './drive-runtime';

type TrashChange = 'restore' | 'delete_forever';

/**
 * Restores or permanently deletes Trash rows for the account that asked.
 * Every row is written, whatever the others do; the Trash list (and the
 * folder tree, when a folder changed) is read again only if a write went
 * through and the same account is still signed in. Once started it runs to
 * the end, so closing Drive never leaves a write without its refresh.
 */
export const changeTrash = (
  change: TrashChange,
  targets: readonly DriveTrashRef[],
  expected?: DriveAccount
) =>
  Effect.gen(function* () {
    const accounts = yield* DriveAccountScope;
    const writes = yield* DriveTrashWrites;
    const account = expected ?? accounts.current();
    if (!account || !accounts.isCurrent(account)) {
      return yield* new DriveStaleAccountError();
    }
    const write = match(change)
      .with('restore', () => writes.restore)
      .with('delete_forever', () => writes.deleteForever)
      .exhaustive();
    const exits = yield* Effect.forEach(
      targets,
      (target) => Effect.exit(write(target)),
      { concurrency: 'unbounded' }
    );
    const done = exits.filter(Exit.isSuccess).length;
    const failed = targets.length - done;
    const span = yield* CurrentDriveSpan;
    span?.setAttr('drive.trash.done', done);
    span?.setAttr('drive.trash.failed', failed);
    if (done > 0 && accounts.isCurrent(account)) {
      yield* writes.refresh(
        targets.some((target) => target.itemType === 'project')
      );
    }
    return { done, failed };
  }).pipe(
    Effect.uninterruptible,
    driveInteraction(`drive.trash_${change}`, {
      'drive.items': targets.length,
    })
  );

/**
 * Trash's list and the writes that empty it. A write asked for by an account
 * that is no longer signed in fails every row without writing; one still
 * running when Drive closes finishes, but its answer is dropped (no row
 * counted either way), so a closed view shows no toast.
 */
export function createDriveTrashSource(
  reads: DriveTrashReads,
  services: Layer.Layer<DriveTrashWrites | DriveAccountScope | DriveTelemetry>
): DriveTrashSource {
  const runtime = createDriveRuntime(services);
  const run = (
    change: TrashChange,
    targets: readonly DriveTrashRef[],
    expected?: DriveAccount
  ) =>
    runtime.runOr(
      changeTrash(change, targets, expected).pipe(
        Effect.catchTag('DriveStaleAccountError', () =>
          Effect.succeed({ done: 0, failed: targets.length })
        )
      ),
      { done: 0, failed: 0 }
    );

  return {
    ...reads,
    restoreItems: async (targets, expected) => {
      const { done, failed } = await run('restore', targets, expected);
      return { restored: done, failed };
    },
    permanentlyDeleteItems: async (targets, expected) => {
      const { done, failed } = await run('delete_forever', targets, expected);
      return { deleted: done, failed };
    },
  };
}
