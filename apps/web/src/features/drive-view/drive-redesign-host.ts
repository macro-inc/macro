import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import {
  type CreatableName,
  runCreateAction,
} from '@app/features/command/Launcher';
import { openBulkEditModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import {
  makeCopyLinkAction,
  makeFavoriteAction,
  makeShareAction,
} from '@app/features/next-soup/actions';
import { t } from '@app/lib/i18n';
import { chatAttachmentMentionToMarkdown } from '@core/component/AI/util/chatAttachmentMention';
import { toast } from '@core/component/Toast/Toast';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import { fireAndForget } from '@core/util/fireAndForget';
import { type EntityData, getEntityProjectId } from '@entity';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import * as Effect from 'effect/Effect';
import * as FiberSet from 'effect/FiberSet';
import * as Layer from 'effect/Layer';
import { type Accessor, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import type { DriveHostActions } from './context/drive-context';
import type { DriveRedesignHostActions } from './context/drive-redesign-context';
import {
  DriveChat,
  type DriveEntityRef,
  DriveFolderOverlay,
  DriveNotifier,
  DriveObserved,
} from './context/drive-services';
import type { DriveFolderMetadata } from './context/drive-source';
import { DriveWriteError } from './core/drive-errors';
import {
  canMutateDriveEntity,
  type DriveNotice,
} from './core/drive-host-rules';
import { driveCreateDestinationLabel } from './core/location-label';
import {
  askAi,
  createFolderInline,
  driveHostLayer,
  duplicateEntities,
  fileCreatedIntoFolder,
  moveWithUndo,
  recordDialogMove,
  refreshDrive,
  renameInline,
  trashWithUndo,
  undoWithNotice,
  unstarFavorite,
} from './primitives/drive-host-programs';
import type { DriveOptimisticFoldersController } from './primitives/drive-optimistic-folders';
import { createDriveRuntime } from './primitives/drive-runtime';
import {
  createDriveUndoManager,
  type DriveUndoManager,
} from './primitives/drive-undo';
import {
  createDriveWritesLayer,
  DRIVE_REFRESH_LIVE,
  driveTelemetryLayer,
} from './queries/drive-host-services';

/**
 * Drive's composition root: the live services its Effect programs run on,
 * one runtime that lives as long as the Drive view, and the Promise face
 * views call. Rules live in `primitives/drive-host-programs.ts`; what stays
 * here is wiring and the dialogs Drive opens.
 */

type Tone = 'success' | 'failure' | 'alert';

/** How the viewer is told a notice. */
function noticeToast(notice: DriveNotice): { tone: Tone; message: string } {
  return match(notice)
    .with({ kind: 'moved' }, ({ count, destination }) => ({
      tone: 'success' as const,
      message: t('drive.toastMoved', { count, destination }),
    }))
    .with({ kind: 'moved_to_root' }, ({ count }) => ({
      tone: 'success' as const,
      message: t('drive.toastMovedToRoot', { count }),
    }))
    .with({ kind: 'renamed' }, () => ({
      tone: 'success' as const,
      message: t('entityActions.toastRenamed'),
    }))
    .with({ kind: 'trashed' }, ({ count }) => ({
      tone: 'success' as const,
      message: t('drive.toastTrashed', { count }),
    }))
    .with({ kind: 'filed_into_folder' }, ({ destination }) => ({
      tone: 'success' as const,
      message: t('drive.toastDatabaseMovedToFolder', { destination }),
    }))
    .with({ kind: 'move_failed' }, () => ({
      tone: 'failure' as const,
      message: t('entityActions.toastMoveToFolderFailed'),
    }))
    .with({ kind: 'trash_failed' }, () => ({
      tone: 'failure' as const,
      message: t('drive.toastTrashFailed'),
    }))
    .with({ kind: 'folder_create_failed' }, () => ({
      tone: 'failure' as const,
      message: t('drive.toastFolderCreateFailed'),
    }))
    .with({ kind: 'favorites_update_failed' }, () => ({
      tone: 'failure' as const,
      message: t('entityActions.toastFavoritesUpdateFailed'),
    }))
    .with({ kind: 'undo_skipped' }, () => ({
      tone: 'alert' as const,
      message: t('drive.toastUndoSkipped'),
    }))
    .with({ kind: 'undo_failed' }, () => ({
      tone: 'failure' as const,
      message: t('drive.toastUndoFailed'),
    }))
    .with({ kind: 'move_undone' }, ({ count }) => ({
      tone: 'success' as const,
      message: t('drive.toastMoveUndone', { count }),
    }))
    .with({ kind: 'restored' }, ({ count }) => ({
      tone: 'success' as const,
      message: t('drive.toastRestored', { count }),
    }))
    .with({ kind: 'rename_undone' }, () => ({
      tone: 'success' as const,
      message: t('drive.toastRenameUndone'),
    }))
    .exhaustive();
}

function showNotice(notice: DriveNotice) {
  const { tone, message } = noticeToast(notice);
  match(tone)
    .with('success', () => toast.success(message))
    .with('failure', () => toast.failure(message))
    .with('alert', () => toast.alert(message))
    .exhaustive();
}

/**
 * Toasts, with Undo buttons that live as long as Drive: closing Drive
 * interrupts nothing already undoing (undo is uninterruptible) but
 * dismisses the buttons, and a notice after that comes without one.
 */
const DRIVE_NOTIFIER_LIVE = Layer.effect(
  DriveNotifier,
  Effect.gen(function* () {
    const runUndo = yield* FiberSet.makeRuntime<never, void, never>();
    const openUndoToasts = new Set<number>();
    let closed = false;
    yield* Effect.addFinalizer(() =>
      Effect.sync(() => {
        closed = true;
        for (const toastId of openUndoToasts) toast.dismiss(toastId);
        openUndoToasts.clear();
      })
    );
    return DriveNotifier.of({
      notify: (notice) => Effect.sync(() => showNotice(notice)),
      offerUndo: (notice, undo) =>
        Effect.sync(() => {
          if (closed) return showNotice(notice);
          let toastId: number | undefined;
          toastId = toast.success(noticeToast(notice).message, {
            dismissStyle: 'icon',
            actionLayout: 'inline',
            duration: 10_000,
            onDismiss: () => {
              if (toastId != null) openUndoToasts.delete(toastId);
            },
            actions: [
              {
                label: t('entityActions.undo'),
                icon: ArrowCounterClockwiseIcon,
                onClick: () => {
                  if (toastId != null) toast.dismiss(toastId);
                  runUndo(undo);
                },
              },
            ],
          });
          if (toastId != null) openUndoToasts.add(toastId);
        }),
    });
  })
);

function chatMention(entity: EntityData): string | undefined {
  return match(entity)
    .with({ type: 'document' }, (document) =>
      chatAttachmentMentionToMarkdown({
        documentId: document.id,
        documentName: document.name,
        blockName: fileTypeToBlockName(document.fileType, true),
      })
    )
    .with({ type: 'project' }, (folder) =>
      chatAttachmentMentionToMarkdown({
        documentId: folder.id,
        documentName: folder.name,
        blockName: 'project',
      })
    )
    .with({ type: 'chat' }, { type: 'email' }, (item) =>
      chatAttachmentMentionToMarkdown({
        documentId: item.id,
        documentName: item.name,
        blockName: item.type,
      })
    )
    .otherwise(() => undefined);
}

const DRIVE_CHAT_LIVE = Layer.succeed(DriveChat, {
  mention: chatMention,
  open: (input, instructions) =>
    Effect.tryPromise({
      try: () => openChatWithInput(input, { instructions }),
      catch: (cause) => new DriveWriteError({ operation: 'open_chat', cause }),
    }),
});

const NO_FOLDER_OVERLAY = DriveFolderOverlay.of({
  beginCreate: () => {},
  confirmCreate: () => {},
  rollbackCreate: () => {},
  beginMove: () => {},
  rollbackMove: () => {},
  beginRename: () => {},
  rollbackRename: () => {},
  beginTrash: () => {},
  rollbackTrash: () => {},
});

export function createDriveRedesignHost(options: {
  userId: Accessor<string | undefined>;
  projectId: Accessor<string | undefined>;
  folders: Accessor<DriveFolderMetadata[]>;
  items?: Accessor<readonly { entity: EntityData }[]>;
  baseActions: DriveHostActions;
  optimisticFolders?: DriveOptimisticFoldersController;
}): { host: DriveRedesignHostActions; undo: DriveUndoManager } {
  const favoriteAction = makeFavoriteAction();
  const shareAction = makeShareAction();
  const copyLinkAction = makeCopyLinkAction({ silent: false });

  const observedEntity = (entity: DriveEntityRef) => {
    if (entity.type === 'project') {
      const folder = options.folders().find((f) => f.id === entity.id);
      if (folder) {
        return { name: folder.name, projectId: folder.parentId ?? null };
      }
    }
    const row = options.items?.().find((item) => item.entity.id === entity.id);
    if (!row) return undefined;
    return {
      name: row.entity.name,
      projectId: getEntityProjectId(row.entity) || null,
    };
  };

  // The Move dialog and the New launcher can finish after Drive closed: what
  // they finish runs on its own fiber, over services that don't close with
  // Drive. Only recording an Undo needs Drive open.
  const outliving = Layer.mergeAll(
    createDriveWritesLayer(options.userId),
    DRIVE_REFRESH_LIVE,
    DRIVE_NOTIFIER_LIVE,
    driveTelemetryLayer()
  );
  const detach = (
    effect: Effect.Effect<void, never, Layer.Success<typeof outliving>>
  ) =>
    fireAndForget(
      Effect.runPromise(Effect.provide(effect, outliving)),
      'drive-redesign'
    );

  const runtime = createDriveRuntime(
    driveHostLayer(
      Layer.mergeAll(
        outliving,
        DRIVE_CHAT_LIVE,
        Layer.succeed(DriveObserved, {
          viewerId: () => untrack(options.userId),
          entity: (entity) => untrack(() => observedEntity(entity)),
          folderName: (folderId) =>
            untrack(
              () => options.folders().find((f) => f.id === folderId)?.name
            ),
        }),
        Layer.succeed(
          DriveFolderOverlay,
          options.optimisticFolders ?? NO_FOLDER_OVERLAY
        )
      )
    )
  );
  const notify = (notice: DriveNotice) =>
    Effect.flatMap(DriveNotifier, (notifier) => notifier.notify(notice));

  const openCreateFolderWithFiles = (parentId: string | null) => {
    runCreateAction('project', {
      projectId: parentId ?? undefined,
      source: 'drive',
      destination: driveCreateDestinationLabel(
        parentId ?? undefined,
        options.folders()
      ),
      openCreated: options.baseActions.openCreated,
    });
  };

  const openMoveDialog = (entities: readonly EntityData[]) => {
    if (entities.length === 0) return;
    const snapshot = [...entities];
    openBulkEditModal({
      view: 'moveToProject',
      entities: snapshot,
      onFinish: () =>
        detach(
          refreshDrive(snapshot.some((entity) => entity.type === 'project'))
        ),
      onMoved: (folder) => {
        const record = recordDialogMove(snapshot, folder);
        if (runtime.isDisposed()) detach(record);
        else runtime.fork(record);
      },
      onError: () => detach(notify({ kind: 'move_failed' })),
    });
  };

  const createNewItem = (blockName: string) => {
    const activeFolderId = options.projectId();
    const destination = driveCreateDestinationLabel(
      activeFolderId,
      options.folders()
    );
    runCreateAction(blockName as CreatableName, {
      projectId: activeFolderId,
      source: 'drive',
      destination,
      openCreated: (created) => {
        // Databases and forms start at root; file them into the open folder
        // so New > Database/Form works everywhere.
        const { blockName: createdType } = created;
        if (
          activeFolderId &&
          (createdType === 'database' || createdType === 'form')
        ) {
          detach(
            fileCreatedIntoFolder(
              { id: created.id, blockName: createdType },
              { id: activeFolderId, name: destination }
            )
          );
        }
        return options.baseActions.openCreated(created);
      },
    });
  };

  return {
    undo: createDriveUndoManager(runtime),
    host: {
      createFolderInline: (name, parentId) =>
        runtime.runOr(createFolderInline(name, parentId), undefined),
      openCreateFolderWithFiles,
      renameEntityInline: (entity, nextName) =>
        runtime.runOr(renameInline(entity, nextName), false),
      moveEntitiesWithUndo: (entities, destinationFolderId, destinationName) =>
        runtime.runOr(
          moveWithUndo(entities, destinationFolderId, destinationName),
          false
        ),
      openMoveDialog,
      trashEntitiesWithUndo: (entities) =>
        runtime.runOr(trashWithUndo(entities), false),
      toggleStarEntities: async (entities) => {
        await favoriteAction.execute([...entities]);
      },
      isStarred: (entity) => favoriteAction.isFavorited(entity as EntityData),
      unstarFavorite: (favorite) =>
        runtime.runOr(unstarFavorite(favorite), undefined),
      duplicateEntities: (entities) =>
        runtime.runOr(duplicateEntities(entities), undefined),
      shareEntities: (entities) => {
        fireAndForget(shareAction.execute([...entities]), 'drive-redesign');
      },
      copyLink: async (entity) => {
        await copyLinkAction.execute([entity]);
      },
      createNewItem,
      undoLatestWithToast: () =>
        runtime.runOr(
          undoWithNotice((stack) => stack.undoLatest),
          undefined
        ),
      canMutateEntity: (entity) =>
        canMutateDriveEntity(entity, options.userId()),
      openFolderInNewSplit: options.baseActions.openFolderInNewSplit,
      askAi: (context) => runtime.runOr(askAi(context), undefined),
    },
  };
}
