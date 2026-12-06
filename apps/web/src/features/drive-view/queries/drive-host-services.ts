import { createMoveEntitiesToFolder } from '@app/features/entity/bulk-edit/move-entities-to-folder';
import {
  makeCopyAction,
  makeDeleteAction,
} from '@app/features/next-soup/actions';
import { beginInteraction } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  createBulkRemoveFromProjectDssEntityMutation,
  createRenameDssEntityMutation,
  type EntityData,
} from '@entity';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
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
import type { EntityRefInput } from '@service-storage/graphql/generated/graphql';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import type { Accessor } from 'solid-js';
import { match } from 'ts-pattern';
import {
  CurrentDriveSpan,
  type DriveEntityRef,
  DriveRefresh,
  DriveTelemetry,
  DriveWrites,
} from '../context/drive-services';
import {
  DriveWriteError,
  type DriveWriteOperation,
} from '../core/drive-errors';

/**
 * The live transport behind Drive's write and refresh services: GraphQL
 * entity writes, the DSS folder mutations, and the active list readers.
 */

function toGraphqlTrashRef(entity: DriveEntityRef): EntityRefInput | undefined {
  return match(entity.type)
    .with('document', () => ({ type: 'DOCUMENT' as const, id: entity.id }))
    .with('project', () => ({ type: 'PROJECT' as const, id: entity.id }))
    .with('chat', () => ({ type: 'CHAT' as const, id: entity.id }))
    .with('database', () => ({ type: 'DATABASE' as const, id: entity.id }))
    .with('form', () => ({ type: 'FORM' as const, id: entity.id }))
    .otherwise(() => undefined);
}

function toGraphqlMoveRef(entity: DriveEntityRef): EntityRefInput | undefined {
  return match(entity.type)
    .with('document', () => ({ type: 'DOCUMENT' as const, id: entity.id }))
    .with('project', () => ({ type: 'PROJECT' as const, id: entity.id }))
    .with('chat', () => ({ type: 'CHAT' as const, id: entity.id }))
    .with('email', () => ({ type: 'EMAIL_THREAD' as const, id: entity.id }))
    .otherwise(() => undefined);
}

/**
 * Sends a write under the running operation's span, so its request and the
 * reads it triggers stay in that trace; any rejection is a `DriveWriteError`.
 */
export const traced = <A>(
  operation: DriveWriteOperation,
  write: (span: Span | undefined) => Promise<A>
) =>
  Effect.flatMap(CurrentDriveSpan, (span) =>
    Effect.tryPromise({
      try: () => (span ? span.run(() => write(span)) : write(undefined)),
      catch: (cause) => new DriveWriteError({ operation, cause }),
    })
  );

/** A read repeated after a write: best effort, under the operation's span. */
export const refreshing = (
  read: (span: Span | undefined) => Promise<unknown>
) =>
  Effect.flatMap(CurrentDriveSpan, (span) =>
    Effect.tryPromise(() =>
      span ? span.run(() => read(span)) : read(undefined)
    )
  ).pipe(Effect.ignore);

/**
 * Drive's traces. Reads Drive starts while its view loads belong to that
 * load's flow, when there is one; otherwise to whatever trace is active.
 */
export const driveTelemetryLayer = (flow?: TraceContext) =>
  Layer.succeed(DriveTelemetry, {
    beginInteraction: (name, attributes) =>
      beginInteraction(name, { attributes }),
    captureContext: () =>
      flow
        ? flow.run(() => Telemetry.captureContext())
        : Telemetry.captureContext(),
    startSpan: (name, parent) => parent.run(() => Telemetry.span(name)),
  });

export const DRIVE_REFRESH_LIVE = Layer.succeed(DriveRefresh, {
  lists: refreshing((span) => refreshActiveGraphqlSoupQueries({ trace: span })),
  folders: refreshing((span) => refreshActiveGraphqlFoldersQueries(span)),
  trash: refreshing(() => invalidateDeletedItems()),
});

/**
 * Drive's writes over the app's mutations. Builds those mutations, so call
 * it where hooks may run: in the component that owns Drive.
 */
export function createDriveWritesLayer(userId: Accessor<string | undefined>) {
  const moveEntities = createMoveEntitiesToFolder('drive_redesign');
  const removeFromProject = createBulkRemoveFromProjectDssEntityMutation();
  const renameMutation = createRenameDssEntityMutation();
  const removeFavoriteMutation = useRemoveFavoriteMutation();
  const duplicateAction = makeCopyAction();
  const fallbackDeleteAction = makeDeleteAction({
    userId,
    onDeleted: () => {
      fireAndForget(refreshActiveGraphqlFoldersQueries(), 'drive-redesign');
    },
  });

  const removeFromFolders = (entities: readonly EntityData[], span?: Span) =>
    removeFromProject.mutateAsync({
      entities: entities.map((entity) => ({
        ...entity,
        name: entity.name || entity.id,
      })),
      // TanStack admits the mutation after a microtask, outside the running
      // span: carry it explicitly.
      parentSpan: span,
    });

  return Layer.succeed(DriveWrites, {
    moveBatch: (entities, folder) =>
      folder === null
        ? traced('remove_from_folder', (span) =>
            removeFromFolders(entities, span)
          )
        : traced('move', () => moveEntities([...entities], folder)),
    moveItem: (entity, folder) =>
      traced(folder ? 'move' : 'remove_from_folder', async (span) => {
        const ref = toGraphqlMoveRef(entity);
        if (ref) return moveEntity(ref, folder?.id ?? null);
        // Databases and forms move with the DSS folder mutations.
        const stub = entity as EntityData;
        if (folder) return moveEntities([stub], folder);
        await removeFromFolders([stub], span);
      }),
    rename: (entity, name) =>
      traced('rename', async () => {
        const result = await renameMutation.mutateAsync({
          entity: entity as EntityData,
          newName: name,
        });
        if (!result.success) throw new Error('rename refused');
      }),
    trash: (entity) =>
      traced('trash', async (span) => {
        const ref = toGraphqlTrashRef(entity);
        if (!ref) throw new Error(`Trash can't hold a ${entity.type}`);
        await trashEntity(ref, undefined, span);
      }),
    restore: (entity) =>
      traced('restore', async () => {
        const ref = toGraphqlTrashRef(entity);
        if (!ref) throw new Error(`Trash can't hold a ${entity.type}`);
        await restoreEntity(ref);
      }),
    createFolder: (name, parentId) =>
      traced('create_folder', async () => {
        const id = await createProject({
          name,
          parentId: parentId ?? undefined,
          source: 'drive_redesign_inline',
        });
        if (!id) throw new Error('no folder id');
        return id;
      }),
    duplicate: (entities) =>
      traced('duplicate', () => duplicateAction.execute([...entities])),
    unstar: (favorite) =>
      traced('unstar', () =>
        removeFavoriteMutation.mutateAsync({
          entityType: favorite.entityType,
          entityId: favorite.entityId,
        })
      ),
    canDeleteDirectly: (entity) => fallbackDeleteAction.canExecute(entity),
    deleteDirectly: (entities) =>
      Effect.promise(() => fallbackDeleteAction.execute([...entities])),
  });
}
