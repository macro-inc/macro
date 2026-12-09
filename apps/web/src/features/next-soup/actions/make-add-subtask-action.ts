import { NEW_TASK_TITLE_SELECTOR } from '@app/features/task-composer/new-task-title-focus';
import {
  openSubtaskComposer,
  SubtaskHostContext,
} from '@app/features/tasks-view/subtask-composer';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { triggerFocusNewElement } from '@core/directive/focusInput';
import { type EntityData, isTaskEntity } from '@entity';
import { useContext } from 'solid-js';

/**
 * Add subtask, for one task. A task list that creates its own tasks adds the
 * subtask itself (`SubtaskHostContext`), so it stays in the list's scope;
 * anywhere else the task composer opens with the task as Parent task.
 */
export const makeAddSubtaskAction = () => {
  const layout = useSplitLayout();
  const host = useContext(SubtaskHostContext);

  const addSubtask = () => {
    if (host) return host();
    return (parentId: string) => openSubtaskComposer(layout, parentId);
  };

  const canExecute = (entity: EntityData) =>
    isTaskEntity(entity) && addSubtask() !== undefined;

  const execute = (entities: EntityData[]) => {
    const [entity] = entities;
    if (!entity || !canExecute(entity)) return;

    // Raise the keyboard within this tap; the composer mounts later.
    triggerFocusNewElement(NEW_TASK_TITLE_SELECTOR, { touchOnly: true });
    addSubtask()?.(entity.id);
  };

  return { canExecute, execute };
};
