import { TaskList } from '@app/features/tasks-view/components/task-list/TaskList';
import { useTasksDataSource } from '@app/features/tasks-view/queries/use-tasks-query';
import {
  TasksViewProvider,
  useTasksView,
} from '@app/features/tasks-view/tasks-view-context';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { fireAndForget } from '@core/util/fireAndForget';
import { TagSetsQueryProvider } from '@property/tags/tag-sets-context';
import type { TeamAgent } from '@service-auth/team-agents';
import { createEffect, on, onCleanup, Show } from 'solid-js';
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
            <TasksPaneList agent={props.agent} />
          </TasksViewProvider>
        </TagSetsQueryProvider>
      )}
    </Show>
  );
}

/** The list is read again this often while the pane is shown. */
const TASKS_POLL_MS = 60_000;

function TasksPaneList(props: { agent: TeamAgent }) {
  const { source } = useTasksView();
  // Nothing pushes a task the teammate makes to the viewer's list, so it is
  // read again as the teammate's status changes (it works on the task) and
  // every minute while shown.
  const refresh = () =>
    fireAndForget(source.refresh(), 'teammate-sidebar.tasks.refresh');
  createEffect(on(() => props.agent.activity?.at, refresh, { defer: true }));
  const timer = setInterval(refresh, TASKS_POLL_MS);
  onCleanup(() => clearInterval(timer));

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
              name: props.agent.name,
            })}
          />
        }
      />
    </div>
  );
}
