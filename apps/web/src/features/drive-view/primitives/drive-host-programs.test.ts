import type { EntityData } from '@entity';
import type * as Context from 'effect/Context';
import * as Deferred from 'effect/Deferred';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import * as ManagedRuntime from 'effect/ManagedRuntime';
import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  CurrentDriveSpan,
  DriveChat,
  DriveFolderOverlay,
  DriveNotifier,
  DriveObserved,
  DriveRefresh,
  DriveTelemetry,
  DriveUndoStack,
  DriveWrites,
} from '../context/drive-services';
import { DriveWriteError } from '../core/drive-errors';
import type { DriveNotice } from '../core/drive-host-rules';
import { OPTIMISTIC_FOLDER_ID_PREFIX } from '../core/drive-optimistic-folders';
import {
  askAi,
  createFolderInline,
  driveHostLayer,
  moveWithUndo,
  recordDialogMove,
  renameInline,
  trashWithUndo,
  undoWithNotice,
} from './drive-host-programs';
import { createDriveRuntime } from './drive-runtime';
import { RecordingSpan, spanName } from './drive-telemetry.test-helpers';

type Writes = Context.Service.Shape<typeof DriveWrites>;

const VIEWER = 'viewer';

const doc = (id: string, projectId?: string): EntityData => ({
  type: 'document',
  id,
  name: `${id}.md`,
  ownerId: VIEWER,
  projectId,
});

const folder = (id: string, projectId?: string): EntityData => ({
  type: 'project',
  id,
  name: id,
  ownerId: VIEWER,
  projectId,
});

const failed = (operation: 'move' | 'trash' | 'rename' | 'create_folder') =>
  Effect.fail(new DriveWriteError({ operation }));

/**
 * Drive on in-memory services: writes go to `log` under the span they ran
 * in, notices and Undo buttons are kept for the test to read and press.
 */
function fakeDrive(
  writes: Partial<Writes> = {},
  observed: Record<string, { name: string; projectId: string | null }> = {}
) {
  const log: { write: string; span: string | undefined }[] = [];
  const notices: DriveNotice[] = [];
  const undoButtons: Effect.Effect<void>[] = [];
  const overlay: string[] = [];
  const interactions: RecordingSpan[] = [];
  const write = (entry: string) =>
    Effect.flatMap(CurrentDriveSpan, (span) =>
      Effect.sync(() => {
        log.push({ write: entry, span: spanName(span) });
      })
    );
  const ids = (entities: readonly { id: string }[]) =>
    entities.map((entity) => entity.id).join(',');
  const shown = (id: string) =>
    id.startsWith(OPTIMISTIC_FOLDER_ID_PREFIX) ? 'temp' : id;

  const services = Layer.mergeAll(
    Layer.succeed(DriveWrites, {
      moveBatch: (entities, to) =>
        write(`move ${ids(entities)} -> ${to?.id ?? 'root'}`),
      moveItem: (entity, to) =>
        write(`move ${entity.id} -> ${to?.id ?? 'root'}`),
      rename: (entity, name) => write(`rename ${entity.id} ${name}`),
      trash: (entity) => write(`trash ${entity.id}`),
      restore: (entity) => write(`restore ${entity.id}`),
      createFolder: (name) => Effect.as(write(`create ${name}`), 'real-id'),
      duplicate: (entities) => write(`duplicate ${ids(entities)}`),
      unstar: () => write('unstar'),
      canDeleteDirectly: () => true,
      deleteDirectly: (entities) => write(`delete ${ids(entities)}`),
      ...writes,
    }),
    Layer.succeed(DriveRefresh, {
      lists: write('refresh lists'),
      folders: write('refresh folders'),
      trash: write('refresh trash'),
    }),
    Layer.succeed(DriveNotifier, {
      notify: (notice) => Effect.sync(() => notices.push(notice)),
      offerUndo: (notice, undo) =>
        Effect.sync(() => {
          notices.push(notice);
          undoButtons.push(undo);
        }),
    }),
    Layer.succeed(DriveTelemetry, {
      beginInteraction: (name) => {
        const span = new RecordingSpan(name);
        interactions.push(span);
        return { span, end: () => span.end() };
      },
      captureContext: () => new RecordingSpan('captured'),
      startSpan: (name) => new RecordingSpan(name),
    }),
    Layer.succeed(DriveObserved, {
      viewerId: () => VIEWER,
      entity: (entity) => observed[entity.id],
      folderName: (id) => `folder ${id}`,
    }),
    Layer.succeed(DriveFolderOverlay, {
      beginCreate: (f) => overlay.push(`create ${f.name}`),
      confirmCreate: (tempId, realId) =>
        overlay.push(`confirm ${shown(tempId)} ${realId}`),
      rollbackCreate: (id) => overlay.push(`rollback ${shown(id)}`),
      beginMove: (ids, parent) =>
        overlay.push(`move ${ids.join(',')} -> ${parent}`),
      rollbackMove: (ids) => overlay.push(`rollback move ${ids.join(',')}`),
      beginRename: (id, name) => overlay.push(`rename ${id} ${name}`),
      rollbackRename: (id) => overlay.push(`rollback rename ${id}`),
      beginTrash: (ids) => overlay.push(`trash ${ids.join(',')}`),
      rollbackTrash: (ids) => overlay.push(`rollback trash ${ids.join(',')}`),
    }),
    Layer.succeed(DriveChat, {
      mention: (entity) => `@${entity.id}`,
      open: () => Effect.void,
    })
  );
  const layer = driveHostLayer(services);
  const runtime = ManagedRuntime.make(layer);
  return {
    services,
    layer,
    run: <A, E>(
      program: Effect.Effect<
        A,
        E,
        Layer.Success<typeof services> | DriveUndoStack
      >
    ) => runtime.runPromise(program),
    log,
    writes: () => log.map((entry) => entry.write),
    notices,
    undoButtons,
    overlay,
    interactions,
  };
}

