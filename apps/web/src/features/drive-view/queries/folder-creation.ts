import { fireAndForget } from '@core/util/fireAndForget';
import { uploadFiles } from '@core/util/upload';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { refetchHistory } from '@queries/history/history';
import { saveCreatedEntityTags } from '@queries/properties/graphql/created-entity-tags';
import { createProject } from '@queries/storage/projects';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import { DriveFolderCreation } from '../context/drive-services';
import { driveTelemetryLayer, traced } from './drive-host-services';

/**
 * The writes behind the folder composer, and its traces. Tags are saved only
 * for the session that opened the composer.
 */
export function folderCreationServices(options: {
  parentId?: string;
  source?: string;
}) {
  const generation = cacheSessionGeneration.capture();
  const creation = Layer.succeed(DriveFolderCreation, {
    create: (name) =>
      traced('create_folder', async () => {
        const id = await createProject({ name, ...options });
        if (!id) throw new Error('no folder id');
        return id;
      }),
    saveTags: (id, tags) => {
      const properties = Object.entries(tags)
        .filter(([, ids]) => ids.length > 0)
        .map(([propertyDefinitionId, addOptionIds]) => ({
          propertyDefinitionId,
          addOptionIds,
          removeOptionIds: [],
        }));
      if (!properties.length || !cacheSessionGeneration.isCurrent(generation))
        return Effect.void;
      return traced('save_tags', () =>
        saveCreatedEntityTags({
          entityType: 'PROJECT',
          entityId: id,
          properties,
        })
      );
    },
    upload: (id, file) =>
      traced('upload', async () => {
        const [result] = await uploadFiles([file], 'dss', { projectId: id });
        if (!result || result.failed) throw new Error('upload failed');
        if (result.type === 'folder' && !(await result.projectId))
          throw new Error('folder upload failed');
        fireAndForget(refetchHistory(), 'drive-folder-creation');
      }),
  });
  return Layer.mergeAll(creation, driveTelemetryLayer());
}
