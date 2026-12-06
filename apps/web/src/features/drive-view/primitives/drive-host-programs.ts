import type { EntityData } from '@entity';
import { getEntityProjectId } from '@entity/types/entity';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import * as Cause from 'effect/Cause';
import * as Context from 'effect/Context';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import * as Option from 'effect/Option';
import {
  CurrentDriveSpan,
  DriveChat,
  DriveFolderOverlay,
  type DriveFolderRef,
  DriveNotifier,
  DriveObserved,
  DriveRefresh,
  DriveTelemetry,
  DriveUndoExecutors,
  DriveUndoStack,
  DriveWrites,
} from '../context/drive-services';
import { DriveWriteError } from '../core/drive-errors';
import {
  canMutateDriveEntity,
  type DriveAskAiContext,
  type DriveNotice,
  driveAskAiPrompt,
  isTrashableType,
  toUndoableRef,
  undoNotice,
} from '../core/drive-host-rules';
import {
  isOptimisticFolderId,
  OPTIMISTIC_FOLDER_ID_PREFIX,
} from '../core/drive-optimistic-folders';
import type {
  DriveUndoResult,
  MoveUndoItem,
  UndoableEntityRef,
} from '../core/drive-undo';
import { DRIVE_UNDO_STACK_LAYER } from './drive-undo';

/**
 * Drive's operations as Effect programs over its services. They hold the
 * rules (what moves, what Undo records, what the viewer is told); the
 * services hold the transport, so tests run them on in-memory layers.
 * Writes are uninterruptible: once sent, their bookkeeping finishes.
 */

const isFolder = (entity: Pick<EntityData, 'type'>) =>
  entity.type === 'project';

const recordError =
  (span: { error(error: unknown): void }) =>
  <A, E, R>(program: Effect.Effect<A, E, R>) =>
    Effect.tapCause(program, (cause) =>
      Effect.sync(() => {
        if (!Cause.hasInterruptsOnly(cause)) span.error(Cause.squash(cause));
      })
    );

/** Runs a program as one traced user interaction, findable by name. */
export const driveInteraction =
  (name: string, attributes: Record<string, string | number>) =>
  <A, E, R>(program: Effect.Effect<A, E, R>) =>
    Effect.acquireUseRelease(
      Effect.map(DriveTelemetry, (telemetry) =>
        telemetry.beginInteraction(name, attributes)
      ),
      (interaction) =>
        program.pipe(
          recordError(interaction.span),
          Effect.provideService(CurrentDriveSpan, interaction.span)
        ),
      (interaction) => Effect.sync(() => interaction.end())
    );

/** Runs a program in a child span of the running operation, if any. */
export const childSpan =
  (name: string) =>
  <A, E, R>(program: Effect.Effect<A, E, R>) =>
    Effect.flatMap(CurrentDriveSpan, (parent) =>
      parent
        ? Effect.acquireUseRelease(
            Effect.sync(() => parent.span(name)),
            (child) =>
              program.pipe(
                recordError(child),
                Effect.provideService(CurrentDriveSpan, child)
              ),
            (child) => Effect.sync(() => child.end())
          )
        : program
    );

const annotate = (attributes: Record<string, number>) =>
  Effect.map(CurrentDriveSpan, (span) => {
    for (const [key, value] of Object.entries(attributes)) {
      span?.setAttr(key, value);
    }
  });

/** Whether a write went through; a refused write is an answer, not a failure. */
const wentThrough = <E, R>(write: Effect.Effect<void, E, R>) =>
  Effect.match(write, { onSuccess: () => true, onFailure: () => false });

/** Reads the lists again, and the folder tree when folders changed. */
export const refreshDrive = (includeFolders: boolean) =>
  childSpan('drive.refresh')(
    Effect.flatMap(DriveRefresh, (refresh) =>
      Effect.all(
        [refresh.lists, includeFolders ? refresh.folders : Effect.void],
        {
          concurrency: 'unbounded',
          discard: true,
        }
      )
    )
  );

const refreshFolders = childSpan('drive.refresh_folders')(
  Effect.flatMap(DriveRefresh, (refresh) => refresh.folders)
);

