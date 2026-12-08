import { Match, Suspense, Switch } from 'solid-js';
import { TaskList, type TaskListProps } from './components/task-list/TaskList';
import { TaskParentDropProvider } from './components/task-list/task-parent-drop';
import { TasksBoard } from './tasks-board';
import { TasksGantt } from './tasks-gantt';
import { TasksSkeleton } from './tasks-skeleton';
import { useTasksView } from './tasks-view-context';

/** Renders the selected layout from the host's task scope and navigation capabilities. */
export function TasksContent(props: TaskListProps) {
  const { state } = useTasksView();
  const taskList = () => (
    <TaskList
      ref={props.ref}
      referencePropertyIds={props.referencePropertyIds}
      emptyContent={props.emptyContent}
      loadingContent={props.loadingContent}
      errorContent={props.errorContent}
      listStart={props.listStart}
      scrollContainer={props.scrollContainer}
      scrollStart={props.scrollStart}
      stickyInset={props.stickyInset}
    />
  );

  return (
    <Suspense
      fallback={props.loadingContent ?? <TasksSkeleton layout={state.layout} />}
    >
      <Switch>
        <Match when={state.layout === 'board'}>
          <TasksBoard ref={props.ref} />
        </Match>
        <Match when={state.layout === 'gantt'}>
          <TasksGantt ref={props.ref} />
        </Match>
        <Match when={state.layout === 'tree'}>
          <TaskParentDropProvider>{taskList()}</TaskParentDropProvider>
        </Match>
        <Match when={state.layout === 'list'}>{taskList()}</Match>
      </Switch>
    </Suspense>
  );
}
