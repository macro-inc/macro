import { t } from '@app/lib/i18n';
import { replacePaneSearchParams } from '@app/lib/split-router';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { useContactFilterLabels } from '@core/user/use-contact-filter-options';
import { writeClipboardData } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import BookmarkIcon from '@phosphor/bookmark-simple.svg';
import DotsIcon from '@phosphor/dots-three.svg';
import InfoIcon from '@phosphor/info.svg';
import WarningIcon from '@phosphor/warning-circle.svg';
import {
  Button,
  ButtonGroup,
  type DialogHandle,
  Dropdown,
  openDialog,
  Tooltip,
} from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { ok } from 'neverthrow';
import { For, getOwner, type Owner, onCleanup, Show } from 'solid-js';
import { SavedViewCreateButton } from '../../saved-views/components/saved-view-create-button';
import {
  SavedViewList,
  SavedViewListEntries,
  SavedViewListRow,
} from '../../saved-views/components/saved-view-list';
import { SavedViewMenuItems } from '../../saved-views/components/saved-view-menu';
import type { SavedView } from '../../saved-views/core/saved-view';
import {
  savedViewErrorMessage,
  useUpdateSavedView,
} from '../../saved-views/queries/saved-view-actions';
import { toSavedView } from '../../saved-views/queries/saved-views';
import { SavedViewAppearanceMenu } from '../../saved-views/saved-view-appearance';
import {
  DeleteSavedViewDialog,
  SavedViewDialog,
} from '../../saved-views/views/saved-view-dialogs';
import {
  isTaskDateSort,
  TASK_GROUP_OPTIONS,
  TASK_SORT_OPTIONS,
} from '../constants';
import {
  TASK_DUE_DATE_BUCKETS,
  TASK_START_DATE_BUCKETS,
} from '../core/task-due-date';
import { TASK_VIEWER } from '../filters/task-facets';
import { useTaskProjectLabels } from '../filters/task-project-options';
import {
  materializeTaskSavedView,
  readTaskSavedView,
  type TaskSavedViewConfig,
  type TaskSavedViewIssue,
} from '../filters/task-saved-view';
import { useTaskFilters } from '../filters/use-task-filters';
import { tasksTabSearch, tasksTabSearchCodec } from '../tasks-tab-search';
import { useTasksView } from '../tasks-view-context';

const LAYOUT_LABELS = {
  list: 'List',
  board: 'Board',
  gantt: 'Gantt',
  tree: 'Tree',
};

function sortDirectionLabel(sort: TaskSavedViewConfig['sort'][number]) {
  if (isTaskDateSort(sort.id)) return 'missing last';
  if (sort.id === 'status' || sort.id === 'priority')
    return sort.reversed ? 'reverse order' : 'option order';
  if (sort.id === 'title')
    return sort.reversed ? t('viewMenus.sortZToA') : t('viewMenus.sortAToZ');
  return sort.reversed ? 'oldest first' : 'newest first';
}

