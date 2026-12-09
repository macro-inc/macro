import type { ComposeTaskProps } from '@app/features/task-composer/core/types';
import type { useSplitLayout } from '@components/app/split-layout/layout';
import type { TaskCreateOptions } from '../tasks-view/types';
import type { ProjectsContext } from './context/projects-context';

type ProjectCommands = ReturnType<ProjectsContext['createCommands']>;

/**
 * Opens the task composer for a new task in the project. The composer's save
 * sets the task's Project, so the task shows in the project's list.
 */
export function openProjectTaskComposer(
  layout: Pick<ReturnType<typeof useSplitLayout>, 'popoverSplit'>,
  commands: Pick<ProjectCommands, 'createTask'>,
  projectId: string,
  options?: TaskCreateOptions & { onSuccess?: () => void }
) {
  layout.popoverSplit({
    type: 'component',
    id: 'task-compose',
    params: {
      createTask: (
        ...args: Parameters<NonNullable<ComposeTaskProps['createTask']>>
      ) => commands.createTask(projectId, ...args),
      initialProjectId: projectId,
      initialDueDate: options?.dueDate,
      composerContext: options?.composerContext,
      onSuccess: options?.onSuccess,
    },
  });
}
