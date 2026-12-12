import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { t } from '@app/lib/i18n';
import { TaskRowsSkeleton } from './tasks-skeleton';

/** Tasks while its code loads: the task lists and the searchable list. */
export function TasksViewSkeleton() {
  return (
    <ViewSkeleton.Root asidePreferenceKey="tasks">
      <ViewSkeleton.Sidebar
        title={t('nav.tasks')}
        createLabel={t('viewMenus.newTask')}
      />
      <ViewSkeleton.Main
        title={t('viewMenus.myTasks')}
        controls={[1, 3, 2, '+ New ⌄', 1]}
        searchPlaceholder={t('tasksView.searchTasks')}
      >
        <TaskRowsSkeleton />
      </ViewSkeleton.Main>
    </ViewSkeleton.Root>
  );
}
