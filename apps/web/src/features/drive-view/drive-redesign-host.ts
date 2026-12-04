import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import {
  type CreatableName,
  runCreateAction,
} from '@app/features/command/Launcher';
import { openBulkEditModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import { createMoveEntitiesToFolder } from '@app/features/entity/bulk-edit/move-entities-to-folder';
import {
  makeCopyAction,
  makeCopyLinkAction,
  makeDeleteAction,
  makeFavoriteAction,
  makeShareAction,
} from '@app/features/next-soup/actions';
import { refreshProjectQueries } from '@app/features/projects/queries/project-revalidation';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { chatAttachmentMentionToMarkdown } from '@core/component/AI/util/chatAttachmentMention';
import { toast } from '@core/component/Toast/Toast';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  createBulkRemoveFromProjectDssEntityMutation,
  createRenameDssEntityMutation,
  type EntityData,
  getEntityProjectId,
} from '@entity';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import type { Span } from '@macro-inc/observability';
import { useRemoveFavoriteMutation } from '@queries/favorites/favorites';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { invalidateDeletedItems } from '@queries/storage/deleted';
import {
  moveEntity,
  restoreEntity,
  trashEntity,
} from '@queries/storage/entity-mutations';
import { refreshActiveGraphqlFoldersQueries } from '@queries/storage/graphql-folders';
import { createProject } from '@queries/storage/projects';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import type { EntityRefInput } from '@service-storage/graphql/generated/graphql';
import { initiativeClient } from '@service-storage/initiative';
import { confirmDialog } from '@ui';
import type { Accessor } from 'solid-js';
import type { DriveHostActions } from './context/drive-context';
import type { DriveRedesignHostActions } from './context/drive-redesign-context';
import type { DriveFolderMetadata } from './context/drive-source';
import {
  isOptimisticFolderId,
  OPTIMISTIC_FOLDER_ID_PREFIX,
} from './core/drive-optimistic-folders';
import type {
  MoveUndoItem,
  UndoableEntityRef,
  UndoableEntityType,
} from './core/drive-undo';
import { isDescendantFolder } from './core/folder-tree';
import { driveCreateDestinationLabel } from './core/location-label';
import type { DriveOptimisticFoldersController } from './primitives/drive-optimistic-folders';
import {
  createDriveUndoManager,
  type DriveUndoManager,
} from './primitives/drive-undo';

function toUndoableType(
  type: EntityData['type']
): UndoableEntityType | undefined {
  if (
    type === 'document' ||
    type === 'project' ||
    type === 'chat' ||
    type === 'email' ||
    type === 'database' ||
    type === 'form'
  ) {
    return type;
  }
  return undefined;
}

function toGraphqlTrashRef(
  entity: Pick<UndoableEntityRef, 'id' | 'type'>
): EntityRefInput | undefined {
  if (entity.type === 'document') return { type: 'DOCUMENT', id: entity.id };
  if (entity.type === 'project') return { type: 'PROJECT', id: entity.id };
  if (entity.type === 'chat') return { type: 'CHAT', id: entity.id };
  if (entity.type === 'database') return { type: 'DATABASE', id: entity.id };
  if (entity.type === 'form') return { type: 'FORM', id: entity.id };
  return undefined;
}

function toGraphqlMoveRef(
  entity: Pick<UndoableEntityRef, 'id' | 'type'>
): EntityRefInput | undefined {
  if (entity.type === 'document') return { type: 'DOCUMENT', id: entity.id };
  if (entity.type === 'project') return { type: 'PROJECT', id: entity.id };
  if (entity.type === 'chat') return { type: 'CHAT', id: entity.id };
  if (entity.type === 'email') return { type: 'EMAIL_THREAD', id: entity.id };
  return undefined;
}

/**
 * Runs one Drive operation as an interaction trace: the click, its writes,
 * and the refresh that follows, findable by name with its counts.
 */
