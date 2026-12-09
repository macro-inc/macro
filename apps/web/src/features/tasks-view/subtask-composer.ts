import { createTaskWithProperties } from '@app/features/block-md/util/taskComposerProperties';
import type { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { fetchEntityProperties } from '@queries/properties/entity';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { type Accessor, createContext } from 'solid-js';
import type { TaskComposerContext } from '../task-composer/core/context';
import { parentTaskValue } from './core/task-tree';

/**
 * How the task list around a menu adds a subtask of a task. A list that
 * creates its own tasks keeps the subtask in its scope (a project's tasks join
 * the project); one that offers no task creation returns nothing, and offers
 * no subtasks either. Outside a task list there is no host.
 */
export const SubtaskHostContext =
  createContext<Accessor<((parentId: string) => void) | undefined>>();

/**
 * The composer preset for a new subtask of `parentId` in a host that creates
 * its own tasks, such as a project's task list. The host's save keeps the
 * task in the host's scope, so Parent task starts in the draft instead of
 * being set by the save of `openSubtaskComposer`.
 */
export function subtaskComposerContext(parentId: string): TaskComposerContext {
  return {
    key: `subtask:${parentId}`,
    initialPropertyValues: {
      [SYSTEM_PROPERTY_IDS.PARENT_TASK]: parentTaskValue(parentId),
    },
  };
}

/**
 * Opens the task composer for a new subtask of `parentId`. The composer's
 * save sets Parent task to that task, whatever the draft held, and warns when
 * the saved task does not name it.
 */
export function openSubtaskComposer(
  layout: Pick<ReturnType<typeof useSplitLayout>, 'popoverSplit'>,
  parentId: string
) {
  const create: typeof createTaskWithProperties = async (
    title,
    content,
    values,
    definitions,
    history,
    options
  ) => {
    const created = await createTaskWithProperties(
      title,
      content,
      [
        ...values.filter(([id]) => id !== SYSTEM_PROPERTY_IDS.PARENT_TASK),
        [SYSTEM_PROPERTY_IDS.PARENT_TASK, parentTaskValue(parentId)],
      ],
      definitions,
      history,
      options
    );
    if (created) {
      const properties = await fetchEntityProperties(
        'TASK',
        created.documentId
      ).catch(() => undefined);
      const parent = properties?.find(
        (property) =>
          property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PARENT_TASK
      );
      if (
        !(
          parent?.valueType === 'ENTITY' &&
          parent.value?.some(
            (ref) =>
              ref.entity_id === parentId && ref.entity_type === EntityType.TASK
          )
        )
      ) {
        toast.failure(
          'Task created, but its parent could not be confirmed. Open the task to set its parent; do not create it again.'
        );
      }
    }
    return created;
  };
  layout.popoverSplit({
    type: 'component',
    id: 'task-compose',
    params: { createTask: create },
  });
}