function TaskSavedViewSummary(props: {
  config: TaskSavedViewConfig;
  omittedFilters?: TaskSavedViewIssue[];
}) {
  const { state } = useTasksView();
  const filters = useTaskFilters();
  const selection = () => materializeTaskSavedView(props.config);
  const projects = useTaskProjectLabels(
    () => selection().facets.project ?? [],
    () => true
  );
  const dueDateLabel = () => {
    const filter = props.config.dueDate;
    if (!filter) return;
    if (filter.type === 'range')
      return `Custom range (${filter.start ?? 'Any'} – ${filter.end ?? 'Any'})`;
    if (filter.type === 'has_due_date') return 'Has due date';
    return TASK_DUE_DATE_BUCKETS.find((bucket) => bucket.id === filter.type)
      ?.label;
  };
  const startDateLabel = () => {
    const filter = props.config.startDate;
    if (!filter) return;
    if (filter.type === 'range')
      return `Custom range (${filter.start ?? 'Any'} – ${filter.end ?? 'Any'})`;
    if (filter.type === 'has_start_date') return 'Has start date';
    return TASK_START_DATE_BUCKETS.find((bucket) => bucket.id === filter.type)
      ?.label;
  };
  const people = useContactFilterLabels(() =>
    [
      ...new Set([
        ...(selection().facets.assignees ?? []),
        ...(selection().facets['created-by'] ?? []),
      ]),
    ].filter((id) => id !== TASK_VIEWER)
  );
  return (
    <>
      <Show when={props.omittedFilters?.length}>
        <p role="alert" class="rounded-lg bg-failure-bg p-3 text-failure-ink">
          Unsupported filters or view settings will not be copied. If no filters
          are supported, the copy will be unfiltered. The original view stays
          unchanged.
        </p>
      </Show>
      <For each={filters.groups().filter((group) => group.id !== 'project')}>
        {(group) => (
          <Show when={(selection().facets[group.id] ?? []).length}>
            <p>
              {group.label}:{' '}
              {(selection().facets[group.id] ?? [])
                .map((id) => {
                  if (group.id === 'assignees' || group.id === 'created-by')
                    return id === TASK_VIEWER
                      ? 'Me'
                      : (people().get(id)?.label ?? 'Unavailable option');
                  return (
                    group.options.find((option) => option.id === id)?.label ??
                    'Unavailable option'
                  );
                })
                .join(', ')}
            </p>
          </Show>
        )}
      </For>
      <Show when={projects().length}>
        <p>
          Project:{' '}
          {projects()
            .map((option) => option.label)
            .join(', ')}
        </p>
      </Show>
      <Show when={dueDateLabel()}>{(label) => <p>Due date: {label()}</p>}</Show>
      <Show when={startDateLabel()}>
        {(label) => <p>Start date: {label()}</p>}
      </Show>
      <p>Layout: {LAYOUT_LABELS[props.config.layout]}</p>
      <p>
        Group by:{' '}
        {
          TASK_GROUP_OPTIONS.find(
            (option) => option.id === props.config.groupBy
          )?.label
        }
      </p>
      <p>
        Sort:{' '}
        {props.config.sort
          .map(
            (sort) =>
              `${TASK_SORT_OPTIONS.find((option) => option.id === sort.id)?.label} (${sortDirectionLabel(sort)})`
          )
          .join(', ') || 'Default'}
      </p>
      <Show when={state.search.trim()}>
        <p>Search text is not included.</p>
      </Show>
    </>
  );
}

/** The host scope survives menu handoffs and expires on navigation or disposal. */
function useTaskSavedViewRequest() {
  const { savedViews, savedViewScope } = useTasksView();
  return () => {
    const scope = savedViewScope();
    return {
      revision: savedViews?.revision() ?? 0,
      isCurrent: (id?: string) =>
        Boolean(
          scope && scope === savedViewScope() && (!id || id === scope.id)
        ),
    };
  };
}

function useReloadTaskSavedView() {
  const { savedViews, savedViewSource } = useTasksView();
  const captureRequest = useTaskSavedViewRequest();
  return async () => {
    if (!savedViews || !savedViewSource) return;
    const request = captureRequest();
    await savedViewSource.refresh();
    const record = savedViewSource.data();
    if (record && request.isCurrent(record.id)) savedViews.reset(record);
  };
}
/** Creation is shared by capture, duplication, and the unsaved-view toolbar. */
function useCreateTaskSavedViewDialog(owner = getOwner()) {
  const {
    savedViews,
    savedViewsList,
    savedViewTeam,
    savedViewCreation: creation,
    startSavedView,
    selectCreatedSavedView,
  } = useTasksView();
  const captureRequest = useTaskSavedViewRequest();
  const viewerId = useUserId();
  const open = (omittedFilters?: TaskSavedViewIssue[]) => {
    const draft = creation?.current();
    if (!savedViews || !savedViewsList || !draft) return;
    const request = captureRequest();
    return openDialog(
      SavedViewDialog,
      () => ({
        refresh: savedViewsList.refresh,
        viewerId,
        isCurrent: () =>
          request.isCurrent() && creation?.current()?.id === draft.id,
        mode: 'create' as const,
        id: draft.id,
        existing: creation?.persisted(),
        name: draft.name,
        sharedTeamId: draft.sharedTeamId,
        appearance: draft.appearance,
        config: savedViews.capture().unwrapOr(draft.config),
        title: 'Save view',
        submitLabel: 'Save view',
        summary: (
          <TaskSavedViewSummary
            config={readTaskSavedView(draft.config).config}
            omittedFilters={omittedFilters}
          />
        ),
        team: savedViewTeam?.(),
        onChange: (fields: { name: string; sharedTeamId: string | null }) =>
          creation?.update(fields),
        onSaved: (created: SavedView) => {
          if (request.isCurrent() && creation?.confirm(created))
            selectCreatedSavedView(created.id);
        },
      }),
      { owner }
    );
  };
  return (record?: SavedView) => {
    if (!savedViews || !creation) return;
    if (!record && creation.current()) return open();
    const selected = savedViews.view();
    const copyStored =
      record &&
      !(selected.kind === 'saved' && selected.record.id === record.id);
    const captured = copyStored
      ? ok(readTaskSavedView(record.config).config)
      : savedViews.capture();
    if (captured.isErr()) {
      toast.failure(captured.error);
      return;
    }
    const name = record ? `${record.name.slice(0, 113)} (copy)` : 'New view';
    let handle: DialogHandle | undefined;
    startSavedView(
      captured.value,
      name,
      () => {
        handle = open(
          record ? readTaskSavedView(record.config).issues : undefined
        );
      },
      true,
      record?.appearance
    );
    return handle;
  };
}

