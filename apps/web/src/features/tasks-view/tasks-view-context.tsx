import type { EntityDetailNavigationOptions } from '@app/components/entity-detail/entity-detail-target';
import {
  createListController,
  type ListActivation,
  type ListController,
  listOwnedSlotName,
} from '@app/components/list';
import type { ColumnLayout } from '@app/components/list/columns/column-layout';
import { setSidebarSectionCollapsed } from '@app/components/view-shell';
import { useInlinePreviewLayout } from '@app/components/view-shell/use-inline-preview-layout';
import type {
  SavedViewSource,
  SavedViewsSource,
} from '@app/features/saved-views/context/saved-views-source';
import {
  createSavedViewCreation,
  type NewSavedView,
  type SavedViewCreation,
} from '@app/features/saved-views/primitives/create-saved-view-creation';
import { normalizeFacetSelection } from '@app/features/soup';
import { createTagFacetContext } from '@app/features/soup/filters/facets/tag-facet';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import {
  enableGantt,
  enableTaskTree,
} from '@app/lib/core/constant/featureFlags';
import { t } from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import {
  createSearchParams,
  useNavigate,
  useParams,
} from '@app/lib/split-router';
import {
  taskDetailRoute,
  tasksProjectsRoute,
  tasksSplitRoute,
} from '@app/routes/routes';
import { createPreviewSelectionGuard } from '@components/app/createPreviewSelectionGuard';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  useSplitPanelOrThrow,
  withSplitPanelOwner,
} from '@components/app/split-layout/layoutUtils';
import { createAssertedContextProvider } from '@core/context/createContext';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { markRowNotificationsSeenOnOpen } from '@notifications/mark-row-seen';
import { useStartDatesOff } from '@property/hooks/useStartDateEnabled';
import { useDropDeletedTags } from '@property/tags/drop-deleted-tags';
import { useTagSets, useTagSetsReady } from '@property/tags/tag-sets-context';
import { useWholeDayDates } from '@property/utils/whole-day';
import type { ContextProviderProps } from '@solid-primitives/context';
import deepEqual from 'fast-deep-equal';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  mergeProps,
  on,
  onCleanup,
  type ParentProps,
} from 'solid-js';
import {
  createStore,
  produce,
  reconcile,
  type SetStoreFunction,
  type Store,
} from 'solid-js/store';
import { TASK_DEFAULT_GROUP_BY } from './constants';
import { toTaskBoardGrouping } from './core/task-board';
import type { DateBucketBoundaries } from './core/task-due-date';
import { displayedTaskLayout } from './core/task-layout';
import { isProjectTab } from './core/task-navigation';
import {
  isTaskTreeCollapsed,
  setTaskTreeExpanded,
} from './core/task-tree-expansion';
import type { TaskFacetContext } from './filters/task-facets';
import { DEFAULT_TASK_FACET_SELECTION } from './filters/task-facets';
import {
  materializeTaskSavedView,
  type TaskSavedViewConfig,
} from './filters/task-saved-view';
import { createTasksViewPersistence } from './persistence';
import { createDateBucketBoundariesSignal } from './primitives/create-date-bucket-boundaries';
import {
  createTaskColumns,
  type TaskColumns,
} from './primitives/create-task-columns';
import {
  createTaskSavedViewDraft,
  type TaskSavedViewDraft,
} from './primitives/create-task-saved-view-draft';
import { createTasksViewSearch } from './primitives/create-tasks-view-search';
import { withStartDateFallback } from './primitives/start-date-fallback';
import {
  type TasksDataSource,
  type TasksDataSourceItem,
  type UseTasksDataSourceOptions,
  useTasksDataSource,
} from './queries/use-tasks-query';
import {
  openSubtaskComposer,
  SubtaskHostContext,
  subtaskComposerContext,
} from './subtask-composer';
import {
  type TasksTabSearchParams,
  taskDateFilterSearch,
  tasksTabSearch,
  tasksTabSearchCodec,
} from './tasks-tab-search';
import { useTasksTimeView } from './time-view';
import type {
  TaskCreateOptions,
  TaskDetailTarget,
  TaskSortId,
  TasksTab,
  TasksViewState,
  TasksViewStateOptions,
} from './types';