async function driveOperation<T>(
  name: string,
  attributes: Record<string, string | number>,
  operation: (span: Span) => Promise<T>
): Promise<T> {
  const interaction = beginInteraction(name, { attributes });
  try {
    return await interaction.span.run(() => operation(interaction.span));
  } catch (error) {
    interaction.span.error(error);
    throw error;
  } finally {
    interaction.end();
  }
}

export function createDriveRedesignHost(options: {
  userId: Accessor<string | undefined>;
  projectId: Accessor<string | undefined>;
  folders: Accessor<DriveFolderMetadata[]>;
  items?: Accessor<readonly { entity: EntityData }[]>;
  baseActions: DriveHostActions;
  optimisticFolders?: DriveOptimisticFoldersController;
  onFolderCreated?: (folderId: string, parentId: string | null) => void;
  onTrashCompleted?: (ids: readonly string[]) => void;
  onOpenCreateProject?: (parentFolderId: string | null) => void;
  onOpenInProjects?: (
    initiativeId: string,
    section?: 'overview' | 'tasks' | 'files' | 'time',
    newSplit?: boolean
  ) => void;
  onShareInitiative?: (initiativeId: string) => void;
  onProjectDeleted?: (initiativeId: string) => void;
}): { host: DriveRedesignHostActions; undo: DriveUndoManager } {
  const moveEntities = createMoveEntitiesToFolder('drive_redesign');
  const removeFromProject = createBulkRemoveFromProjectDssEntityMutation();
  const renameMutation = createRenameDssEntityMutation();
  const favoriteAction = makeFavoriteAction();
  const removeFavoriteMutation = useRemoveFavoriteMutation();
  const duplicateAction = makeCopyAction();
  const shareAction = makeShareAction();
  const copyLinkAction = makeCopyLinkAction({ silent: false });
  const fallbackDeleteAction = makeDeleteAction({
    userId: options.userId,
    onDeleted: () => {
      fireAndForget(refreshActiveGraphqlFoldersQueries(), 'drive-redesign');
    },
  });

  const refreshDriveQueries = async (includeFolders: boolean, span?: Span) => {
    const refresh = () =>
      Promise.allSettled([
        refreshActiveGraphqlSoupQueries({ trace: span }),
        includeFolders
          ? refreshActiveGraphqlFoldersQueries(span)
          : Promise.resolve(),
      ]);
    await (span ? span.span('drive.refresh', refresh) : refresh());
  };

  const showUndoToast = (
    message: string,
    undoId: string,
    onUndo: (id: string) => Promise<void>
  ) => {
    const toastId = toast.success(message, {
      dismissStyle: 'icon',
      actionLayout: 'inline',
      duration: 10_000,
      actions: [
        {
          label: t('entityActions.undo'),
          icon: ArrowCounterClockwiseIcon,
          onClick: () => {
            if (toastId != null) toast.dismiss(toastId);
            fireAndForget(onUndo(undoId), 'drive-redesign-undo');
          },
        },
      ],
    });
  };

  const currentObservedState = (
    entity: Pick<UndoableEntityRef, 'id' | 'type'>
  ): { name: string; projectId: string | null } | undefined => {
    if (entity.type === 'project') {
      const folder = options.folders().find((f) => f.id === entity.id);
      if (folder) {
        return { name: folder.name, projectId: folder.parentId ?? null };
      }
    }
    const row = options.items?.().find((item) => item.entity.id === entity.id);
    if (row) {
      return {
        name: row.entity.name,
        projectId: getEntityProjectId(row.entity) || null,
      };
    }
    return undefined;
  };

  // The undo manager calls its executors from its own queue, so the
  // running drive.undo span reaches their reads through this slot.
  let undoSpan: Span | undefined;
  const runUndo = (run: () => ReturnType<DriveUndoManager['undoLatest']>) =>
    driveOperation('drive.undo', {}, async (span) => {
      // A second Undo while one runs is refused as busy: leave the running
      // one's span in place.
      const claimed = undoSpan === undefined;
      if (claimed) undoSpan = span;
      try {
        reportUndoOutcome(await run());
      } finally {
        if (claimed) undoSpan = undefined;
      }
    });

  const undo = createDriveUndoManager({
    undoMove: async (
      items: readonly MoveUndoItem[],
      destinationFolderId: string | null
    ) => {
      const failedItems: MoveUndoItem[] = [];
      let movedAny = false;
      let skippedAny = false;
      let touchedFolders = false;
      for (const item of items) {
        const observed = currentObservedState(item.entity);
        if (observed && observed.projectId !== destinationFolderId) {
          skippedAny = true;
          continue;
        }
        if (item.entity.type === 'project') touchedFolders = true;
        const ref = toGraphqlMoveRef(item.entity);
        if (ref) {
          try {
            await moveEntity(ref, item.previousProjectId);
            movedAny = true;
          } catch {
            failedItems.push(item);
          }
          continue;
        }
        // Databases and forms use the DSS folder mutations.
        const stub = {
          id: item.entity.id,
          type: item.entity.type,
          name: item.entity.name,
        } as EntityData;
        try {
          if (item.previousProjectId) {
            await moveEntities([stub], {
              id: item.previousProjectId,
              name:
                options
                  .folders()
                  .find((folder) => folder.id === item.previousProjectId)
                  ?.name ?? item.previousProjectId,
            });
          } else {
            await removeFromProject.mutateAsync({
              entities: [{ ...stub, name: stub.name || stub.id }],
            });
          }
          movedAny = true;
        } catch {
          failedItems.push(item);
        }
      }
      if (movedAny) {
        await refreshDriveQueries(touchedFolders, undoSpan);
      }
      return {
        failedItems,
        skipped: !movedAny && skippedAny && failedItems.length === 0,
      };
    },

    undoTrash: async (items: readonly UndoableEntityRef[]) => {
      const pairs = items.flatMap((item) => {
        const ref = toGraphqlTrashRef(item);
        return ref ? [{ item, ref }] : [];
      });
      if (pairs.length === 0) return false;
      const outcomes = await Promise.allSettled(
        pairs.map(({ ref }) => restoreEntity(ref))
      );
      const failedItems: UndoableEntityRef[] = [];
      let restoredAny = false;
      outcomes.forEach((outcome, index) => {
        if (outcome.status === 'fulfilled') restoredAny = true;
        else failedItems.push(pairs[index].item);
      });
      if (restoredAny) {
        await Promise.allSettled([
          invalidateDeletedItems(),
          refreshDriveQueries(
            items.some((item) => item.type === 'project'),
            undoSpan
          ),
        ]);
      }
      return { failedItems };
    },

    undoRename: async (
      entity: UndoableEntityRef,
      previousName: string,
      expectedCurrentName: string
    ) => {
      const observed = currentObservedState(entity);
      if (observed && observed.name !== expectedCurrentName) {
        return 'skipped';
      }
      try {
        const result = await renameMutation.mutateAsync({
          entity: {
            id: entity.id,
            type: entity.type,
            name: entity.name,
          } as EntityData,
          newName: previousName,
        });
        await refreshDriveQueries(entity.type === 'project', undoSpan);
        return result.success;
      } catch {
        return false;
      }
    },
  });

  const reportUndoOutcome = (
    result: Awaited<ReturnType<DriveUndoManager['undoLatest']>>
  ) => {
    if (result.status === 'skipped') {
      toast.alert(t('drive.toastUndoSkipped'));
      return;
    }
    if (result.status === 'failed') {
      toast.failure(t('drive.toastUndoFailed'));
      return;
    }
    if (result.status !== 'undone') return;
    const action = result.action;
    if (action.kind === 'move') {
      toast.success(t('drive.toastMoveUndone', { count: action.items.length }));
    } else if (action.kind === 'trash') {
      toast.success(t('drive.toastRestored', { count: action.items.length }));
    } else {
      toast.success(t('drive.toastRenameUndone'));
    }
  };

  const runUndoById = (id: string) => runUndo(() => undo.undoById(id));

  const canMutateEntity = (entity: EntityData): boolean => {
    const viewer = options.userId();
    if (!viewer) return false;
    if (entity.type === 'project' && isOptimisticFolderId(entity.id)) {
      return false;
    }
    if (entity.type === 'database') return entity.grant === 'owner';
    if (entity.type === 'form') return entity.ownerId === viewer;
    return entity.ownerId === viewer;
  };

  const createFolderInline = async (
    name: string,
    parentId: string | null
  ): Promise<string | undefined> => {
    const trimmed = name.trim();
    if (!trimmed || isOptimisticFolderId(parentId)) return undefined;
    const tempId = `${OPTIMISTIC_FOLDER_ID_PREFIX}${crypto.randomUUID()}`;
    const nowIso = new Date().toISOString();
    options.optimisticFolders?.beginCreate({
      id: tempId,
      name: trimmed,
      parentId,
      userId: options.userId() ?? '',
      createdAt: nowIso,
      updatedAt: nowIso,
    });
    try {
      const id = await createProject({
        name: trimmed,
        parentId: parentId ?? undefined,
        source: 'drive_redesign_inline',
      });
      if (!id) {
        options.optimisticFolders?.rollbackCreate(tempId);
        toast.failure(t('drive.toastFolderCreateFailed'));
        return undefined;
      }
      options.optimisticFolders?.confirmCreate(tempId, id);
      options.onFolderCreated?.(id, parentId);
      return id;
    } catch {
      options.optimisticFolders?.rollbackCreate(tempId);
      toast.failure(t('drive.toastFolderCreateFailed'));
      return undefined;
    }
  };

  const openCreateFolderWithFiles = (parentId: string | null) => {
    const destination = driveCreateDestinationLabel(
      parentId ?? undefined,
      options.folders()
    );
    runCreateAction('project', {
      projectId: parentId ?? undefined,
      source: 'drive',
      destination,
      openCreated: options.baseActions.openCreated,
    });
  };

  const renameEntityInline = async (
    entity: EntityData,
    nextName: string
  ): Promise<boolean> => {
    const trimmed = nextName.trim();
    if (!trimmed || trimmed === entity.name) return true;
    const previousName = entity.name;
    const isFolder = entity.type === 'project';
    if (isFolder) {
      options.optimisticFolders?.beginRename(entity.id, trimmed);
    }
    try {
      const result = await renameMutation.mutateAsync({
        entity,
        newName: trimmed,
      });
      if (!result.success) {
        if (isFolder) options.optimisticFolders?.rollbackRename(entity.id);
        return false;
      }
      if (isFolder) {
        await refreshActiveGraphqlFoldersQueries();
      }
      const undoType = toUndoableType(entity.type);
      if (undoType) {
        const undoId = undo.recordRename({
          entity: { id: entity.id, type: undoType, name: trimmed },
          previousName,
          nextName: trimmed,
        });
        showUndoToast(t('entityActions.toastRenamed'), undoId, runUndoById);
      } else {
        toast.success(t('entityActions.toastRenamed'));
      }
      return true;
    } catch {
      if (isFolder) options.optimisticFolders?.rollbackRename(entity.id);
      return false;
    }
  };

  const deleteProject = async (
    initiativeId: string,
    name: string
  ): Promise<boolean> => {
    const confirmed = await confirmDialog({
      title: t('drive.deleteProjectConfirmTitle'),
      body: `${name}: ${t('drive.deleteProjectConfirmDescription')}`,
      confirmLabel: t('entityActions.delete'),
      tone: 'danger',
    });
    if (!confirmed) return false;
    const result = await initiativeClient.delete(initiativeId);
    if (result.isErr()) {
      toast.failure(t('drive.toastProjectDeleteFailed'));
      return false;
    }
    toast.success(t('drive.toastProjectDeleted'));
    options.onProjectDeleted?.(initiativeId);
    await Promise.allSettled([
      refreshProjectQueries([initiativeId]),
      refreshDriveQueries(true),
    ]);
    return true;
  };

  const moveEntitiesWithUndo = async (
    entities: readonly EntityData[],
    destinationFolderId: string | null,
    destinationName: string,
    span?: Span
  ): Promise<boolean> => {
    if (entities.length === 0 || isOptimisticFolderId(destinationFolderId)) {
      return false;
    }
    const allFolders = options.folders();
    const mutable = entities.filter(
      (entity) =>
        !(
          entity.type === 'project' &&
          (isOptimisticFolderId(entity.id) ||
            (destinationFolderId !== null &&
              isDescendantFolder(allFolders, entity.id, destinationFolderId)))
        )
    );
    if (mutable.length === 0) return false;
    const folderIds = mutable
      .filter((entity) => entity.type === 'project')
      .map((entity) => entity.id);
    if (folderIds.length > 0) {
      options.optimisticFolders?.beginMove(folderIds, destinationFolderId);
    }

    const succeededEntities: EntityData[] = [];
    const failedFolderIds: string[] = [];
    let failedCount = 0;

    // Send a single bulk move/remove request first so multi-selecting N items
    // executes one network round-trip and one Soup refresh. Only if the batch
    // fails and has multiple items do we fall back item-by-item to salvage
    // partial successes and keep Undo accurate.
    const executeBatch = async (batch: EntityData[]) => {
      if (destinationFolderId === null) {
        await removeFromProject.mutateAsync({
          entities: batch.map((entity) => ({
            ...entity,
            name: entity.name || entity.id,
          })),
          // TanStack admits the mutation after a microtask, outside the
          // running span: carry it explicitly.
          parentSpan: span,
        });
      } else {
        await moveEntities(batch, {
          id: destinationFolderId,
          name: destinationName,
        });
      }
    };

    try {
      await executeBatch(mutable);
      succeededEntities.push(...mutable);
    } catch {
      if (mutable.length === 1) {
        failedCount = 1;
        if (mutable[0].type === 'project') failedFolderIds.push(mutable[0].id);
      } else {
        const moveEach = () =>
          Promise.allSettled(
            mutable.map(async (entity) => {
              await executeBatch([entity]);
              return entity;
            })
          );
        // The batch failed after an await: re-enter the operation's span so
        // the per-item retries stay in its trace.
        const outcomes = await (span
          ? span.span('drive.move_fallback', moveEach)
          : moveEach());
        outcomes.forEach((outcome, index) => {
          const entity = mutable[index];
          if (outcome.status === 'fulfilled') {
            succeededEntities.push(entity);
          } else {
            failedCount += 1;
            if (entity.type === 'project') failedFolderIds.push(entity.id);
          }
        });
      }
    }

    const succeededUndoItems: MoveUndoItem[] = [];
    let movedAnyFolder = false;
    for (const entity of succeededEntities) {
      if (entity.type === 'project') movedAnyFolder = true;
      const undoType = toUndoableType(entity.type);
      const previousProjectId = getEntityProjectId(entity) || null;
      if (undoType && previousProjectId !== destinationFolderId) {
        succeededUndoItems.push({
          entity: { id: entity.id, type: undoType, name: entity.name },
          previousProjectId,
        });
      }
    }
    const movedCount = succeededEntities.length;
    span?.setAttr('drive.moved_count', movedCount);
    span?.setAttr('drive.failed_count', failedCount);

    if (failedFolderIds.length > 0) {
      options.optimisticFolders?.rollbackMove(failedFolderIds);
    }

    if (movedCount > 0) {
      // Non-folder Soup queries are already refreshed by the move/remove
      // mutation's own `onSettled` handler; only refresh GraphQL folders when
      // a folder reparented so we avoid a duplicate reflow flash.
      if (movedAnyFolder) {
        await (span
          ? span.span('drive.refresh_folders', () =>
              refreshActiveGraphqlFoldersQueries(span)
            )
          : refreshActiveGraphqlFoldersQueries());
      }
      const message =
        destinationFolderId === null
          ? t('drive.toastMovedToRoot', { count: movedCount })
          : t('drive.toastMoved', {
              count: movedCount,
              destination: destinationName,
            });
      if (succeededUndoItems.length > 0) {
        const undoId = undo.recordMove({
          items: succeededUndoItems,
          destinationFolderId,
          destinationName,
        });
        showUndoToast(message, undoId, runUndoById);
      } else {
        toast.success(message);
      }
    }

    if (failedCount > 0) {
      toast.failure(t('entityActions.toastMoveToFolderFailed'));
    }

    return movedCount > 0;
  };

  const openMoveDialog = (entities: readonly EntityData[]) => {
    if (entities.length === 0) return;
    const snapshot = [...entities];
    const undoItems: MoveUndoItem[] = snapshot.flatMap((entity) => {
      const undoType = toUndoableType(entity.type);
      if (!undoType) return [];
      return [
        {
          entity: { id: entity.id, type: undoType, name: entity.name },
          previousProjectId: getEntityProjectId(entity) || null,
        },
      ];
    });
    openBulkEditModal({
      view: 'moveToProject',
      entities: snapshot,
      onFinish: () => {
        fireAndForget(
          refreshDriveQueries(
            snapshot.some((entity) => entity.type === 'project')
          ),
          'drive-redesign-move'
        );
      },
      onMoved: (folder) => {
        const changedUndoItems = undoItems.filter(
          (item) => item.previousProjectId !== folder.id
        );
        const message = t('drive.toastMoved', {
          count: changedUndoItems.length || snapshot.length,
          destination: folder.name,
        });
        if (changedUndoItems.length > 0) {
          const undoId = undo.recordMove({
            items: changedUndoItems,
            destinationFolderId: folder.id,
            destinationName: folder.name,
          });
          showUndoToast(message, undoId, runUndoById);
        } else {
          toast.success(message);
        }
      },
      onError: () => toast.failure(t('entityActions.toastMoveToFolderFailed')),
    });
  };

  const trashEntitiesWithUndo = async (
    entities: readonly EntityData[],
    span?: Span
  ): Promise<boolean> => {
    if (entities.length === 0) return false;
    const backingProject = (entity: EntityData) => {
      if (entity.type !== 'project') return undefined;
      if (entity.initiativeId) return entity.initiativeId;
      return (
        options.folders().find((f) => f.id === entity.id)?.initiativeId ??
        undefined
      );
    };
    if (entities.length === 1) {
      const initId = backingProject(entities[0]);
      if (initId) {
        return deleteProject(initId, entities[0].name);
      }
    }
    const nonBacking = entities.filter((entity) => !backingProject(entity));
    if (nonBacking.length === 0) {
      toast.alert(t('drive.deleteProjectConfirmTitle'), {
        subtext: t('drive.deleteProjectConfirmDescription'),
      });
      return false;
    }
    const softTrashable: { entity: EntityData; ref: EntityRefInput }[] = [];
    const fallback: EntityData[] = [];

    for (const entity of nonBacking) {
      const undoType = toUndoableType(entity.type);
      const ref = undoType
        ? toGraphqlTrashRef({ id: entity.id, type: undoType })
        : undefined;
      if (ref && canMutateEntity(entity)) {
        softTrashable.push({ entity, ref });
      } else {
        fallback.push(entity);
      }
    }

    let trashedCount = 0;
    const trashedRefs: UndoableEntityRef[] = [];

    const softTrashFolders = softTrashable
      .filter(({ entity }) => entity.type === 'project')
      .map(({ entity }) => entity.id);
    if (softTrashFolders.length > 0) {
      options.optimisticFolders?.beginTrash(softTrashFolders);
    }

    if (softTrashable.length > 0) {
      const outcomes = await Promise.allSettled(
        softTrashable.map(({ ref }) => trashEntity(ref, undefined, span))
      );
      const failedFolders: string[] = [];
      outcomes.forEach((outcome, index) => {
        const entity = softTrashable[index].entity;
        if (outcome.status === 'fulfilled') {
          const undoType = toUndoableType(entity.type);
          trashedCount += 1;
          if (undoType) {
            trashedRefs.push({
              id: entity.id,
              type: undoType,
              name: entity.name,
            });
          }
        } else if (entity.type === 'project') {
          failedFolders.push(entity.id);
        }
      });
      if (failedFolders.length > 0) {
        options.optimisticFolders?.rollbackTrash(failedFolders);
      }

      span?.setAttr('drive.trashed_count', trashedCount);
      if (trashedCount > 0) {
        // `trashEntity` already revalidated the Soup lists from the write's
        // cache effects (FE-58); only the folder tree and Trash read again.
        const refreshTrashedFolders = async () => {
          if (!trashedRefs.some((item) => item.type === 'project')) return;
          const refresh = () => refreshActiveGraphqlFoldersQueries(span);
          await (span
            ? span.span('drive.refresh_folders', refresh)
            : refresh());
        };
        await Promise.allSettled([
          invalidateDeletedItems(),
          refreshTrashedFolders(),
        ]);
        options.onTrashCompleted?.(trashedRefs.map((item) => item.id));
        const undoId = undo.recordTrash(trashedRefs);
        showUndoToast(
          t('drive.toastTrashed', { count: trashedCount }),
          undoId,
          runUndoById
        );
      } else {
        toast.failure(t('drive.toastTrashFailed'));
      }
    }

    // The bulk delete skips what it cannot delete (databases and forms the
    // viewer does not own); say so instead of reporting them deleted.
    const deletable = fallback.filter((entity) =>
      fallbackDeleteAction.canExecute(entity)
    );
    const softTrashFailed = softTrashable.length > 0 && trashedCount === 0;
    if (deletable.length < fallback.length && !softTrashFailed) {
      toast.failure(t('drive.toastTrashFailed'));
    }
    if (deletable.length > 0) {
      await fallbackDeleteAction.execute(deletable);
    }

    return trashedCount > 0 || deletable.length > 0;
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
        // Databases and forms start at root on creation; automatically move
        // them into the open folder so "New -> Database/Form" works everywhere.
        if (
          activeFolderId &&
          (created.blockName === 'database' || created.blockName === 'form')
        ) {
          const stub = {
            id: created.id,
            type: created.blockName,
            name: created.blockName,
          } as EntityData;
          const fileCreated = async () => {
            try {
              await moveEntities([stub], {
                id: activeFolderId,
                name: destination,
              });
              toast.success(
                t('drive.toastDatabaseMovedToFolder', { destination })
              );
            } catch {
              // Keep the newly created item open even if filing fails.
            }
          };
          fireAndForget(fileCreated(), 'drive-redesign-file-created');
        }
        return options.baseActions.openCreated(created);
      },
    });
  };

  return {
    undo,
    host: {
      createFolderInline,
      openCreateFolderWithFiles,
      renameEntityInline,
      moveEntitiesWithUndo: (entities, destinationFolderId, destinationName) =>
        driveOperation(
          'drive.move',
          { 'drive.item_count': entities.length },
          (span) =>
            moveEntitiesWithUndo(
              entities,
              destinationFolderId,
              destinationName,
              span
            )
        ),
      openMoveDialog,
      trashEntitiesWithUndo: (entities) =>
        driveOperation(
          'drive.trash',
          { 'drive.item_count': entities.length },
          (span) => trashEntitiesWithUndo(entities, span)
        ),
      toggleStarEntities: async (entities) => {
        await favoriteAction.execute([...entities]);
      },
      isStarred: (entity) => favoriteAction.isFavorited(entity as EntityData),
      unstarFavorite: async (favorite: Favorite) => {
        try {
          await removeFavoriteMutation.mutateAsync({
            entityType: favorite.entityType,
            entityId: favorite.entityId,
          });
          toast.success(t('entityActions.toastRemovedFromFavorites'));
        } catch {
          toast.failure(t('entityActions.toastFavoritesUpdateFailed'));
        }
      },
      duplicateEntities: (entities) =>
        driveOperation(
          'drive.duplicate',
          { 'drive.item_count': entities.length },
          async (span) => {
            const duplicable = entities.filter(
              (entity) => !(entity.type === 'project' && entity.initiativeId)
            );
            if (duplicable.length === 0) return;
            await duplicateAction.execute(duplicable);
            await refreshDriveQueries(
              duplicable.some((entity) => entity.type === 'project'),
              span
            );
          }
        ),
      shareEntities: (entities) => {
        if (entities.length === 1 && entities[0].type === 'project') {
          const initiativeId =
            entities[0].initiativeId ??
            options.folders().find((f) => f.id === entities[0].id)
              ?.initiativeId;
          if (initiativeId && options.onShareInitiative) {
            options.onShareInitiative(initiativeId);
            return;
          }
        }
        fireAndForget(shareAction.execute([...entities]), 'drive-redesign');
      },
      copyLink: async (entity) => {
        await copyLinkAction.execute([entity]);
      },
      createNewItem,
      undoLatestWithToast: () => runUndo(() => undo.undoLatest()),
      canMutateEntity,
      openFolderInNewSplit: options.baseActions.openFolderInNewSplit,
      openCreateProject: options.onOpenCreateProject,
      openInProjects: options.onOpenInProjects,
      deleteProject,
      askAi: (context) =>
        driveOperation(
          'drive.ask_ai',
          { 'drive.selected_count': context?.selected?.length ?? 0 },
          async () => {
            const mentionForEntity = (
              entity: EntityData
            ): string | undefined => {
              if (entity.type === 'document') {
                return chatAttachmentMentionToMarkdown({
                  documentId: entity.id,
                  documentName: entity.name,
                  blockName: fileTypeToBlockName(entity.fileType, true),
                });
              }
              if (entity.type === 'project') {
                return chatAttachmentMentionToMarkdown({
                  documentId: entity.id,
                  documentName: entity.name,
                  blockName: 'project',
                });
              }
              if (entity.type === 'chat' || entity.type === 'email') {
                return chatAttachmentMentionToMarkdown({
                  documentId: entity.id,
                  documentName: entity.name,
                  blockName: entity.type,
                });
              }
              return undefined;
            };

            const selected = context?.selected ?? [];
            const folder = context?.folder;
            const query = context?.searchQuery?.trim();

            // The session's instructions carry only fixed text and opaque ids.
            // Item names and the search text, which people who share with the
            // viewer can write, reach the agent in the user's own message below.
            const location = context?.location;
            const shareScope =
              location?.kind === 'tab' &&
              location.tab === 'shared' &&
              context?.shareScope &&
              context.shareScope !== 'all'
                ? context.shareScope
                : undefined;
            const driveContext = {
              tab: location?.kind === 'tab' ? location.tab : undefined,
              shareScope,
              folderId: folder?.id,
              selected: selected
                .slice(0, 10)
                .map((item) => ({ id: item.id, type: item.type })),
              moreSelected: Math.max(0, selected.length - 10),
            };
            const instructionParts = [
              folder
                ? 'The user opened this agent session from a folder in Macro Drive. Focus on finding, summarizing, answering questions about, or organizing items inside this folder.'
                : 'The user opened this agent session from Macro Drive. Help them discuss, search, summarize, or organize the files and folders in the area they were viewing.',
              `Drive context: ${JSON.stringify(driveContext)}`,
            ];

            // Seed the composer input with structured @mentions for the active
            // selection or open folder so the user can immediately type a question.
            const mentionTokens: string[] = [];
            if (selected.length > 0) {
              for (const item of selected.slice(0, 5)) {
                const mention = mentionForEntity(item);
                if (mention) mentionTokens.push(mention);
              }
            } else if (folder) {
              const mention = mentionForEntity(folder);
              if (mention) mentionTokens.push(mention);
            }

            const initialInputParts = [...mentionTokens];
            if (query) initialInputParts.push(query);
            const initialInput =
              initialInputParts.length > 0
                ? `${initialInputParts.join(' ')} `
                : '';

            await openChatWithInput(initialInput, {
              instructions: instructionParts.join('\n\n'),
            });
          }
        ),
    },
  };
}