function TaskSavedViewMenuItems(props: {
  record: SavedView;
  owner: Owner | null;
  defer: (action: () => void) => void;
  mobile?: boolean;
}) {
  const {
    savedViews,
    savedViewsList,
    savedViewTeam,
    savedViewScope,
    leaveSavedView,
  } = useTasksView();
  const captureRequest = useTaskSavedViewRequest();
  const viewerId = useUserId();
  const create = useCreateTaskSavedViewDialog(props.owner);
  const edit = () => {
    if (!savedViews || !savedViewsList) return;
    const record = props.record;
    const request = captureRequest();
    props.defer(() =>
      openDialog(
        SavedViewDialog,
        () => ({
          mode: 'edit' as const,
          refresh: savedViewsList.refresh,
          viewerId,
          record,
          team: savedViewTeam?.(),
          isCurrent: request.isCurrent,
          onSaved: (updated) => {
            if (request.isCurrent(updated.id))
              savedViews.acceptConfirmed(updated);
          },
        }),
        { owner: props.owner }
      )
    );
  };
  const remove = () => {
    if (!savedViews || !savedViewsList) return;
    const record = props.record;
    const request = captureRequest();
    props.defer(() =>
      openDialog(
        DeleteSavedViewDialog,
        {
          refresh: savedViewsList.refresh,
          viewerId,
          record,
          isCurrent: request.isCurrent,
          onDeleted: (deleted, viewer) => {
            const scope = savedViewScope();
            if (scope?.id === deleted.id && scope.viewerId === viewer)
              leaveSavedView();
          },
        },
        { owner: props.owner }
      )
    );
  };
  return (
    <SavedViewMenuItems
      mobile={props.mobile}
      editLabel={t('viewMenus.editView')}
      deleteLabel="Delete"
      owned={props.record.ownerId === viewerId()}
      appearance={
        <SavedViewAppearanceMenu view={props.record} defer={props.defer} />
      }
      onEdit={edit}
      onDelete={remove}
      onDuplicate={() => {
        const record = props.record;
        props.defer(() => create(record));
      }}
      onCopyLink={() => copySavedViewLink(props.record.id)}
    />
  );
}

export function TaskSavedViewsList(props: {
  /** False while another view (Time) shows, so no saved view reads as open. */
  showSelection?: boolean;
}) {
  const {
    savedViews,
    savedViewsList,
    selectSavedView,
    startSavedView,
    savedViewCreation,
    closeTask,
  } = useTasksView();
  const [attachCreateHotkeys] = useHotkeyDOMScope('create-saved-view', true);
  const viewerId = useUserId();
  const owner = getOwner();
  const selectedId = () => {
    const view = savedViews?.view();
    return view?.kind === 'saved' ? view.record.id : undefined;
  };
  const items = () => savedViewCreation?.items() ?? savedViewsList?.items();
  const entries = () =>
    savedViewCreation?.entries() ??
    (items() ?? []).map((record) => ({ kind: 'saved' as const, record }));
  return (
    <Show when={savedViews && savedViewsList}>
      {(views) => (
        <>
          <SavedViewList.Items label={t('viewMenus.savedTaskViews')}>
            <SavedViewListEntries entries={entries()} onDraftSelect={closeTask}>
              {(record) => (
                <SavedViewListRow
                  view={record()}
                  touchActions={isTouchDevice()}
                  selected={
                    props.showSelection !== false &&
                    selectedId() === record().id
                  }
                  scopeKey={viewerId()}
                  onSelect={() => selectSavedView(record().id)}
                  menu={(defer) => (
                    <TaskSavedViewMenuItems
                      record={record()}
                      mobile={isTouchDevice()}
                      owner={owner}
                      defer={defer}
                    />
                  )}
                />
              )}
            </SavedViewListEntries>
          </SavedViewList.Items>
          <Show when={views().loading() && !items()}>
            <Skeleton.List label="Loading views" count={3} />
          </Show>
          <Show when={views().error()}>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => fireAndForget(views().refresh(), 'saved-views')}
            >
              Retry loading views
            </Button>
          </Show>
          <Show when={views().hasMore()}>
            <Button
              size="sm"
              variant="ghost"
              disabled={views().loadingMore()}
              onClick={() => fireAndForget(views().loadMore(), 'saved-views')}
            >
              Load more views
            </Button>
          </Show>
          <SavedViewCreateButton
            ref={attachCreateHotkeys}
            onCreate={() => startSavedView()}
          />
        </>
      )}
    </Show>
  );
}

