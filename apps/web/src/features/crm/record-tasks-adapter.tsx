import { TasksControls } from '@app/features/tasks-view/components/TasksControls';
import { TaskList } from '@app/features/tasks-view/components/task-list/TaskList';
import { useTasksDataSource } from '@app/features/tasks-view/queries/use-tasks-query';
import {
  TasksViewProvider,
  useTasksView,
} from '@app/features/tasks-view/tasks-view-context';
import type { TaskCreateOptions } from '@app/features/tasks-view/types';
import { useSplitLayout } from '@components/app/split-layout/layout';
import EmptyStateTasksGraphic from '@design/empty-state-tasks.svg';
import { TagSetsQueryProvider } from '@property/tags/tag-sets-context';
import { Show } from 'solid-js';
import {
  CrmListEmpty,
  CrmListError,
  CrmListSearchEmpty,
  CrmListSkeleton,
} from './components/list-state';
import { RecordSection } from './components/record-section';
import { useOptionalCrmWorkspace } from './context/workspace-context';
import type { CrmRecordScope } from './core/record';
import { whenListFails } from './primitives/list-failure';
import { crmRecordTaskComposerContext } from './task-composer';

/**
 * The record's Tasks tab: the production Tasks list, scoped to tasks
 * associated with the record through its Companies or Contacts property, a
 * custom entity property that names the record, or a reference (for a
 * company, also through any of its contacts). It owns its tag sets because a
 * standalone record has no list provider above it.
 */
export function CrmRecordTasks(props: {
  scope: CrmRecordScope;
  onFailure?: () => void;
}) {
  const layout = useSplitLayout();
  const workspace = useOptionalCrmWorkspace();

  // A task made here is about the record, a subtask of one of its tasks too.
  const composeTask = (scope: CrmRecordScope, options?: TaskCreateOptions) => {
    layout.popoverSplit({
      type: 'component',
      id: 'task-compose',
      params: {
        initialDueDate: options?.dueDate,
        // Record identity/associations must survive a restart; they cannot
        // live only in a create callback.
        composerContext: crmRecordTaskComposerContext(
          scope,
          options?.composerContext
        ),
      },
    });
  };

  return (
    <Show when={props.scope} keyed>
      {(scope) => (
        <TagSetsQueryProvider>
          <TasksViewProvider
            initialState={{ tab: 'team-tasks', groupBy: 'status', facets: {} }}
            restoreEntryState
            scopeKey={`crm:${scope.type}:${scope.id}:tasks`}
            onOpenTask={(task, options) => {
              if (
                workspace?.host.record.openItem(
                  {
                    type: 'document',
                    id: task.id,
                    name: task.fallbackName ?? 'Task',
                    fileType: 'md',
                    subType: { type: 'task' },
                  },
                  options?.event
                )
              )
                return true;
              layout.openWithSplit(
                { type: 'task', id: task.id },
                { preferNewSplit: options?.event?.shiftKey }
              );
              return true;
            }}
            onCloseTask={() => {}}
            onCreateTask={(options) => composeTask(scope, options)}
            sourceFactory={(state, options) =>
              useTasksDataSource(state, {
                ...options,
                crm: () => ({ type: scope.type, id: scope.id }),
              })
            }
          >
            <RecordTasksBody
              onCreateTask={() => composeTask(scope)}
              onFailure={() => props.onFailure?.()}
            />
          </TasksViewProvider>
        </TagSetsQueryProvider>
      )}
    </Show>
  );
}

function RecordTasksBody(props: {
  onCreateTask: () => void;
  onFailure: () => void;
}) {
  const { state, setState, source } = useTasksView();
  whenListFails(() => !!source.error(), props.onFailure);
  let listElement: HTMLDivElement | undefined;

  return (
    <RecordSection
      title="Tasks"
      search={state.search}
      onSearchChange={(search) => setState('search', search)}
      onSearchEscape={() => listElement?.focus()}
      actions={<TasksControls />}
      createAction={{ label: 'New task', onClick: props.onCreateTask }}
      toolbarCreate
    >
      <TaskList
        loadingContent={<CrmListSkeleton label="Loading tasks" />}
        errorContent={
          <CrmListError
            title="Tasks couldn’t be loaded."
            onRetry={() => {
              props.onFailure();
              return source.refresh();
            }}
          />
        }
        emptyContent={
          state.search.trim() && source.hasMore() ? (
            <span>Search more results to find matching tasks.</span>
          ) : state.search.trim() ? (
            <CrmListSearchEmpty
              title="No tasks match this search"
              onClearSearch={() => setState('search', '')}
            />
          ) : (
            <CrmListEmpty
              title="No tasks yet"
              graphic={EmptyStateTasksGraphic}
              description="Tasks associated with this record will appear here."
              action={{ label: 'New task', onClick: props.onCreateTask }}
            />
          )
        }
        ref={(element) => {
          listElement = element;
        }}
      />
    </RecordSection>
  );
}
