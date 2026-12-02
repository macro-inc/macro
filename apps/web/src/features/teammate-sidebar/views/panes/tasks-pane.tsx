import { TaskList } from '@app/features/tasks-view/components/task-list/TaskList';
import { useTasksDataSource } from '@app/features/tasks-view/queries/use-tasks-query';
import {
  TasksViewProvider,
  useTasksView,
} from '@app/features/tasks-view/tasks-view-context';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { TagSetsQueryProvider } from '@property/tags/tag-sets-context';
import type { TeamAgent } from '@service-auth/team-agents';
import { Show } from 'solid-js';
import { PaneError, PaneLoading, PaneMessage } from './pane-states';

/**
 * The tasks the teammate owns: the production Tasks list, filtered to tasks
 * assigned to it (its jobs create these), grouped by status. A task opens in
 * a split beside the conversation.
 */
export function TasksPane(props: { agent: TeamAgent }) {
  const layout = useSplitLayout();

  return (
    <Show when={props.agent.userId} keyed>
      {(agentUserId) => (
        <TagSetsQueryProvider>
          <TasksViewProvider
            initialState={{
              tab: 'team-tasks',
              groupBy: 'status',
              facets: { assignees: [agentUserId] },
              // The pane's own state: no saved Tasks preferences apply.
              collapsedSidebarSectionIds: [],
            }}
            scopeKey={`teammate:${agentUserId}:tasks`}
            onOpenTask={(task, options) => {
              layout.openWithSplit(
                { type: 'task', id: task.id },
                { preferNewSplit: options?.event?.shiftKey }
              );
              return true;
            }}
            onCloseTask={() => {}}
            sourceFactory={(state, options) =>
              useTasksDataSource(state, options)
            }
          >
            <TasksPaneList name={props.agent.name} />
          </TasksViewProvider>
        </TagSetsQueryProvider>
      )}
    </Show>
  );
}

function TasksPaneList(props: { name: string }) {
  const { source } = useTasksView();

  return (
    <div data-teammate-tasks class="flex min-h-0 flex-1 flex-col">
      <TaskList
        loadingContent={<PaneLoading />}
        errorContent={
          <PaneError
            title={t('teammateSidebar.tasksFailed')}
            onRetry={() => source.refresh()}
          />
        }
        emptyContent={
          <PaneMessage
            title={t('teammateSidebar.tasksEmpty')}
            description={t('teammateSidebar.tasksEmptyDescription', {
              name: props.name,
            })}
          />
        }
      />
    </div>
  );
}