async function copySavedViewLink(id: string) {
  const params = tasksTabSearchCodec.serialize({
    ...tasksTabSearch.defaults,
    savedView: id,
  });
  if (!params) return;
  const url = new URL('/app/component/tasks', window.location.origin);
  replacePaneSearchParams(url.searchParams, [
    { [tasksTabSearch.namespace]: params },
  ]);
  const copied = await writeClipboardData({ 'text/plain': url.toString() });
  if (!copied) toast.failure('Could not copy link');
  return copied;
}

export function TaskSaveViewButton() {
  const { savedViews } = useTasksView();
  const create = useCreateTaskSavedViewDialog();
  const visible = () => {
    const view = savedViews?.view();
    return view?.kind === 'default' && view.changed;
  };
  return (
    <Show when={visible()}>
      <Button variant="primary" onClick={() => create()}>
        Save view
      </Button>
    </Show>
  );
}

type TaskSavedViewDialogProps = {
  dialogOwner?: Owner | null;
  onCreate?: (create: () => DialogHandle | undefined) => void;
};
export function TaskSavedViewCreateBanner(props: TaskSavedViewDialogProps) {
  const { savedViews, leaveSavedView } = useTasksView();
  const create = useCreateTaskSavedViewDialog(props.dialogOwner ?? getOwner());
  const showCreate = () => (props.onCreate ? props.onCreate(create) : create());
  const creating = () => savedViews?.view().kind === 'new';
  const visible = () => {
    const view = savedViews?.view();
    return (view?.kind === 'default' || view?.kind === 'new') && view.changed;
  };
  return (
    <Show when={visible()}>
      <div
        role="status"
        class="flex shrink-0 items-center gap-2 bg-accent-bg px-3 py-2 text-sm"
      >
        <InfoIcon class="size-4 shrink-0 text-accent" aria-hidden="true" />
        <span class="min-w-0 flex-1">Save these filters as a view</span>
        <Button size="sm" variant="primary" onClick={showCreate}>
          <BookmarkIcon class="size-4" aria-hidden="true" />
          Save view
        </Button>
        <Show when={creating()}>
          <Button size="sm" variant="ghost" onClick={leaveSavedView}>
            Cancel
          </Button>
        </Show>
      </div>
    </Show>
  );
}

export function TaskSavedViewMenu() {
  const { savedViews } = useTasksView();
  const viewerId = useUserId();
  const owner = getOwner();
  let trigger: HTMLButtonElement | undefined;
  let menuOpen = false;
  let disposed = false;
  let pending:
    | { viewer: string | undefined; recordId: string; run: () => void }
    | undefined;
  onCleanup(() => {
    disposed = true;
    pending = undefined;
  });
  const selected = () => {
    const view = savedViews?.view();
    return view?.kind === 'saved' ? view.record : undefined;
  };
  const defer = (run: () => void) => {
    const record = selected();
    if (record) pending = { viewer: viewerId(), recordId: record.id, run };
  };
  const finish = (event: Event) => {
    const action = pending;
    pending = undefined;
    if (!action) return;
    event.preventDefault();
    queueMicrotask(() => {
      if (
        disposed ||
        menuOpen ||
        action.viewer !== viewerId() ||
        action.recordId !== selected()?.id
      )
        return;
      trigger?.focus({ preventScroll: true });
      action.run();
    });
  };
  return (
    <Show when={selected()}>
      {(record) => (
        <Dropdown
          placement="bottom-start"
          onOpenChange={(open) => {
            menuOpen = open;
            if (open) pending = undefined;
          }}
        >
          <Dropdown.Trigger
            ref={trigger}
            size="icon-md"
            variant="ghost"
            aria-label="Saved view actions"
            tooltip="Saved view actions"
          >
            <DotsIcon class="size-4" />
          </Dropdown.Trigger>
          <Dropdown.Content class="min-w-44" onCloseAutoFocus={finish}>
            <TaskSavedViewMenuItems
              record={record()}
              owner={owner}
              defer={defer}
            />
          </Dropdown.Content>
        </Dropdown>
      )}
    </Show>
  );
}

