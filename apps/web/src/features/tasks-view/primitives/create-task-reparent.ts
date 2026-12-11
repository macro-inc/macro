import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { soupPropertyToProperty } from '@entity/extractors-property/property-helpers';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import { getTaskPropertyByDefinitionId } from '@entity/utils/task-entity-references';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import {
  type BulkSaveEntityPropertiesMutation,
  useBulkSaveEntityPropertiesMutation,
} from '@queries/properties/entity';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { ResultAsync } from 'neverthrow';
import { parentTaskValue } from '../core/task-tree';

const EPOCH = new Date(0).toISOString();

/**
 * The task's Parent task property. The server keeps one for every task. A
 * task that was loaded without it gets a placeholder: the save finds the row
 * by task and definition, so the placeholder's id is never sent.
 */
function parentTaskProperty(task: TaskEntityWithProperties): Property {
  return soupPropertyToProperty(
    getTaskPropertyByDefinitionId(task, SYSTEM_PROPERTY_IDS.PARENT_TASK) ?? {
      id: `pending:${SYSTEM_PROPERTY_IDS.PARENT_TASK}`,
      definition: {
        id: SYSTEM_PROPERTY_IDS.PARENT_TASK,
        display_name: 'Parent Task',
        data_type: 'ENTITY',
        is_metadata: false,
        is_multi_select: false,
        is_system: true,
        owner: { scope: 'system' },
        specific_entity_type: 'TASK',
        created_at: EPOCH,
        updated_at: EPOCH,
      },
    }
  );
}

/**
 * Makes tasks subtasks of another task, or top-level tasks. The caller
 * decides which tasks may move (`tasksToReparent`); this only saves. Call it
 * in a component body: the default save is a mutation hook.
 */
export function createTaskReparent(
  save: Pick<
    BulkSaveEntityPropertiesMutation,
    'mutateAsync'
  > = useBulkSaveEntityPropertiesMutation()
) {
  /**
   * Saves `parentId` as the Parent task of every task in one save, or clears
   * their Parent task when there is none. Each row shows its new parent at
   * once. The server updates Subtasks on both parents.
   *
   * Resolves true when the server took every task. It resolves false when
   * `tasks` is empty or the server rejected a task: each rejected row goes
   * back to its old parent, the others stay moved, and one toast says so.
   * It settles when the server answers, which is late while offline.
   */
  const reparent = async (
    tasks: readonly TaskEntityWithProperties[],
    parentId: string | undefined
  ): Promise<boolean> => {
    if (tasks.length === 0) return false;
    const properties = tasks.map((task) => ({
      entityId: task.id,
      entityType: EntityType.TASK,
      property: parentTaskProperty(task),
      apiValues: parentTaskValue(parentId),
    }));
    const interaction = beginInteraction('task.reparent', {
      attributes: {
        ...(parentId !== undefined && { 'task.parent_id': parentId }),
        'task.ids': tasks.map((task) => task.id).join(','),
        'task.count': tasks.length,
      },
    });
    const saved = await ResultAsync.fromPromise(
      save.mutateAsync(
        {
          properties,
          failureMessage: t(
            parentId === undefined
              ? 'entityActions.taskUnparentError'
              : 'entityActions.taskReparentError',
            { count: tasks.length }
          ),
        },
        { trace: interaction.span }
      ),
      (error) => error
    );
    if (saved.isErr()) interaction.span.error('Could not save the parent task');
    interaction.span.setAttr(
      'task.reparent.outcome',
      saved.isOk() ? 'saved' : 'failed'
    );
    interaction.end();
    return saved.isOk();
  };

  return { reparent };
}
