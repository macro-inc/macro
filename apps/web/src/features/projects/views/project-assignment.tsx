import { SearchBar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Dialog } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, For, Show } from 'solid-js';
import { useProjectsContext } from '../context/projects-context';
import { canEditProject } from '../core/project';

export function ProjectAssignment(props: {
  taskIds: readonly string[];
  onClose(): void;
}) {
  const context = useProjectsContext();
  const [search, setSearch] = createSignal('');
  const query = debouncedDependent(search, 150);
  const source = context.createCollectionSource(() => ({
    query: query().trim() || undefined,
    sort: 'updated',
    descending: true,
  }));
  const commands = context.createCommands();
  const close = () => {
    if (!commands.pending()) props.onClose();
  };
  const [remaining, setRemaining] = createSignal<readonly string[]>(
    props.taskIds
  );
  const [error, setError] = createSignal<string>();
  const assign = async (projectId?: string) => {
    setError(undefined);
    try {
      const results = await commands.assignTasks(projectId, remaining());
      const failed = results.filter((item) => item.error);
      if (!failed.length) {
        props.onClose();
        return;
      }
      setRemaining(failed.map((item) => item.taskId));
      setError(
        t('tasksView.tasksNotUpdatedWithError', {
          count: failed.length,
          error: failed[0].error ?? '',
        })
      );
    } catch (error) {
      setError(
        error instanceof Error
          ? error.message
          : t('tasksView.setProjectFailedPeriod')
      );
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close();
      }}
      class="max-w-lg"
    >
      <div class="flex flex-col gap-3 p-4">
        <Dialog.Title>
          {remaining().length > 1
            ? t('tasksView.addTasksToProject', { count: remaining().length })
            : t('tasksView.addToProject')}
        </Dialog.Title>
        <SearchBar
          label={t('viewMenus.searchProjectsLabel')}
          placeholder={t('viewMenus.searchProjectsLabel')}
          value={search()}
          onValueChange={setSearch}
          onEscape={close}
        />
        <Button
          variant="ghost"
          class="justify-start"
          disabled={commands.pending()}
          onClick={() => fireAndForget(assign(), 'projects')}
        >
          {t('taskProperties.noProject')}
        </Button>
        <div class="max-h-80 overflow-y-auto">
          <For each={source.rows()}>
            {(row) => (
              <Button
                variant="ghost"
                class="w-full justify-start"
                disabled={commands.pending() || !canEditProject(row.project)}
                onClick={() =>
                  fireAndForget(assign(row.project.id), 'projects')
                }
              >
                <EntityIcon
                  targetType="initiative"
                  appearance={row.project.appearance}
                  size="xs"
                  theme="monochrome"
                />
                <span class="truncate">{row.project.name}</span>
                <Show when={!canEditProject(row.project)}>
                  <span class="ml-auto text-xs text-ink-muted">
                    {t('tasksView.readOnly')}
                  </span>
                </Show>
              </Button>
            )}
          </For>
        </div>
        <Show when={source.loading()}>
          <Skeleton.List label={t('tasksView.loadingProjects')} count={5} />
        </Show>
        <Show when={source.error()}>
          <p role="alert" class="text-sm text-failure">
            {t('tasksView.loadProjectsFailedPeriod')}
          </p>
          <Button
            variant="ghost"
            onClick={() => fireAndForget(source.refresh(), 'projects')}
          >
            {t('tasksView.tryAgain')}
          </Button>
        </Show>
        <Show
          when={
            !source.loading() && !source.error() && source.rows()?.length === 0
          }
        >
          <p class="py-4 text-center text-sm text-ink-muted">
            {t('tasksView.noMatchingProjects')}
          </p>
        </Show>
        <Show when={source.hasMore()}>
          <Button
            variant="secondary"
            disabled={source.loadingMore()}
            onClick={() => fireAndForget(source.loadMore(), 'projects')}
          >
            {t('tasksView.loadMoreProjects')}
          </Button>
        </Show>
        <Show when={error()}>
          {(error) => (
            <p role="alert" class="text-sm text-failure">
              {error()}
            </p>
          )}
        </Show>
        <Show when={commands.pending()}>
          <p role="status" class="text-sm text-ink-muted">
            {t('tasksView.updatingTasks')}
          </p>
        </Show>
        <div class="flex justify-end">
          <Button variant="ghost" disabled={commands.pending()} onClick={close}>
            {t('common.cancel')}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