/**
 * Undoes one recorded action in its own interaction, and says how it went.
 * An Undo once pressed runs to its notice, even when Drive closes meanwhile.
 */
export const undoWithNotice = (
  undo: (
    stack: Context.Service.Shape<typeof DriveUndoStack>
  ) => Effect.Effect<DriveUndoResult>
) =>
  driveInteraction(
    'drive.undo',
    {}
  )(
    Effect.gen(function* () {
      const stack = yield* DriveUndoStack;
      const notifier = yield* DriveNotifier;
      const notice = undoNotice(yield* undo(stack));
      if (notice) yield* notifier.notify(notice);
    })
  ).pipe(Effect.uninterruptible);

/** Tells the viewer what changed, with an Undo button for the recorded action. */
const offerUndo = Effect.fnUntraced(function* (
  notice: DriveNotice,
  undoId: string
) {
  const notifier = yield* DriveNotifier;
  // The button runs later, in the notifier's fiber: give it this program's
  // services.
  const services = Context.pick(
    DriveTelemetry,
    DriveUndoStack,
    DriveNotifier
  )(yield* Effect.context<DriveTelemetry | DriveUndoStack | DriveNotifier>());
  yield* notifier.offerUndo(
    notice,
    undoWithNotice((stack) => stack.undoById(undoId)).pipe(
      Effect.provideContext(services)
    )
  );
});

/** Creates a folder that shows at once and settles when the server answers. */
export const createFolderInline = (name: string, parentId: string | null) =>
  Effect.gen(function* () {
    const trimmed = name.trim();
    if (!trimmed || isOptimisticFolderId(parentId)) return undefined;
    const writes = yield* DriveWrites;
    const overlay = yield* DriveFolderOverlay;
    const observed = yield* DriveObserved;
    const notifier = yield* DriveNotifier;
    const tempId = `${OPTIMISTIC_FOLDER_ID_PREFIX}${crypto.randomUUID()}`;
    const nowIso = new Date().toISOString();
    overlay.beginCreate({
      id: tempId,
      name: trimmed,
      parentId,
      userId: observed.viewerId() ?? '',
      createdAt: nowIso,
      updatedAt: nowIso,
    });
    return yield* writes.createFolder(trimmed, parentId).pipe(
      Effect.tap((id) => Effect.sync(() => overlay.confirmCreate(tempId, id))),
      Effect.catch(() =>
        Effect.sync(() => overlay.rollbackCreate(tempId)).pipe(
          Effect.andThen(notifier.notify({ kind: 'folder_create_failed' })),
          Effect.as(undefined)
        )
      )
    );
  }).pipe(Effect.uninterruptible);

/** Renames an item in place and records the rename for Undo. */
export const renameInline = (entity: EntityData, nextName: string) =>
  Effect.gen(function* () {
    const trimmed = nextName.trim();
    if (!trimmed || trimmed === entity.name) return true;
    const writes = yield* DriveWrites;
    const overlay = yield* DriveFolderOverlay;
    const folder = isFolder(entity);
    if (folder) overlay.beginRename(entity.id, trimmed);
    const renamed = yield* wentThrough(writes.rename(entity, trimmed));
    if (!renamed) {
      if (folder) overlay.rollbackRename(entity.id);
      return false;
    }
    if (folder) yield* (yield* DriveRefresh).folders;
    const ref = toUndoableRef({ ...entity, name: trimmed });
    if (ref) {
      const undoId = yield* (yield* DriveUndoStack).recordRename({
        entity: ref,
        previousName: entity.name,
        nextName: trimmed,
      });
      yield* offerUndo({ kind: 'renamed' }, undoId);
    }
    return true;
  }).pipe(Effect.uninterruptible);

/**
 * Moves items into a folder, or Drive root, in one request; only when that
 * fails for several items does it retry each, so Undo records exactly what
 * moved.
 */