export type TasksViewProviderProps = ContextProviderProps & {
  initialState?: TasksViewStateOptions;
  restoreEntryState?: boolean;
  scopeKey?: string;
  /** Enables URL controls for an embedded view without sharing the parent namespace. */
  searchNamespace?: string;
  sourceFactory?: (
    state: Store<TasksViewState>,
    options: UseTasksDataSourceOptions
  ) => TasksDataSource;
  onOpenTask?: (
    task: TaskDetailTarget,
    options?: EntityDetailNavigationOptions
  ) => boolean;
  onCloseTask?: () => void;
  /** Host-owned task creation, including scope and permissions for embedded views. */
  onCreateTask?: (options?: TaskCreateOptions) => void;
  /** Hides each task's project when every task shares the host's project. */
  hideTaskProject?: boolean;
  /** Hides each task's assignees when every task has the host's assignee. */
  hideTaskAssignees?: boolean;
  savedViewTeam?: Accessor<{ id: string; name: string } | undefined>;
  /** Main Tasks supplies independent queries; embedded lists leave them out. */
  savedViewsSource?: () => SavedViewsSource;
  savedViewSource?: (
    selectedId: Accessor<string | undefined>
  ) => SavedViewSource;
};

export type TasksListActivationMetadata = {
  event?: MouseEvent;
  newSplit?: boolean;
};

type TasksListController = ListController<
  TasksDataSourceItem,
  TasksListActivationMetadata
>;

export type TasksViewContext = {
  scopeKey?: string;
  state: Store<TasksViewState>;
  calendar: Accessor<DateBucketBoundaries>;
  /** The zone lists compare whole days in; none while whole days are off. */
  wholeDayZone: Accessor<string | undefined>;
  savedViews?: TaskSavedViewDraft;
  savedViewsList?: SavedViewsSource;
  savedViewSource?: SavedViewSource;
  savedViewScope: Accessor<
    { id: string | undefined; viewerId: string | undefined } | undefined
  >;
  savedViewCreation?: SavedViewCreation;
  registerProjectViewLeave: (run: (action: () => void) => void) => () => void;
  discardNewSavedView: () => void;
  startSavedView: (
    config?: TaskSavedViewConfig,
    name?: string,
    afterStart?: () => void,
    changed?: boolean,
    appearance?: NewSavedView['appearance']
  ) => void;
  selectSavedView: (id: string) => void;
  selectCreatedSavedView: (id: string) => void;
  leaveSavedView: () => void;
  savedViewTeam?: Accessor<{ id: string; name: string } | undefined>;
  facetContext: Accessor<TaskFacetContext>;
  createTask?: TasksViewProviderProps['onCreateTask'];
  showTaskProject: Accessor<boolean>;
  showTaskAssignees: Accessor<boolean>;
  showProjectFilter: Accessor<boolean>;
  ganttEnabled: Accessor<boolean>;
  /** The `enable-task-tree` flag; false while it loads. */
  treeEnabled: Accessor<boolean>;
  /** The list and tree columns a person chose (`enable-task-columns`). */
  columns: TaskColumns;
  setState: SetStoreFunction<TasksViewState>;
  selectedTask: Accessor<TaskDetailTarget | undefined>;
  source: TasksDataSource;
  list: TasksListController;
  registerListActivationHandler: (
    handler: (
      activation: ListActivation<
        TasksDataSourceItem,
        TasksListActivationMetadata
      >
    ) => void
  ) => void;
  /** Returns false when inline detail is unavailable so the caller opens a split instead. */
  openTask: (
    task: TaskDetailTarget,
    options?: EntityDetailNavigationOptions & {
      /**
       * A step that follows the keyboard: when another split already shows
       * the task, this split stays active so its keys keep working.
       */
      keepActive?: boolean;
    }
  ) => boolean;
  /** Whether another split already shows the task, so it can't open here. */
  taskShownElsewhere: (taskId: string) => boolean;
  closeTask: () => void;
  setTab: (tab: TasksTab) => void;
  setFacets: (facets: TasksViewState['facets']) => void;
  /**
   * Filters by a single tag without changing tabs. Used by the inline
   * "filter by tag" button on entity rows.
   */
  filterByTag: (optionId: string) => void;
  /** Filters by one assignee the same way, from an assignee's hover card. */
  filterByAssignee: (userId: string) => void;
  filterByProject: (projectId: string) => void;
  setPrimarySort: (id: TaskSortId, reversed?: boolean) => void;
  isSidebarSectionOpen: (id: string) => boolean;
  setSidebarSectionOpen: (id: string, open: boolean) => void;
};

