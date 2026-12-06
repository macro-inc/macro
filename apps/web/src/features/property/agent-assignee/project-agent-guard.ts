import { countLiveProjectTasks } from '@app/features/projects/queries/project-live-task-count';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import type { Owner } from 'solid-js';
import { usePropertyEntityDisplay } from '../hooks/usePropertyEntityDisplay';
import { addedAgentId, projectAgentWriteAllowed } from './agent-assignee';
import { confirmProjectAgent } from './confirm-project-agent';

/**
 * The question a project's Assignees menu asks before it saves a new agent:
 * whether the person wants it working on every task created in or moved into
 * the project, when tasks are already in it. Resolves true to save.
 *
 * Call it as the menu opens: it starts reading the project's live tasks then,
 * so the question comes at once. The returned function reads the names it
 * needs before its first `await`, while the menu is still open.
 */
export function useProjectAgentGuard(options: {
  projectId: string;
  /** The name the menu shows for an agent. */
  agentName: (id: string) => string;
  /** Owns the dialog once the menu that asked has closed. */
  owner: Owner | null;
}) {
  const project = usePropertyEntityDisplay(
    () => options.projectId,
    () => 'INITIATIVE'
  );
  const liveTaskCount = countLiveProjectTasks(options.projectId);
  return async (
    before: readonly EntityReference[],
    after: readonly EntityReference[]
  ): Promise<boolean> => {
    // Names are read now, while the menu that asks is still open.
    const projectName = project.name();
    const agentId = addedAgentId(before, after);
    const agentName = agentId ? options.agentName(agentId) : '';
    return projectAgentWriteAllowed(
      { before, after },
      {
        liveTaskCount: () => liveTaskCount,
        confirm: (_agentId, taskCount) =>
          confirmProjectAgent(
            { agentName, projectName, taskCount },
            options.owner
          ),
      }
    );
  };
}