export function TaskSavedViewActions(props: TaskSavedViewDialogProps = {}) {
  const { savedViews, savedViewsList, leaveSavedView } = useTasksView();
  const captureRequest = useTaskSavedViewRequest();
  const reload = useReloadTaskSavedView();
  if (!savedViews || !savedViewsList) return null;
  const viewerId = useUserId();
  const create = useCreateTaskSavedViewDialog(props.dialogOwner ?? getOwner());
  const showCreate = (record?: SavedView) =>
    props.onCreate ? props.onCreate(() => create(record)) : create(record);
  const update = useUpdateSavedView({
    refresh: savedViewsList.refresh,
  });
  const selected = () => {
    const view = savedViews?.view();
    return view?.kind === 'saved' ? view : undefined;
  };
  let lastRequest: ReturnType<typeof captureRequest> | undefined;
  const save = async () => {
    const view = selected();
    if (
      !savedViews ||
      !view ||
      update.isPending ||
      view.record.ownerId !== viewerId() ||
      view.issues.length > 0
    )
      return;
    const config = savedViews.capture();
    if (config.isErr()) {
      toast.failure(config.error);
      return;
    }
    const request = captureRequest();
    lastRequest = request;
    const release = savedViews.retain();
    try {
      const result = await update.mutateAsync({
        id: view.record.id,
        name: view.record.name,
        config: config.value,
        expectedRevision: view.record.revision,
      });
      if (
        !result.error &&
        result.data?.updateSavedView &&
        request.isCurrent(view.record.id)
      )
        savedViews.acceptConfirmed(toSavedView(result.data.updateSavedView));
    } finally {
      release();
    }
  };
  const failure = () => {
    const error = update.error;
    const pending = update.isPending;
    return !pending && selected()?.dirty && lastRequest?.isCurrent()
      ? error
      : null;
  };
  let errorMessage: HTMLSpanElement | undefined;
  return (
    <>
      <Show when={savedViews?.view().kind === 'new' || selected()?.dirty}>
        <Show
          when={savedViews?.view().kind === 'new'}
          fallback={
            <HeaderActionGroup label="Saved view actions" size="md">
              <Show when={selected()?.record.ownerId === viewerId()}>
                <ButtonGroup.Button
                  variant="primary"
                  class="touch:order-last"
                  disabled={update.isPending || !!selected()?.issues.length}
                  title={
                    selected()?.issues.length
                      ? 'Update the app or remove unsupported settings before saving.'
                      : undefined
                  }
                  onClick={() => fireAndForget(save(), 'saved-views')}
                >
                  Save changes
                </ButtonGroup.Button>
              </Show>
              <ButtonGroup.Button
                variant="ghost"
                onClick={() => savedViews?.reset()}
              >
                Reset
              </ButtonGroup.Button>
            </HeaderActionGroup>
          }
        >
          <div class="flex items-center gap-2">
            <Button variant="primary" onClick={() => showCreate()}>
              Save view
            </Button>
            <Button variant="ghost" onClick={leaveSavedView}>
              Cancel
            </Button>
          </div>
        </Show>
      </Show>
      <Show when={failure()}>
        {(error) => (
          <HeaderActionGroup label="Saved view save error" size="md">
            <Tooltip.Root measureTarget={() => errorMessage}>
              <Tooltip.Trigger
                as="span"
                ref={errorMessage}
                role="alert"
                class="max-w-48 truncate text-xs text-failure-ink"
              >
                {savedViewErrorMessage(error())}
              </Tooltip.Trigger>
              <Tooltip.Portal>
                <Tooltip.Content>
                  {savedViewErrorMessage(error())}
                </Tooltip.Content>
              </Tooltip.Portal>
            </Tooltip.Root>
            <Show
              when={error().graphQLErrors[0]?.extensions.code === 'CONFLICT'}
            >
              <ButtonGroup.Button
                variant="ghost"
                onClick={() => fireAndForget(reload(), 'saved-views')}
              >
                Reload saved view
              </ButtonGroup.Button>
            </Show>
            <ButtonGroup.Button
              variant="ghost"
              onClick={() => showCreate(selected()?.record)}
            >
              Duplicate
            </ButtonGroup.Button>
          </HeaderActionGroup>
        )}
      </Show>
    </>
  );
}