const [TasksViewStateProvider, useTasksView] = createAssertedContextProvider<
  TasksViewContext,
  TasksViewProviderProps
>('TasksView', (props) => {
  const panel = useSplitPanelOrThrow();
  const inlinePreviewLayout = useInlinePreviewLayout();
  const navigate = useNavigate();
  const routeParams = useParams<{
    taskId?: string;
    projectId?: string;
    projectsTab?: 'projects';
  }>();
  const timeView = useTasksTimeView();
  const searchNamespace = props.searchNamespace ?? tasksTabSearch.namespace;
  const syncSearch = !props.scopeKey || !!props.searchNamespace;
  const [tabSearch, setTabSearch] = createSearchParams({
    ...tasksTabSearch,
    namespace: searchNamespace,
  });
  const selectPreview = createPreviewSelectionGuard();
  const userId = useUserId();
  const tagSets = useTagSets();
  const tagSetsReady = useTagSetsReady();
  const [newSavedView, setNewSavedView] = createSignal<boolean | string>(false);
  const [savedViewNavigation, setSavedViewNavigation] = createSignal({});
  // The layout of the selected saved view or the new view draft, set when one
  // opens. Like the view's filters, it stays until the next view has loaded.
  const [savedViewColumns, setSavedViewColumns] = createSignal<ColumnLayout>();
  const showTaskProject = () => !props.hideTaskProject;
  const ganttFlag = useFeatureFlag(enableGantt);
  const ganttEnabled = () => ganttFlag().enabled;
  const treeFlag = useFeatureFlag(enableTaskTree);
  const treeEnabled = () => treeFlag().enabled;
  const calendar = createDateBucketBoundariesSignal();
  const wholeDays = useWholeDayDates();
  const wholeDayZone = () => (wholeDays() ? calendar().timeZone : undefined);

  const initial = props.initialState ?? {};
  const initialTab = initial.tab ?? 'my-tasks';

  const ownedSlot = (name: string) =>
    listOwnedSlotName(props.scopeKey ? `${props.scopeKey}:${name}` : name);
  const createState = () =>
    makePersistedState(
      createStore<TasksViewState>({
        layout: initial.layout ?? 'list',
        tab: initialTab,
        search: initial.search ?? '',
        groupBy: initial.groupBy ?? TASK_DEFAULT_GROUP_BY[initialTab],
        sort: (initial.sort ?? [{ id: 'updated_at' }]).map((item) => ({
          ...item,
        })),
        facets: normalizeFacetSelection(
          initial.facets ?? DEFAULT_TASK_FACET_SELECTION
        ),
        dueDate: initial.dueDate,
        startDate: initial.startDate,
        collapsedGroupIds: [...(initial.collapsedGroupIds ?? [])],
        collapsedTaskIds: [...(initial.collapsedTaskIds ?? [])],
        expandedTaskIds: [...(initial.expandedTaskIds ?? [])],
        treeDepth: initial.treeDepth,
        collapsedSidebarSectionIds: [
          ...(initial.collapsedSidebarSectionIds ?? []),
        ],
        columns: initial.columns?.map((entry) => ({ ...entry })),
      }),
      createTasksViewPersistence({
        handle: panel.handle,
        userId,
        restoreEntryState:
          props.restoreEntryState ?? props.initialState === undefined,
        restorePreferences: initial.collapsedSidebarSectionIds === undefined,
        scopeKey: props.scopeKey,
      })
    );
  const startDatesOff = useStartDatesOff();
  const [persistedState, setState] = props.scopeKey
    ? withSplitPanelOwner(ownedSlot('view-state'), createState)
    : createState();
  const viewSettings = withStartDateFallback(persistedState, startDatesOff);
  // Rollout fallbacks must not overwrite saved tab or layout selections.
  const state = mergeProps(viewSettings, {
    get savedViewActive() {
      return Boolean(
        props.savedViewSource && (newSavedView() || tabSearch.savedView)
      );
    },
    get layout() {
      return displayedTaskLayout(persistedState.layout, {
        touch: isTouchDevice(),
        gantt: ganttEnabled(),
        tree: treeEnabled(),
      });
    },
    get groupBy() {
      if (state.layout !== 'board') {
        return viewSettings.groupBy;
      }

      return toTaskBoardGrouping(viewSettings.groupBy);
    },
    get tab(): TasksTab {
      return persistedState.tab;
    },
  });

  // A saved view or a new view draft has its own layout. Every other list
  // shares the device's, which `persistedState.columns` holds.
  const deviceColumns = () =>
    persistedState.columns?.map((entry) => ({ ...entry }));
  const shownColumns = () =>
    state.savedViewActive ? savedViewColumns() : deviceColumns();
  const columns = createTaskColumns({
    layout: () => state.layout,
    columns: shownColumns,
    setColumns: (next) => {
      if (state.savedViewActive) setSavedViewColumns(next);
      else setState('columns', next);
    },
    host: props,
  });

  const routeTab = (): TasksTab => {
    if (props.scopeKey) return initialTab;
    if (routeParams.projectId || routeParams.projectsTab)
      return isProjectTab(tabSearch.tab) ? tabSearch.tab : 'projects';

    return tabSearch.tab;
  };
  const { setState: setStateWithSearch, setPrimarySort } =
    createTasksViewSearch({
      state: persistedState,
      setState,
      search: tabSearch,
      setSearch: setTabSearch,
      tab: routeTab,
      enabled: syncSearch,
      nonListLayoutsEnabled: () => !isTouchDevice(),
    });
  const currentSearch = (patch: Partial<TasksTabSearchParams> = {}) =>
    tasksTabSearchCodec.serialize({
      tab: state.tab,
      savedView: tabSearch.savedView,
      // Saved views retain their desktop layout through mobile task navigation.
      layout:
        isTouchDevice() && !state.savedViewActive
          ? 'list'
          : persistedState.layout,
      // Layout and rollout fallbacks must not overwrite the selected sort,
      // grouping or date filters.
      sort: persistedState.sort[0]?.id,
      sortReversed: persistedState.sort[0]
        ? persistedState.sort[0].reversed
          ? 'true'
          : 'false'
        : undefined,
      groupBy: persistedState.groupBy,
      ...taskDateFilterSearch(persistedState),
      ...patch,
    });
  const isGroupExpanded = (groupId: string) =>
    !state.collapsedGroupIds.includes(groupId);

  let savedViews: TaskSavedViewDraft | undefined;
  let savedViewCreation: SavedViewCreation | undefined;
  let projectViewLeave = (action: () => void) => action();
  const runViewNavigation = (action: () => void) =>
    projectViewLeave(() => {
      if (savedViewCreation) savedViewCreation.run(action);
      else action();
    });
  const facetContext = (): TaskFacetContext => {
    const tags = new Map(
      createTagFacetContext(tagSets()).tagPropertyDefinitionByOptionId
    );
    for (const [option, property] of savedViews?.tagBindings() ?? [])
      tags.set(option, property);
    return { tagPropertyDefinitionByOptionId: tags, viewerId: userId() };
  };
  const savedViewsList = props.savedViewsSource?.();
  const savedView = props.savedViewSource?.(() => tabSearch.savedView);
  const applyTaskFacets = (tab: TasksTab, facets: TasksViewState['facets']) =>
    setState(
      produce((draft) => {
        draft.tab = tab;
        draft.facets = normalizeFacetSelection(facets);
        draft.collapsedGroupIds = [];
      })
    );
  const navigateSavedView = (id: string | undefined) => {
    setSavedViewNavigation({});
    setTabSearch(
      {
        savedView: id,
        tab: persistedState.tab,
        layout: persistedState.layout,
        groupBy: persistedState.groupBy,
        sort: persistedState.sort[0]?.id,
        sortReversed: persistedState.sort[0]?.reversed ? 'true' : 'false',
        ...taskDateFilterSearch(persistedState),
      },
      { history: 'replace' }
    );
    closeTask();
  };
  const selectSavedView = (id: string) => {
    const select = () =>
      batch(() => {
        savedViewCreation?.discard();
        setNewSavedView(false);
        navigateSavedView(id);
      });
    runViewNavigation(select);
  };
  const selectCreatedSavedView = (id: string) =>
    batch(() => {
      // Keep the created draft active until the router installs its ID.
      setNewSavedView(id);
      navigateSavedView(id);
    });
  const startSavedView = (
    config?: TaskSavedViewConfig,
    name = t('viewMenus.newView'),
    afterStart?: () => void,
    changed = false,
    appearance?: NewSavedView['appearance']
  ) => {
    const start = () => {
      batch(() => {
        const restored = config
          ? materializeTaskSavedView(config)
          : {
              facets: DEFAULT_TASK_FACET_SELECTION,
              layout: 'list' as const,
              groupBy: TASK_DEFAULT_GROUP_BY['team-tasks'],
              sort: [{ id: 'updated_at' as const }],
              dueDate: undefined,
              startDate: undefined,
              // A blank view starts with the columns the device shows.
              columns: deviceColumns(),
            };
        applyTaskFacets('team-tasks', restored.facets);
        setState({
          layout: restored.layout,
          groupBy: restored.groupBy,
          sort: restored.sort,
          dueDate: restored.dueDate,
          startDate: restored.startDate,
          search: '',
        });
        setSavedViewColumns(restored.columns);
        setNewSavedView(true);
        const captured = savedViews?.capture();
        if (captured?.isOk())
          savedViewCreation?.begin(captured.value, name, changed, appearance);
        savedViewCreation?.internalNavigation(() =>
          navigateSavedView(undefined)
        );
      });
      afterStart?.();
    };
    runViewNavigation(start);
  };
  const discardNewSavedView = () => {
    savedViewCreation?.discard();
    setNewSavedView(false);
  };
  const leaveSavedView = () => {
    const leave = () =>
      batch(() => {
        savedViews?.reset();
        discardNewSavedView();
        applyTaskFacets('my-tasks', DEFAULT_TASK_FACET_SELECTION);
        setState('dueDate', undefined);
        setState('startDate', undefined);
        navigateSavedView(undefined);
      });
    runViewNavigation(leave);
  };
  if (savedView) {
    savedViews = createTaskSavedViewDraft({
      source: savedView,
      selectedId: () => tabSearch.savedView,
      viewerId: userId,
      creating: () => Boolean(newSavedView()),
      state: persistedState,
      columns: shownColumns,
      deviceColumns,
      facetContext,
      apply: ({
        facets,
        layout,
        groupBy,
        sort,
        dueDate,
        startDate,
        columns: viewColumns,
      }) =>
        batch(() => {
          applyTaskFacets('team-tasks', facets);
          setSavedViewColumns(viewColumns);
          setState('dueDate', dueDate);
          setState('startDate', startDate);
          setState('layout', layout);
          setState('groupBy', groupBy);
          setState(
            'sort',
            sort.map((item) => ({ ...item }))
          );
          setTabSearch(
            {
              layout,
              groupBy,
              sort: sort[0]?.id,
              sortReversed: sort[0]?.reversed ? 'true' : 'false',
              ...taskDateFilterSearch({ dueDate, startDate }),
            },
            { history: 'replace' }
          );
        }),
    });
  }
  if (savedViews && savedViewsList)
    savedViewCreation = createSavedViewCreation({
      kind: 'tasks',
      viewerId: userId,
      list: savedViewsList.items,
      capture: () => {
        const config = savedViews?.capture();
        return config?.isOk() ? config.value : undefined;
      },
      equal: deepEqual,
      confirmed: () => setNewSavedView(false),
    });
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const requestScope = createMemo(() => ({
    id: tabSearch.savedView,
    viewerId: userId(),
    taskId: routeParams.taskId,
    tab: state.tab,
    creating: newSavedView(),
    navigation: savedViewNavigation(),
  }));
  const savedViewScope = () => (disposed ? undefined : requestScope());
  let priorSavedView: string | undefined;
  let priorSavedViewViewer: string | undefined;
  createEffect(
    on(
      () => [tabSearch.savedView, userId(), newSavedView()] as const,
      ([id, viewer, creating]) => {
        const accountChanged =
          priorSavedViewViewer !== undefined && viewer !== priorSavedViewViewer;
        if (accountChanged) setNewSavedView(false);
        if (creating && !accountChanged) {
          if (creating !== id) return;
          setNewSavedView(false);
        }
        const changed =
          id !== priorSavedView || viewer !== priorSavedViewViewer;
        const wasSelected = Boolean(priorSavedView);
        priorSavedView = id;
        priorSavedViewViewer = viewer;
        if (changed) setState('search', '');
        if (accountChanged || (!id && wasSelected)) {
          applyTaskFacets(
            accountChanged ? 'my-tasks' : state.tab,
            DEFAULT_TASK_FACET_SELECTION
          );
          setState('dueDate', undefined);
          setState('startDate', undefined);
        }
      }
    )
  );
  createEffect(
    on(
      () => routeParams.taskId,
      (id, previous) => {
        if (id === previous || !state.savedViewActive) return;
        if (typeof newSavedView() !== 'string') savedViews?.reset();
        if (id === undefined && savedView)
          fireAndForget(savedView.refresh(), 'saved-views');
      }
    )
  );

  const source = withSplitPanelOwner(ownedSlot('data-source'), () =>
    (props.sourceFactory ?? useTasksDataSource)(state, {
      userId,
      tagSets,
      tagSetsReady,
      isGroupExpanded,
      facetContext,
      enabled: () => {
        const kind = savedViews?.view().kind;
        return kind !== 'loading' && kind !== 'unavailable';
      },
      board: () => state.layout === 'board',
      tree: () => state.layout === 'tree',
      isTaskCollapsed: (taskId, depth) =>
        isTaskTreeCollapsed(state, taskId, depth),
      calendar,
      wholeDayZone,
    })
  );
  type ActivationHandler = (
    activation: ListActivation<TasksDataSourceItem, TasksListActivationMetadata>
  ) => void;
  const activation = withSplitPanelOwner(ownedSlot('activation'), () => ({
    current: undefined as ActivationHandler | undefined,
  }));
  const list = withSplitPanelOwner(ownedSlot('controller'), () =>
    createListController<TasksDataSourceItem, TasksListActivationMetadata>({
      items: source.items,
      getKey: (row) => row.id,
      selection: {
        getKey: (row) => (row.kind === 'entity' ? row.entity.id : row.id),
      },
      // Continuation rows load on their own when scrolled into view.
      isNavigable: (row) =>
        row.kind === 'entity' || row.kind === 'group-header',
      isSelectable: (row) => row.kind === 'entity',
      onActivate: (value) => activation.current?.(value),
    })
  );
  const registerListActivationHandler = (handler: ActivationHandler) => {
    activation.current = handler;
    onCleanup(() => {
      if (activation.current === handler) activation.current = undefined;
    });
  };

  const selectedTask = createMemo<TaskDetailTarget | undefined>(() => {
    const taskId = routeParams.taskId;
    return typeof taskId === 'string' ? { id: taskId } : undefined;
  });
  const taskSelection = (taskId: string) => ({
    type: 'document' as const,
    id: taskId,
    fileType: 'md' as const,
    subType: { type: 'task' as const },
  });
  const opensInline = (options?: EntityDetailNavigationOptions) => {
    const event = options?.event;
    return (
      inlinePreviewLayout() &&
      !(event?.shiftKey || event?.metaKey || event?.ctrlKey || event?.altKey)
    );
  };
  const closeTask = (tab = state.tab, search = currentSearch()) => {
    if (props.onCloseTask) return props.onCloseTask();
    fireAndForget(
      navigate(
        {
          route: isProjectTab(tab) ? tasksProjectsRoute : tasksSplitRoute,
          params: {},
        },
        {
          search: {
            [searchNamespace]: search,
          },
        }
      ),
      'tasks-view'
    );
  };
  const notificationSource = useGlobalNotificationSource();
  const markTaskSeen = (id: string) => {
    const rows = source.boardRows?.() ?? source.items();
    const row = rows.find(
      (row) => row.kind === 'entity' && row.entity.id === id
    );
    if (row?.kind === 'entity')
      markRowNotificationsSeenOnOpen(row.entity, notificationSource);
  };
  const openTask = (
    task: TaskDetailTarget,
    options?: EntityDetailNavigationOptions & { keepActive?: boolean }
  ) => {
    if (props.onOpenTask) {
      const opened = props.onOpenTask(task, options);
      if (opened) markTaskSeen(task.id);
      return opened;
    }
    if (!opensInline(options)) return false;
    if (
      !selectPreview.canSelect(
        taskSelection(task.id),
        undefined,
        // A click or Enter hands the split already showing the task the
        // keyboard; a step that follows the keyboard keeps it here.
        options?.keepActive ? { keepActive: true } : { focus: true }
      )
    )
      return true;
    markTaskSeen(task.id);
    fireAndForget(
      navigate(
        { route: taskDetailRoute, params: { taskId: task.id } },
        {
          search: {
            [searchNamespace]: currentSearch(),
          },
        }
      ),
      'tasks-view'
    );
    return true;
  };

  createEffect(
    on(selectedTask, (task, previous) => {
      if (props.scopeKey || routeParams.projectId || timeView()) return;
      // Back and Forward leave focus in the view, as a keyboard step does.
      if (
        !selectPreview(task ? taskSelection(task.id) : undefined, undefined, {
          keepActive: true,
        })
      ) {
        if (previous) {
          fireAndForget(
            navigate(
              { route: taskDetailRoute, params: { taskId: previous.id } },
              {
                replace: true,
                search: {
                  [searchNamespace]: currentSearch(),
                },
              }
            ),
            'tasks-view'
          );
        } else {
          fireAndForget(
            navigate(
              {
                route: isProjectTab(state.tab)
                  ? tasksProjectsRoute
                  : tasksSplitRoute,
                params: {},
              },
              {
                replace: true,
                search: {
                  [searchNamespace]: currentSearch(),
                },
              }
            ),
            'tasks-view'
          );
        }
        return;
      }
      if (!task) return;
      const row = source
        .items()
        .find((item) => item.kind === 'entity' && item.entity.id === task.id);
      if (!row) return;
      list.focus.set(row.id, { reason: 'programmatic', force: true });
      list.selection.setAnchor(row.id);
    })
  );

  const setTabNow = (tab: TasksTab) => {
    const leavingSavedView = state.savedViewActive;
    if (leavingSavedView) {
      savedViews?.reset();
      discardNewSavedView();
      // Navigate without applying built-in filters to the selected saved draft.
      // Search updates commit asynchronously, so clear the ID in the destination.
      closeTask(
        tab,
        currentSearch({
          tab,
          savedView: undefined,
          groupBy: TASK_DEFAULT_GROUP_BY[tab],
          ...taskDateFilterSearch({}),
        })
      );
      return;
    }
    if (persistedState.tab === tab) {
      closeTask();
      return;
    }
    setState(
      produce((draft) => {
        draft.tab = tab;
        draft.groupBy = TASK_DEFAULT_GROUP_BY[tab];
        draft.facets = normalizeFacetSelection(DEFAULT_TASK_FACET_SELECTION);
        draft.dueDate = undefined;
        draft.startDate = undefined;
        draft.collapsedGroupIds = [];
      })
    );
    closeTask();
  };

  const setFacets = (facets: TasksViewState['facets']) => {
    closeTask();
    setState('facets', reconcile(normalizeFacetSelection(facets)));
  };
  // Written in place, without closing the open task: nothing the person did.
  useDropDeletedTags({
    selected: () => state.facets.tags ?? [],
    remove: (deleted) =>
      setState(
        'facets',
        reconcile(
          normalizeFacetSelection({
            ...state.facets,
            tags: (state.facets.tags ?? []).filter(
              (id) => !deleted.includes(id)
            ),
          })
        )
      ),
    enabled: () => !state.savedViewActive,
  });

  // Filters by a single tag without changing tabs. Used by the inline
  // "filter by tag" button on entity rows.
  const filterByTag = (optionId: string) => {
    closeTask();
    setState(
      'facets',
      reconcile(normalizeFacetSelection({ tags: [optionId] }))
    );
  };

  const filterByAssignee = (userId: string) => {
    closeTask();
    setState(
      'facets',
      reconcile(normalizeFacetSelection({ assignees: [userId] }))
    );
  };

  const filterByProject = (projectId: string) => {
    closeTask();
    setState(
      'facets',
      reconcile(normalizeFacetSelection({ project: [projectId] }))
    );
  };

  const isSidebarSectionOpen = (id: string) =>
    !state.collapsedSidebarSectionIds.includes(id);

  const setSidebarSectionOpen = (id: string, open: boolean) =>
    setState(
      'collapsedSidebarSectionIds',
      setSidebarSectionCollapsed(id, open)
    );

  return {
    scopeKey: props.scopeKey,
    savedViews,
    savedViewsList,
    savedViewSource: savedView,
    savedViewScope,
    savedViewCreation,
    registerProjectViewLeave: (run) => {
      projectViewLeave = run;
      return () => {
        if (projectViewLeave === run) projectViewLeave = (action) => action();
      };
    },
    discardNewSavedView,
    startSavedView,
    selectSavedView,
    selectCreatedSavedView,
    leaveSavedView,
    savedViewTeam: props.savedViewTeam,
    facetContext,
    get createTask() {
      return props.onCreateTask;
    },
    state,
    calendar,
    wholeDayZone,
    showTaskProject,
    showTaskAssignees: () => !props.hideTaskAssignees,
    showProjectFilter: () => !props.hideTaskProject,
    ganttEnabled,
    treeEnabled,
    columns,
    setState: setStateWithSearch,
    selectedTask,
    source,
    list,
    registerListActivationHandler,
    openTask,
    taskShownElsewhere: (taskId: string) =>
      selectPreview.shownElsewhere(taskSelection(taskId)),
    closeTask,
    setTab: (tab: TasksTab) => runViewNavigation(() => setTabNow(tab)),
    setFacets,
    filterByTag,
    filterByAssignee,
    filterByProject,
    setPrimarySort,
    isSidebarSectionOpen,
    setSidebarSectionOpen,
  };
});