export const moveWithUndo = (
  entities: readonly EntityData[],
  destinationFolderId: string | null,
  destinationName: string
) =>
  driveInteraction('drive.move', { 'drive.item_count': entities.length })(
    Effect.gen(function* () {
      if (entities.length === 0 || isOptimisticFolderId(destinationFolderId)) {
        return false;
      }
      const mutable = entities.filter(
        (entity) => !(isFolder(entity) && isOptimisticFolderId(entity.id))
      );
      if (mutable.length === 0) return false;
      const writes = yield* DriveWrites;
      const overlay = yield* DriveFolderOverlay;
      const notifier = yield* DriveNotifier;
      const folderIds = mutable.filter(isFolder).map((entity) => entity.id);
      if (folderIds.length > 0) {
        overlay.beginMove(folderIds, destinationFolderId);
      }

      const folder: DriveFolderRef =
        destinationFolderId === null
          ? null
          : { id: destinationFolderId, name: destinationName };
      let moved: boolean[];
      if (yield* wentThrough(writes.moveBatch(mutable, folder))) {
        moved = mutable.map(() => true);
      } else if (mutable.length === 1) {
        moved = [false];
      } else {
        moved = yield* childSpan('drive.move_fallback')(
          Effect.forEach(
            mutable,
            (entity) => wentThrough(writes.moveBatch([entity], folder)),
            { concurrency: 'unbounded' }
          )
        );
      }
      const succeeded = mutable.filter((_, index) => moved[index]);
      const failed = mutable.filter((_, index) => !moved[index]);
      yield* annotate({
        'drive.moved_count': succeeded.length,
        'drive.failed_count': failed.length,
      });

      const failedFolderIds = failed
        .filter(isFolder)
        .map((entity) => entity.id);
      if (failedFolderIds.length > 0) overlay.rollbackMove(failedFolderIds);

      if (succeeded.length > 0) {
        // The move itself refreshes Soup lists; only a reparented folder
        // needs the folder tree read again.
        if (succeeded.some(isFolder)) yield* refreshFolders;
        const notice: DriveNotice =
          destinationFolderId === null
            ? { kind: 'moved_to_root', count: succeeded.length }
            : {
                kind: 'moved',
                count: succeeded.length,
                destination: destinationName,
              };
        const undoItems = succeeded.flatMap((entity): MoveUndoItem[] => {
          const ref = toUndoableRef(entity);
          const previousProjectId = getEntityProjectId(entity) || null;
          return ref && previousProjectId !== destinationFolderId
            ? [{ entity: ref, previousProjectId }]
            : [];
        });
        if (undoItems.length > 0) {
          const undoId = yield* (yield* DriveUndoStack).recordMove({
            items: undoItems,
            destinationFolderId,
            destinationName,
          });
          yield* offerUndo(notice, undoId);
        } else {
          yield* notifier.notify(notice);
        }
      }
      if (failed.length > 0) yield* notifier.notify({ kind: 'move_failed' });
      return succeeded.length > 0;
    })
  ).pipe(Effect.uninterruptible);

/**
 * Says where the Move dialog moved items. While Drive is open it records the
 * move, so the toast and Cmd+Z can undo it; once Drive closed it only says so.
 */
export const recordDialogMove = (
  snapshot: readonly EntityData[],
  folder: { id: string; name: string }
) =>
  Effect.gen(function* () {
    const notifier = yield* DriveNotifier;
    const changed = snapshot.flatMap((entity): MoveUndoItem[] => {
      const ref = toUndoableRef(entity);
      const previousProjectId = getEntityProjectId(entity) || null;
      return ref && previousProjectId !== folder.id
        ? [{ entity: ref, previousProjectId }]
        : [];
    });
    const notice: DriveNotice = {
      kind: 'moved',
      count: changed.length || snapshot.length,
      destination: folder.name,
    };
    const stack = yield* Effect.serviceOption(DriveUndoStack);
    if (changed.length === 0 || Option.isNone(stack)) {
      return yield* notifier.notify(notice);
    }
    const undoId = yield* stack.value.recordMove({
      items: changed,
      destinationFolderId: folder.id,
      destinationName: folder.name,
    });
    yield* offerUndo(notice, undoId).pipe(
      Effect.provideService(DriveUndoStack, stack.value)
    );
  }).pipe(Effect.uninterruptible);

/**
 * Moves what the viewer may trash to Trash, with Undo, and deletes what
 * Trash can't hold through the bulk delete.
 */