describe('moveWithUndo', () => {
  it('moves a selection in one request, under its interaction, and its Undo puts each item back', async () => {
    const drive = fakeDrive({}, { d1: { name: 'd1.md', projectId: 'f9' } });
    const moved = await drive.run(
      moveWithUndo([doc('d1', 'f1'), doc('d2')], 'f9', 'Archive')
    );

    expect(moved).toBe(true);
    expect(drive.log).toEqual([
      { write: 'move d1,d2 -> f9', span: 'drive.move' },
    ]);
    expect(drive.notices).toEqual([
      { kind: 'moved', count: 2, destination: 'Archive' },
    ]);
    const [interaction] = drive.interactions;
    expect(interaction.attributes).toEqual({
      'drive.moved_count': 2,
      'drive.failed_count': 0,
    });
    expect(interaction.ended).toBe(true);

    // d2 was observed nowhere, d1 still in the destination: both go back.
    await drive.run(drive.undoButtons[0]);
    expect(drive.writes().slice(1)).toEqual([
      'move d1 -> f1',
      'move d2 -> root',
      'refresh lists',
    ]);
    expect(drive.log.slice(1).every((entry) => entry.span !== undefined)).toBe(
      true
    );
    expect(drive.notices.at(-1)).toEqual({ kind: 'move_undone', count: 2 });
  });

  it('retries each item when the batch fails, so Undo records only what moved', async () => {
    const drive = fakeDrive({
      moveBatch: (entities, to) =>
        entities.length > 1 || entities[0].id === 'f2'
          ? failed('move')
          : Effect.flatMap(CurrentDriveSpan, (span) =>
              Effect.sync(() => {
                drive.log.push({
                  write: `move ${entities[0].id} -> ${to?.id}`,
                  span: spanName(span),
                });
              })
            ),
    });
    await drive.run(moveWithUndo([doc('d1'), folder('f2')], 'f9', 'Archive'));

    expect(drive.log).toEqual([
      { write: 'move d1 -> f9', span: 'drive.move_fallback' },
    ]);
    expect(drive.overlay).toEqual(['move f2 -> f9', 'rollback move f2']);
    expect(drive.notices).toEqual([
      { kind: 'moved', count: 1, destination: 'Archive' },
      { kind: 'move_failed' },
    ]);
    const latest = await drive.run(
      Effect.map(DriveUndoStack, (stack) => stack.latest())
    );
    expect(latest).toMatchObject({
      kind: 'move',
      items: [{ entity: { id: 'd1' }, previousProjectId: null }],
    });
  });

  it('finishes its bookkeeping when Drive closes mid-write', async () => {
    const release = Deferred.makeUnsafe<void>();
    const drive = fakeDrive({ moveBatch: () => Deferred.await(release) });
    const { runtime, closeDrive } = createRoot((dispose) => ({
      runtime: createDriveRuntime(drive.layer),
      closeDrive: dispose,
    }));
    const stack = runtime.runSync(DriveUndoStack);
    const moving = runtime.runOr(
      moveWithUndo([doc('d1')], 'f9', 'Archive'),
      'closed'
    );
    await Promise.resolve();
    closeDrive();
    Deferred.doneUnsafe(release, Effect.void);

    // The view is gone, so it hears nothing back; the move it started still
    // records its Undo and tells the viewer.
    expect(await moving).toBe('closed');
    expect(stack.size()).toBe(1);
    expect(drive.notices).toEqual([
      { kind: 'moved', count: 1, destination: 'Archive' },
    ]);
  });
});