export { useTasksView };

/**
 * Gives the view's task menus their Add subtask. An embedded host creates its
 * own tasks, so its subtasks stay in its scope (a project's join the
 * project). One that offers no task creation gets no subtasks either.
 */
function TasksSubtaskHost(props: ParentProps) {
  const tasksView = useTasksView();
  const layout = useSplitLayout();

  const addSubtask = (parentId: string) => {
    // In the tree layout the subtask shows under its parent once saved.
    setTaskTreeExpanded(tasksView.setState, parentId, true);

    if (tasksView.createTask) {
      tasksView.createTask({
        composerContext: subtaskComposerContext(parentId),
      });
      return;
    }

    openSubtaskComposer(layout, parentId);
  };

  const hostAddSubtask = () => {
    const createsTasks = !!tasksView.createTask || !tasksView.scopeKey;
    return createsTasks ? addSubtask : undefined;
  };

  return (
    <SubtaskHostContext.Provider value={hostAddSubtask}>
      {props.children}
    </SubtaskHostContext.Provider>
  );
}

/** The state of one Tasks view or embedded task list, for everything in it. */
export function TasksViewProvider(props: TasksViewProviderProps) {
  return (
    <TasksViewStateProvider {...props}>
      <TasksSubtaskHost>{props.children}</TasksSubtaskHost>
    </TasksViewStateProvider>
  );
}
