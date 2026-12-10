import { analytics } from '@app/lib/analytics';
import { Telemetry } from '@macro-inc/observability';
import { recordDocumentFolderMove } from '@queries/storage/document-metadata';
import {
  createBulkMoveToProjectDssEntityMutation,
  createBulkRemoveFromProjectDssEntityMutation,
} from '../queries/dss';
import type { EntityData } from '../types/entity';

/**
 * Rejects when the move fails, for the caller to report. A null folder id is
 * Drive's root: the items leave their folders.
 */
export function createMoveEntitiesToFolder(source: string) {
  const move = createBulkMoveToProjectDssEntityMutation();
  const remove = createBulkRemoveFromProjectDssEntityMutation();

  return (
    entities: EntityData[],
    folder: { id: string | null; name: string }
  ) =>
    Telemetry.span('entity.move_to_folder', async (span) => {
      span.setAttr('folder.id', folder.id ?? 'root');
      span.setAttr('entity.count', entities.length);
      span.setAttr('move.source', source);

      const named = entities.map((entity) => ({
        ...entity,
        name: entity.name || entity.id,
      }));
      const { id } = folder;
      let queued: boolean;
      try {
        ({ queued } =
          id === null
            ? await remove.mutateAsync({ entities: named, parentSpan: span })
            : await move.mutateAsync({
                entities: named,
                project: { id, name: folder.name },
                parentSpan: span,
              }));
      } catch (error) {
        span.setAttr('move.outcome', 'failed');
        span.error(error);
        throw error;
      }
      span.setAttr('move.outcome', 'moved');
      span.setAttr('move.queued', queued);
      // An open file's menus read its folder from its metadata. A queued move
      // can still be rejected, so those menus wait for the server's answer.
      if (!queued)
        await recordDocumentFolderMove(
          entities.flatMap((entity) =>
            entity.type === 'document' ? [entity.id] : []
          ),
          folder
        );

      for (const entity of entities) {
        analytics.track('update_entity', {
          entityType: entity.type,
          entityId: entity.id,
          property: 'parent_project',
          newProjectId: folder.id,
          isBulk: entities.length > 1,
          bulkCount: entities.length,
          source,
        });
      }
    });
}
