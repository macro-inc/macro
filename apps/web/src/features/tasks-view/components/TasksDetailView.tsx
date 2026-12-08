import type { EntityDetailTarget } from '@app/components/entity-detail/entity-detail-target';
import { useListNavigationHotkeys } from '@app/components/entity-detail/use-list-navigation-hotkeys';
import { useListDetailNavigation } from '@app/components/list';
import { useRouteParams, useSplitRouter } from '@app/lib/split-router';
import { taskDetailRoute } from '@app/routes/routes';
import { MarkdownDetailBreadcrumbItem } from '@block-md/component/MarkdownDetailBreadcrumbItem';
import { SidePanel } from '@components/app/side-panel';
import { paneOf } from '@components/app/split-layout/layoutManager';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  leaveDeletedEntry,
  showsDocument,
} from '@components/app/split-layout/leave-deleted-entry';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { Show } from 'solid-js';
import { leaveDeletedTasks } from '../leave-deleted-tasks';
import { useTasksView } from '../tasks-view-context';
import type { TaskDetailTarget } from '../types';
import { MobileTaskDetailPane } from '../views/mobile/task-detail-pane';
import { TaskDetailPane } from '../views/task-detail-pane';
import { TaskDetail } from './TaskDetail';

export function TasksDetailView(props: {
  task: TaskDetailTarget;
  onClose?: () => void;
  breadcrumbOrder?: number;
  /** False where no task list sits beside the task, so j/k step nothing. */
  listNavigation?: boolean;
}) {
  const { source, openTask, taskShownElsewhere, selectedTask } = useTasksView();
  const panel = useSplitPanelOrThrow();
  const router = useSplitRouter();
  const leaveDeleted = () =>
    fireAndForget(
      props.onClose
        ? leaveDeletedEntry(
            router,
            showsDocument(router.routes, props.task.id),
            {
              pane: paneOf(panel.handle.id),
              openList: props.onClose,
            }
          )
        : leaveDeletedTasks(router, [props.task.id]),
      'tasks-view'
    );
  const listNavigation = useListDetailNavigation({
    currentId: () => props.task.id,
    source,
    getEntity: (row) => (row.kind === 'entity' ? row.entity : undefined),
    getContinuation: (row) => {
      if (row.kind !== 'load-more') return;
      const groupId = row.groupId;
      return groupId === undefined
        ? source.loadMore
        : () => source.loadMoreGroup(groupId);
    },
    open: (task) =>
      openTask({ id: task.id, fallbackName: task.name }, { keepActive: true }),
    isHeldElsewhere: (task) => taskShownElsewhere(task.id),
    onError: () => toast.failure('Unable to open the next or previous task'),
  });
  useListNavigationHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: () =>
      props.listNavigation !== false &&
      panel.isPanelActive() &&
      selectedTask()?.id === props.task.id,
    navigation: listNavigation,
  });
  const breadcrumbValue = () => `task:${props.task.id}`;
  const metadata = (): EntityDetailTarget => ({
    type: 'document',
    id: props.task.id,
    fileType: 'md',
    subType: { type: 'task' },
    fallbackName: props.task.fallbackName,
  });

  const detail = () => (
    <TaskDetail
      task={props.task}
      onDuplicate={(id, name) => openTask({ id, fallbackName: name })}
      onDelete={leaveDeleted}
    >
      {(context) => (
        <MarkdownDetailBreadcrumbItem
          value={breadcrumbValue()}
          metadata={metadata()}
          order={props.breadcrumbOrder ?? 1}
          documentId={props.task.id}
          kind="task"
          fallbackName={props.task.fallbackName}
          ownerId={context.data.metadata.owner}
          projectId={context.data.metadata.projectId ?? undefined}
          onClose={leaveDeleted}
          onDuplicate={(id, name) => openTask({ id, fallbackName: name })}
        />
      )}
    </TaskDetail>
  );

  return (
    <SidePanel.Root floating>
      <Show
        when={isTouchDevice()}
        fallback={
          <TaskDetailPane documentId={props.task.id}>{detail()}</TaskDetailPane>
        }
      >
        <MobileTaskDetailPane>{detail()}</MobileTaskDetailPane>
      </Show>
    </SidePanel.Root>
  );
}

export function TasksDetailRouteView() {
  const params = useRouteParams(taskDetailRoute);
  return <TasksDetailView task={{ id: params.taskId }} />;
}