/** Missing or unauthorized definitions never fall back to an unfiltered list. */
export function TaskSavedViewFailure() {
  const { savedViews, setTab } = useTasksView();
  const message = () => {
    const view = savedViews?.view();
    return view?.kind === 'unavailable' ? view.message : undefined;
  };
  return (
    <div class="flex h-full flex-col items-center justify-center gap-4 p-6 text-sm">
      <p role="alert">{message()}</p>
      <Button variant="ghost" onClick={() => setTab('my-tasks')}>
        Return to Tasks
      </Button>
    </div>
  );
}

export function TaskSavedViewWarning() {
  const { savedViews, savedViewsList } = useTasksView();
  const captureRequest = useTaskSavedViewRequest();
  const reload = useReloadTaskSavedView();
  if (!savedViews || !savedViewsList) return null;
  const viewerId = useUserId();
  const update = useUpdateSavedView({ refresh: savedViewsList.refresh });
  const selected = () => {
    const view = savedViews.view();
    return view.kind === 'saved' ? view : undefined;
  };
  const issues = () => selected()?.issues ?? [];
  let lastRequest: ReturnType<typeof captureRequest> | undefined;
  const removeUnsupported = async () => {
    const view = selected();
    if (
      !view?.issues.length ||
      update.isPending ||
      view.record.ownerId !== viewerId()
    )
      return;
    const request = captureRequest();
    lastRequest = request;
    const result = await update.mutateAsync({
      id: view.record.id,
      name: view.record.name,
      config: readTaskSavedView(view.record.config).config,
      expectedRevision: view.record.revision,
    });
    if (
      !result.error &&
      result.data?.updateSavedView &&
      request.isCurrent(view.record.id)
    )
      savedViews.acceptConfirmed(toSavedView(result.data.updateSavedView));
  };
  const failure = () =>
    !update.isPending && lastRequest?.isCurrent() ? update.error : null;
  const labels: Record<string, string> = {
    statusOptionIds: 'Status',
    priorityOptionIds: 'Priority',
    assignees: 'Assignee',
    creators: 'Created by',
    tags: 'Tags',
    kind: 'View type',
    version: 'View version',
    filters: 'Filters',
    layout: 'Layout',
    groupBy: 'Group by',
    sort: 'Sort',
    columns: 'Columns',
  };
  const skipped = () =>
    [
      ...new Set(
        issues().map(({ path }) => {
          const field = path[0] === 'filters' ? (path[1] ?? path[0]) : path[0];
          return labels[field] ?? field ?? 'Saved definition';
        })
      ),
    ].join(', ');
  return (
    <Show when={issues().length}>
      <div
        role="alert"
        class="flex shrink-0 items-start gap-2 border-b border-failure/30 bg-failure-bg px-4 py-3 text-sm text-failure-ink"
      >
        <WarningIcon class="mt-0.5 size-4 shrink-0" />
        <div class="min-w-0 flex-1">
          <p class="font-medium">Some saved settings were skipped.</p>
          <p class="break-words">Skipped settings: {skipped()}</p>
          <Show when={failure()}>
            {(error) => <p>{savedViewErrorMessage(error())}</p>}
          </Show>
        </div>
        <Show when={selected()?.record.ownerId === viewerId()}>
          <div class="flex shrink-0 flex-col items-end gap-2">
            <Button
              size="sm"
              variant="ghost"
              disabled={update.isPending}
              onClick={() => fireAndForget(removeUnsupported(), 'saved-views')}
            >
              {update.isPending ? 'Saving…' : 'Remove & save'}
            </Button>
            <Show
              when={failure()?.graphQLErrors[0]?.extensions.code === 'CONFLICT'}
            >
              <Button
                size="sm"
                variant="ghost"
                onClick={() => fireAndForget(reload(), 'saved-views')}
              >
                Reload saved view
              </Button>
            </Show>
          </div>
        </Show>
      </div>
    </Show>
  );
}