describe('undoWithNotice', () => {
  it('says how an Undo went when Drive closes while it runs', async () => {
    const started = Deferred.makeUnsafe<void>();
    const release = Deferred.makeUnsafe<void>();
    const drive = fakeDrive({
      moveItem: () =>
        Deferred.succeed(started, undefined).pipe(
          Effect.andThen(Deferred.await(release)),
          Effect.andThen(failed('move'))
        ),
    });
    const { runtime, closeDrive } = createRoot((dispose) => ({
      runtime: createDriveRuntime(drive.layer),
      closeDrive: dispose,
    }));
    await runtime.run(moveWithUndo([doc('d1', 'f1')], 'f9', 'Archive'));

    const undoing = runtime.runOr(
      undoWithNotice((stack) => stack.undoLatest),
      'closed'
    );
    await Effect.runPromise(Deferred.await(started));
    closeDrive();
    Deferred.doneUnsafe(release, Effect.void);

    expect(await undoing).toBe('closed');
    expect(drive.notices.at(-1)).toEqual({ kind: 'undo_failed' });
  });
});

describe('recordDialogMove', () => {
  it('offers Undo while Drive is open, and once it closed only says where items went', async () => {
    const drive = fakeDrive();
    const archive = { id: 'f9', name: 'Archive' };
    await drive.run(recordDialogMove([doc('d1', 'f1')], archive));
    expect(drive.undoButtons).toHaveLength(1);

    await Effect.runPromise(
      recordDialogMove([doc('d2')], archive).pipe(
        Effect.provide(drive.services)
      )
    );
    expect(drive.notices).toEqual([
      { kind: 'moved', count: 1, destination: 'Archive' },
      { kind: 'moved', count: 1, destination: 'Archive' },
    ]);
    expect(drive.undoButtons).toHaveLength(1);
  });
});

describe('trashWithUndo', () => {
  it('trashes what the viewer owns with Undo and deletes the rest outright', async () => {
    const shared: EntityData = { ...doc('s1'), ownerId: 'someone-else' };
    const drive = fakeDrive();
    await drive.run(trashWithUndo([doc('d1'), folder('f1'), shared]));

    expect(drive.writes()).toEqual([
      'trash d1',
      'trash f1',
      'refresh trash',
      'refresh folders',
      'delete s1',
    ]);
    expect(drive.overlay).toEqual(['trash f1']);
    expect(drive.notices).toEqual([{ kind: 'trashed', count: 2 }]);

    await drive.run(drive.undoButtons[0]);
    expect(drive.writes()).toContain('restore f1');
    expect(drive.notices.at(-1)).toEqual({ kind: 'restored', count: 2 });
  });

  it('says Trash failed when nothing was trashed, and rolls the folder back', async () => {
    const drive = fakeDrive({ trash: () => failed('trash') });
    const trashed = await drive.run(trashWithUndo([folder('f1')]));

    expect(trashed).toBe(false);
    expect(drive.overlay).toEqual(['trash f1', 'rollback trash f1']);
    expect(drive.notices).toEqual([{ kind: 'trash_failed' }]);
    expect(drive.undoButtons).toEqual([]);
  });
});

describe('inline folder create and rename', () => {
  it('shows a folder at once and confirms it with the server id', async () => {
    const drive = fakeDrive();
    expect(await drive.run(createFolderInline('  Plans ', null))).toBe(
      'real-id'
    );
    expect(drive.overlay).toEqual(['create Plans', 'confirm temp real-id']);
  });

  it('removes the optimistic folder when the create fails', async () => {
    const drive = fakeDrive({ createFolder: () => failed('create_folder') });
    expect(await drive.run(createFolderInline('Plans', null))).toBeUndefined();
    expect(drive.overlay).toEqual(['create Plans', 'rollback temp']);
    expect(drive.notices).toEqual([{ kind: 'folder_create_failed' }]);
  });

  it('rolls a refused folder rename back and records nothing', async () => {
    const drive = fakeDrive({ rename: () => failed('rename') });
    expect(await drive.run(renameInline(folder('f1'), 'New'))).toBe(false);
    expect(drive.overlay).toEqual(['rename f1 New', 'rollback rename f1']);
    expect(drive.undoButtons).toEqual([]);
  });

  it('skips undoing a rename when the item was renamed again since', async () => {
    const drive = fakeDrive({}, { d1: { name: 'Newer', projectId: null } });
    await drive.run(renameInline(doc('d1'), 'New'));
    await drive.run(drive.undoButtons[0]);

    expect(drive.writes()).toEqual(['rename d1 New']);
    expect(drive.notices).toEqual([
      { kind: 'renamed' },
      { kind: 'undo_skipped' },
    ]);
  });
});

describe('askAi', () => {
  it('records a chat that failed to open on its interaction, which still ends', async () => {
    const drive = fakeDrive();
    const program = askAi({ selected: [doc('d1')] }).pipe(
      Effect.provide(
        Layer.succeed(DriveChat, {
          mention: (entity) => `@${entity.id}`,
          open: () =>
            Effect.fail(new DriveWriteError({ operation: 'open_chat' })),
        })
      ),
      Effect.flip
    );
    const error = await drive.run(program);

    expect(error.operation).toBe('open_chat');
    const [interaction] = drive.interactions;
    expect(interaction.name).toBe('drive.ask_ai');
    expect(interaction.errors).toEqual([error]);
    expect(interaction.ended).toBe(true);
  });
});