export const trashWithUndo = (entities: readonly EntityData[]) =>
  driveInteraction('drive.trash', { 'drive.item_count': entities.length })(
    Effect.gen(function* () {
      if (entities.length === 0) return false;
      const writes = yield* DriveWrites;
      const overlay = yield* DriveFolderOverlay;
      const notifier = yield* DriveNotifier;
      const viewerId = (yield* DriveObserved).viewerId();
      const soft = entities.filter(
        (entity) =>
          isTrashableType(entity.type) && canMutateDriveEntity(entity, viewerId)
      );
      const fallback = entities.filter((entity) => !soft.includes(entity));

      const softFolders = soft.filter(isFolder).map((entity) => entity.id);
      if (softFolders.length > 0) overlay.beginTrash(softFolders);

      let trashed: EntityData[] = [];
      if (soft.length > 0) {
        const outcomes = yield* Effect.forEach(
          soft,
          (entity) => wentThrough(writes.trash(entity)),
          { concurrency: 'unbounded' }
        );
        trashed = soft.filter((_, index) => outcomes[index]);
        const failedFolders = soft
          .filter((entity, index) => !outcomes[index] && isFolder(entity))
          .map((entity) => entity.id);
        if (failedFolders.length > 0) overlay.rollbackTrash(failedFolders);
        yield* annotate({ 'drive.trashed_count': trashed.length });

        if (trashed.length > 0) {
          // The trash write already updated Soup lists from its cache
          // effects; only Trash and the folder tree read again.
          const refresh = yield* DriveRefresh;
          yield* Effect.all(
            [
              refresh.trash,
              trashed.some(isFolder) ? refreshFolders : Effect.void,
            ],
            { concurrency: 'unbounded', discard: true }
          );
          const refs = trashed.flatMap((entity) => {
            const ref = toUndoableRef(entity);
            return ref ? [ref] : [];
          });
          const undoId = yield* (yield* DriveUndoStack).recordTrash(refs);
          yield* offerUndo({ kind: 'trashed', count: trashed.length }, undoId);
        } else {
          yield* notifier.notify({ kind: 'trash_failed' });
        }
      }

      // The bulk delete skips what it cannot delete (databases and forms the
      // viewer does not own): say so instead of reporting them deleted.
      const deletable = fallback.filter(writes.canDeleteDirectly);
      const softTrashFailed = soft.length > 0 && trashed.length === 0;
      if (deletable.length < fallback.length && !softTrashFailed) {
        yield* notifier.notify({ kind: 'trash_failed' });
      }
      if (deletable.length > 0) yield* writes.deleteDirectly(deletable);
      return trashed.length > 0 || deletable.length > 0;
    })
  ).pipe(Effect.uninterruptible);

export const duplicateEntities = (entities: readonly EntityData[]) =>
  driveInteraction('drive.duplicate', { 'drive.item_count': entities.length })(
    Effect.gen(function* () {
      yield* (yield* DriveWrites).duplicate(entities);
      yield* refreshDrive(entities.some(isFolder));
    })
  ).pipe(Effect.uninterruptible);

export const unstarFavorite = (favorite: Favorite) =>
  Effect.gen(function* () {
    const notifier = yield* DriveNotifier;
    yield* (yield* DriveWrites)
      .unstar(favorite)
      .pipe(
        Effect.catch(() => notifier.notify({ kind: 'favorites_update_failed' }))
      );
  }).pipe(Effect.uninterruptible);

/**
 * Files a database or form made from inside a folder into that folder: they
 * are created at root. The new item stays open even if filing fails.
 */
export const fileCreatedIntoFolder = (
  created: { id: string; blockName: 'database' | 'form' },
  folder: { id: string; name: string }
) =>
  Effect.gen(function* () {
    const notifier = yield* DriveNotifier;
    yield* (yield* DriveWrites)
      .moveItem(
        { id: created.id, type: created.blockName, name: created.blockName },
        folder
      )
      .pipe(
        Effect.andThen(
          notifier.notify({
            kind: 'filed_into_folder',
            destination: folder.name,
          })
        ),
        Effect.ignore
      );
  }).pipe(Effect.uninterruptible);

/** Opens an agent chat about the open folder, Drive area, or selection. */
export const askAi = (context: DriveAskAiContext | undefined) =>
  driveInteraction('drive.ask_ai', {
    'drive.selected_count': context?.selected?.length ?? 0,
  })(
    Effect.gen(function* () {
      const chat = yield* DriveChat;
      const prompt = driveAskAiPrompt(context, chat.mention);
      yield* chat.open(prompt.input, prompt.instructions);
    })
  );

/** Moves items back where an undone move found them. */
const undoMove = (
  items: readonly MoveUndoItem[],
  destinationFolderId: string | null
) =>
  Effect.gen(function* () {
    const writes = yield* DriveWrites;
    const observed = yield* DriveObserved;
    const failedItems: MoveUndoItem[] = [];
    let movedAny = false;
    let skippedAny = false;
    let touchedFolders = false;
    for (const item of items) {
      // Someone moved it again since: leave it where it is now.
      const now = observed.entity(item.entity);
      if (now && now.projectId !== destinationFolderId) {
        skippedAny = true;
        continue;
      }
      if (isFolder(item.entity)) touchedFolders = true;
      const previous = item.previousProjectId;
      const folder: DriveFolderRef = previous
        ? { id: previous, name: observed.folderName(previous) ?? previous }
        : null;
      if (yield* wentThrough(writes.moveItem(item.entity, folder))) {
        movedAny = true;
      } else {
        failedItems.push(item);
      }
    }
    if (movedAny) yield* refreshDrive(touchedFolders);
    return {
      failedItems,
      skipped: !movedAny && skippedAny && failedItems.length === 0,
    };
  });

const undoTrash = (items: readonly UndoableEntityRef[]) =>
  Effect.gen(function* () {
    const restorable = items.filter((item) => isTrashableType(item.type));
    if (restorable.length === 0) {
      return yield* new DriveWriteError({ operation: 'restore' });
    }
    const writes = yield* DriveWrites;
    const outcomes = yield* Effect.forEach(
      restorable,
      (item) => wentThrough(writes.restore(item)),
      { concurrency: 'unbounded' }
    );
    const failedItems = restorable.filter((_, index) => !outcomes[index]);
    if (failedItems.length < restorable.length) {
      yield* Effect.all(
        [(yield* DriveRefresh).trash, refreshDrive(items.some(isFolder))],
        { concurrency: 'unbounded', discard: true }
      );
    }
    return { failedItems };
  });

const undoRename = (
  entity: UndoableEntityRef,
  previousName: string,
  expectedCurrentName: string
) =>
  Effect.gen(function* () {
    // Renamed again since: keep the newer name.
    const now = (yield* DriveObserved).entity(entity);
    if (now && now.name !== expectedCurrentName) return 'skipped' as const;
    yield* (yield* DriveWrites).rename(entity, previousName);
    yield* refreshDrive(isFolder(entity));
    return 'undone' as const;
  });

/**
 * The undo executors, made of the programs above. They run in the fiber of
 * the undo that calls them, so its span reaches their writes and reads.
 */
export const DRIVE_UNDO_EXECUTORS_LAYER = Layer.effect(
  DriveUndoExecutors,
  Effect.gen(function* () {
    const services = Context.pick(
      DriveWrites,
      DriveRefresh,
      DriveObserved
    )(yield* Effect.context<DriveWrites | DriveRefresh | DriveObserved>());
    return DriveUndoExecutors.of({
      undoMove: (items, destinationFolderId) =>
        Effect.provideContext(undoMove(items, destinationFolderId), services),
      undoTrash: (items) => Effect.provideContext(undoTrash(items), services),
      undoRename: (entity, previousName, expectedCurrentName) =>
        Effect.provideContext(
          undoRename(entity, previousName, expectedCurrentName),
          services
        ),
    });
  })
);

/** The services Drive's programs run on, live or in tests. */
export type DriveHostServices =
  | DriveWrites
  | DriveRefresh
  | DriveNotifier
  | DriveTelemetry
  | DriveObserved
  | DriveFolderOverlay
  | DriveChat;

/** Drive's services and, built over them, its undo history. */
export const driveHostLayer = <E>(
  services: Layer.Layer<DriveHostServices, E>
) =>
  DRIVE_UNDO_STACK_LAYER.pipe(
    Layer.provide(DRIVE_UNDO_EXECUTORS_LAYER),
    Layer.provideMerge(services)
  );
