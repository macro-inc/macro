import type { GanttCreation } from '@app/components/gantt/create-gantt-creation';
import { Gantt } from '@app/components/gantt/gantt';
import type { GanttGroupMove } from '@app/components/gantt/gantt-group-drag';
import { ganttGroupPlacement } from '@app/components/gantt/gantt-group-placement';
import {
  ListFilterDropdown,
  type ListFilterGroup,
  ListGroupDropdown,
  ListSortDropdown,
  useViewControlHotkeys,
  ViewLayoutDropdown,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { MobileListLayout } from '@app/components/view-shell/MobileListLayout';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { t } from '@app/lib/i18n';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { compareDateDesc } from '@core/util/date';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildStartDateDefaultProperty } from '@entity/extractors-property/property-helpers';
import CalendarIcon from '@icon/system/regular/calendar.svg';
import { projectAgentWriteAllowed } from '@property/agent-assignee/agent-assignee';
import { confirmProjectAgent } from '@property/agent-assignee/confirm-project-agent';
import { countLiveProjectTasks } from '@property/agent-assignee/project-live-task-count';
import { PropertyValueIcon } from '@property/component/propertyValue';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import { TagDot } from '@property/tags/TagDot';
import { getEntityValues } from '@property/utils';
import { agentDisplayName } from '@queries/bots/profiles';
import { Button, ButtonGroup, Dropdown, Input } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  getOwner,
  type JSX,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import { ProjectCollectionControls } from '../components/project-collection-controls';
import { ProjectRowsSkeleton } from '../components/project-skeletons';
import { ProjectsEmptyState } from '../components/projects-empty-state';
import { useProjectSavedViews } from '../context/project-saved-views-context';
import {
  type ProjectRow as ProjectRowData,
  useProjectsContext,
} from '../context/projects-context';
import { canEditProject } from '../core/project';
import type { ProjectComposerDraft } from '../primitives/create-project';
import type {
  createProjectCollection,
  ProjectListActivation,
  ProjectListEntity,
} from '../primitives/project-collection';
import { createProjectGanttRows } from '../primitives/project-gantt-rows';
import {
  projectGroupMoveValue,
  projectGroupPropertyId,
} from '../queries/project-group-move';
import {
  projectTimelineDates,
  projectTimelineRescheduledEnds,
  projectTimelineTimed,
  projectTimelineWholeDayEnd,
} from '../queries/project-timeline';
import { createProjectRowMenus } from './project-row-menus';
import {
  ProjectSavedViewActions,
  ProjectSavedViewStatus,
} from './project-saved-views';
import {
  PROJECT_GROUP_OPTIONS,
  PROJECT_SORT_OPTIONS,
  type ProjectFilterGroup,
  ProjectsFilterDrawer,
} from './projects-filter-drawer';
import { ProjectsGantt } from './projects-gantt';
import { ProjectsList } from './projects-list';

type FilterGroup = ProjectFilterGroup;

export function ProjectsCollection(props: {
  onOpen(id: string, metadata?: ProjectListActivation): void;
  createAssigneeName: (id: Accessor<string>) => Accessor<string>;
  onCreate(draft?: ProjectComposerDraft): void;
  createAction?: JSX.Element;
  scopeId: string;
  isActive: Accessor<boolean>;
  collection: ReturnType<typeof createProjectCollection>;
  title?: string;
  mobileNavigation?: JSX.Element;
  ganttEnabled: boolean;
  /** Whether the layout has room to open a project beside the list. */
  canOpenInNewSplit: Accessor<boolean>;
  onCopyLink(id: string): Promise<unknown>;
  onCopyId(id: string): Promise<unknown>;
  onChangeIcon?(project: ProjectRowData['project']): void;
  /** Omit where the host cannot show the project's Share menu. */
  onShare?(id: string): void;
}) {
  const context = useProjectsContext();
  const collection = props.collection;
  const commands = context.createCommands();
  const definitions = context.createPropertyDefinitionsSource();
  const savedViews = useProjectSavedViews();
  const title = () => {
    const view = savedViews?.draft.view();
    if (view?.kind === 'saved') return view.record.name;
    if (view?.kind === 'new') return 'New view';
    return props.title ?? 'Projects';
  };
  const ready = () => {
    const view = savedViews?.draft.view();
    if (view?.kind === 'loading' || view?.kind === 'unavailable') return false;
    return view?.kind !== 'saved' || view.issues.length === 0;
  };
  let grid: HTMLDivElement | undefined;
  let timeline: HTMLDivElement | undefined;
  let focusSearch: (() => void) | undefined;
  const [openMenu, setOpenMenu] = createSignal<'filters' | 'sort'>();
  const isGantt = () =>
    props.ganttEnabled && !isTouchDevice() && collection.layout() === 'gantt';
  const definition = (id: string) =>
    definitions
      .properties()
      .find((property) => property.propertyDefinitionId === id);
  const statusOptionId = (entity: ProjectListEntity) => {
    const status = entity.properties.find(
      (property) => property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
    );
    return status?.valueType === 'SELECT_STRING'
      ? status.value?.[0]
      : undefined;
  };
  // One set of groups, so selecting a tag doesn't remount the menu rows and
  // drop their focus; each tag's `disabled` follows the selection itself.
  const filters = createMemo((): ListFilterGroup<FilterGroup, string>[] => [
    ...(['status', 'priority'] as const).map((id) => ({
      id,
      label: id === 'status' ? 'Status' : 'Priority',
      selectionMode: 'single' as const,
      options:
        definition(
          id === 'status'
            ? SYSTEM_PROPERTY_IDS.STATUS
            : SYSTEM_PROPERTY_IDS.PRIORITY
        )?.options?.flatMap((option) =>
          option.value.type === 'string'
            ? [
                {
                  id: option.id,
                  label: option.value.value,
                  icon: () => (
                    <PropertyValueIcon optionId={option.id} class="size-3.5" />
                  ),
                },
              ]
            : []
        ) ?? [],
    })),
    {
      id: 'assignee',
      label: 'Assignee',
      selectionMode: 'single',
      options: [{ id: 'me', label: 'Assigned to me' }],
    },
    ...(collection.tagCatalog.options().length
      ? [
          {
            id: 'tag' as const,
            label: t('viewMenus.tags'),
            selectionMode: 'multiple' as const,
            searchPlaceholder: t('viewMenus.filterByTag'),
            options: collection.tagCatalog.options().map((tag) => ({
              id: tag.id,
              label: tag.label,
              icon: () => <TagDot color={tag.color} />,
              get disabled() {
                return !collection.canSelectTag(tag.id);
              },
            })),
          },
        ]
      : []),
  ]);
  const clearFilters = () => {
    collection.setStatus('');
    collection.setPriority('');
    collection.setMine(false);
    collection.setTags([]);
    collection.setDueAfter('');
    collection.setDueBefore('');
  };
  const activeCount = () =>
    Number(Boolean(collection.status())) +
    Number(Boolean(collection.priority())) +
    Number(collection.mine()) +
    Number(collection.tags().length > 0) +
    Number(Boolean(collection.dueAfter() || collection.dueBefore()));
  const filtered = () =>
    collection.scope() !== 'all' ||
    Boolean(collection.search().trim() || activeCount());
  // The timeline takes the grid's place, so focus follows the layout shown.
  const focusList = () => {
    if (isGantt())
      timeline?.querySelector<HTMLElement>('[tabindex="0"]')?.focus();
    else grid?.focus();
  };
  const ganttMenus = createProjectRowMenus({
    host: props,
    list: collection.list,
    commands,
    definition,
    focusList,
  });
  const groupProperty = () => {
    const id = projectGroupPropertyId(collection.groupBy());
    return id ? definition(id) : undefined;
  };
  const groupMoveScope = () =>
    JSON.stringify([
      props.scopeId,
      context.userId(),
      collection.groupBy(),
      collection.search(),
      collection.status(),
      collection.priority(),
      collection.mine(),
      collection.tags(),
      collection.dueBefore(),
      collection.dueAfter(),
    ]);
  const ganttRows = createProjectGanttRows({
    grouping: collection.groupBy,
    groups: collection.groups,
    items: collection.items,
    property: groupProperty,
    scope: groupMoveScope,
    isExpanded: collection.disclosure.isExpanded,
  });
  const canDragProject = (id: string) => {
    const state = collection.state();
    const project =
      state.kind === 'ready'
        ? state.rows.find((row) => row.project.id === id)?.project
        : undefined;
    const property = groupProperty();
    return (
      !!project &&
      canEditProject(project) &&
      !!property &&
      !property.isMetadata &&
      !commands.pending() &&
      property.valueType ===
        (collection.groupBy() === 'assignee' ? 'ENTITY' : 'SELECT_STRING')
    );
  };
  const resolveGroupMove = (move: GanttGroupMove) => {
    const current = collection.state();
    const entity =
      current.kind === 'ready'
        ? current.rows.find((row) => row.project.id === move.id)
        : undefined;
    const property = groupProperty();
    if (!entity || !property || !canDragProject(move.id)) return;
    if (!ganttRows.groups().some((group) => group.id === move.toGroup)) return;
    if (
      collection.groupBy() !== 'assignee' &&
      move.toGroup &&
      !property.options?.some((option) => option.id === move.toGroup)
    )
      return;
    if (!move.toGroup && property.isRequired) return;
    const apiValues = projectGroupMoveValue(
      entity.properties,
      collection.groupBy(),
      move
    );
    return apiValues ? { property, apiValues } : undefined;
  };
  const startDatesEnabled = () => context.startDatesEnabled?.() ?? false;
  const projectRow = (id: string) => {
    const state = collection.state();
    return state.kind === 'ready'
      ? state.rows.find((row) => row.project.id === id)
      : undefined;
  };
  const canRescheduleProject = (id: string) => {
    const row = projectRow(id);
    return (
      !!row &&
      canEditProject(row.project) &&
      !commands.pending() &&
      projectTimelineDates(row, true).end != null
    );
  };
  /** Saves the dates a timeline bar was dropped at, the ends that moved only. */
  const rescheduleProject = async (id: string, range: GanttCreation) => {
    const row = projectRow(id);
    const due = row?.properties.find(
      (property) =>
        property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DUE_DATE
    );
    if (!row || !due || !canRescheduleProject(id))
      throw new Error('Project is no longer editable');
    const start =
      row.properties.find(
        (property) =>
          property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.START_DATE
      ) ?? buildStartDateDefaultProperty();
    if (projectTimelineDates(row, true).start == null)
      throw new Error('Project has no start to move');
    const ends = projectTimelineRescheduledEnds(row, range);
    if (!ends.length) return;
    await commands.saveProperties(
      ends.map(({ field, value, hasTime }) => ({
        id,
        property: field === 'due' ? due : start,
        value: {
          valueType: 'DATE' as const,
          value,
          ...(hasTime ? { hasTime: true } : {}),
        },
      }))
    );
  };
  // A project dropped on an agent's group asks first when tasks are already
  // in it, as its Assignees menu does; declining leaves it where it was.
  const dialogOwner = getOwner();
  const moveProjectGroup = async (move: GanttGroupMove) => {
    const update = resolveGroupMove(move);
    if (!update)
      throw new Error('Project or destination is no longer editable');
    const row = projectRow(move.id);
    if (row && update.apiValues.valueType === 'ENTITY') {
      const projectName = row.project.name;
      const allowed = await projectAgentWriteAllowed(
        {
          before: row.properties.flatMap((property) =>
            property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES
              ? getEntityValues(property)
              : []
          ),
          after: update.apiValues.refs ?? [],
        },
        {
          liveTaskCount: () => countLiveProjectTasks(move.id),
          confirm: async (agentId, taskCount) =>
            confirmProjectAgent(
              {
                agentName: await agentDisplayName(agentId),
                projectName,
                taskCount,
              },
              dialogOwner
            ),
        }
      );
      if (!allowed) return;
    }
    await commands.saveProperty(move.id, update.property, update.apiValues);
  };
  const createOnTimeline = (date: Date) => {
    const property = definition(SYSTEM_PROPERTY_IDS.DUE_DATE);
    if (!property || property.valueType !== 'DATE') return;
    props.onCreate({
      name: '',
      description: '',
      shareWithTeam: true,
      properties: [{ property, value: { valueType: 'DATE', value: date } }],
    });
  };
  useViewControlHotkeys({
    scopeId: props.scopeId,
    enabled: props.isActive,
    search: {
      description: 'Search projects',
      run: () => {
        focusSearch?.();
        return true;
      },
    },
    filter: {
      description: 'Filter projects',
      run: () => {
        setOpenMenu('filters');
        return true;
      },
    },
    sort: {
      description: 'Sort projects',
      run: () => {
        setOpenMenu('sort');
        return true;
      },
    },
  });
  const layoutControl = () => (
    <Show when={!isTouchDevice()}>
      <ViewLayoutDropdown
        grouped
        size="icon-md"
        label="Project layout"
        layouts={props.ganttEnabled ? ['list', 'gantt'] : ['list']}
        value={isGantt() ? 'gantt' : 'list'}
        onChange={(layout) => {
          if (layout !== 'board') collection.setLayout(layout);
        }}
      />
    </Show>
  );
  const sortControl = () => (
    <ListSortDropdown
      grouped
      size="icon-md"
      label="Sort projects"
      value={collection.sort()}
      options={[...PROJECT_SORT_OPTIONS]}
      onChange={collection.setSort}
      open={openMenu() === 'sort'}
      onOpenChange={(open) => setOpenMenu(open ? 'sort' : undefined)}
    />
  );
  const groupControl = () => (
    <ListGroupDropdown
      grouped
      size="icon-md"
      label="Group projects"
      value={collection.groupBy()}
      options={[...PROJECT_GROUP_OPTIONS]}
      onChange={collection.setGroupBy}
    />
  );
  const isFilterSelected = (group: FilterGroup, id: string) =>
    match(group)
      .with('assignee', () => collection.mine())
      .with('tag', () => collection.tagIds().includes(id))
      .with('status', () => collection.status() === id)
      .with('priority', () => collection.priority() === id)
      .exhaustive();
  const selectFilter = (group: FilterGroup, id: string, selected: boolean) =>
    match(group)
      .with('assignee', () => collection.setMine(selected))
      .with('tag', () => collection.selectTag(id, selected))
      .with('status', () => collection.setStatus(selected ? id : ''))
      .with('priority', () => collection.setPriority(selected ? id : ''))
      .exhaustive();
  const filterControl = () => (
    <ListFilterDropdown
      grouped
      size={activeCount() ? 'md' : 'icon-md'}
      label="Filter projects"
      activeCount={activeCount()}
      groups={filters()}
      open={openMenu() === 'filters'}
      onOpenChange={(open) => setOpenMenu(open ? 'filters' : undefined)}
      isSelected={isFilterSelected}
      onSelectionChange={selectFilter}
      onClear={clearFilters}
    />
  );
  const dueDateControl = () => (
    <Dropdown>
      <Dropdown.Trigger
        as={ButtonGroup.Button}
        aria-label="Filter due date"
        tooltip="Filter due date"
        variant="ghost"
        size="icon-md"
      >
        <CalendarIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
      </Dropdown.Trigger>
      <Dropdown.Content>
        <div class="flex flex-col gap-3 p-2">
          <label class="flex flex-col gap-1 text-xs">
            From
            <Input
              type="date"
              value={collection.dueAfter()}
              onInput={(event) =>
                collection.setDueAfter(event.currentTarget.value)
              }
            />
          </label>
          <label class="flex flex-col gap-1 text-xs">
            Through
            <Input
              type="date"
              value={collection.dueBefore()}
              onInput={(event) =>
                collection.setDueBefore(event.currentTarget.value)
              }
            />
          </label>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              collection.setDueAfter('');
              collection.setDueBefore('');
            }}
          >
            Clear dates
          </Button>
        </div>
      </Dropdown.Content>
    </Dropdown>
  );
  return (
    <MobileListLayout
      header={
        <ProjectCollectionControls
          navigation={props.mobileNavigation}
          search={
            <ListHeaderSearch
              wide
              label="Search projects"
              value={collection.search()}
              onValueChange={collection.setSearch}
              focusResults={focusList}
              registerFocus={(focus) => {
                focusSearch = focus;
              }}
            />
          }
          filters={
            <ProjectsFilterDrawer
              collection={collection}
              groups={filters()}
              activeCount={activeCount()}
              isSelected={isFilterSelected}
              onSelectionChange={selectFilter}
              onClear={clearFilters}
            />
          }
          actions={<ProjectSavedViewActions />}
        />
      }
    >
      <Show when={!isTouchDevice()}>
        <ListHeader
          title={<ViewSidebar.Title caret={false}>{title()}</ViewSidebar.Title>}
        >
          <ProjectSavedViewActions />
          <HeaderActionGroup label="Project view options" size="md">
            {layoutControl()}
            {sortControl()}
            {groupControl()}
          </HeaderActionGroup>
          {props.createAction ?? (
            <ViewCreateButton
              aria-label="New project"
              onClick={() => props.onCreate()}
            />
          )}
          <ListHeaderSearch
            label="Search projects"
            value={collection.search()}
            onValueChange={collection.setSearch}
            focusResults={focusList}
            registerFocus={(focus) => {
              focusSearch = focus;
            }}
          />
          <HeaderActionGroup label="Project filters" size="md">
            {filterControl()}
            {dueDateControl()}
          </HeaderActionGroup>
        </ListHeader>
      </Show>
      <ViewShell.Content>
        <ProjectSavedViewStatus />
        <Show
          when={ready()}
          fallback={
            <Show when={savedViews?.draft.view().kind === 'loading'}>
              <ProjectRowsSkeleton label="Loading view" />
            </Show>
          }
        >
          <Show
            when={isGantt()}
            fallback={
              <ProjectsList
                collection={collection}
                commands={commands}
                definitions={definitions.properties}
                scopeId={props.scopeId}
                isActive={props.isActive}
                canOpenInNewSplit={props.canOpenInNewSplit}
                onOpen={props.onOpen}
                onCopyLink={props.onCopyLink}
                onCopyId={props.onCopyId}
                onChangeIcon={props.onChangeIcon}
                onShare={props.onShare}
                ref={(element) => {
                  grid = element;
                }}
                loadingContent={<ProjectRowsSkeleton />}
                errorContent={
                  <div
                    role="alert"
                    class="grid flex-1 place-items-center gap-3 text-sm text-ink-muted"
                  >
                    <span>Projects couldn’t be loaded.</span>
                    <Button
                      variant="ghost"
                      onClick={() =>
                        fireAndForget(collection.refresh(), 'projects')
                      }
                    >
                      Try again
                    </Button>
                  </div>
                }
                emptyContent={
                  <ProjectsEmptyState
                    filtered={filtered()}
                    onCreate={() => props.onCreate()}
                    onClearFilters={
                      activeCount() || collection.search().trim()
                        ? () => {
                            clearFilters();
                            collection.setSearch('');
                          }
                        : undefined
                    }
                  />
                }
              />
            }
          >
            <ProjectsGantt
              collection={collection}
              startDates={startDatesEnabled()}
              items={ganttRows.items}
              groupMoves={{
                scope: groupMoveScope(),
                canDrag: canDragProject,
                canDrop: (move) => !!resolveGroupMove(move),
                getPlacement: (move) =>
                  ganttGroupPlacement({
                    items: ganttRows.items(),
                    move,
                    getEntity: (row) =>
                      row.kind === 'entity' ? row.entity : undefined,
                    getGroup: (row) =>
                      row.kind === 'section-header' ? undefined : row.groupId,
                    compare: (left, right) => {
                      const key =
                        collection.sort() === 'created'
                          ? 'createdAt'
                          : 'updatedAt';
                      return compareDateDesc(
                        left.project[key],
                        right.project[key]
                      );
                    },
                  }),
                onMove: moveProjectGroup,
              }}
              onOpen={props.onOpen}
              createAssigneeName={props.createAssigneeName}
              onCreate={
                definition(SYSTEM_PROPERTY_IDS.DUE_DATE)?.valueType === 'DATE'
                  ? (dates) => createOnTimeline(dates.end)
                  : undefined
              }
              ref={(element) => {
                timeline = element;
              }}
              renderEntity={(entity, label) => (
                <ganttMenus.Menu entity={entity()}>
                  <Gantt.Row>
                    {label}
                    <Gantt.Bar
                      {...projectTimelineDates(entity(), startDatesEnabled())}
                      timed={
                        startDatesEnabled() && projectTimelineTimed(entity())
                      }
                      wholeDay={
                        startDatesEnabled()
                          ? projectTimelineWholeDayEnd(entity())
                          : undefined
                      }
                      regroup={startDatesEnabled()}
                      onReschedule={
                        startDatesEnabled() && canRescheduleProject(entity().id)
                          ? (range) => rescheduleProject(entity().id, range)
                          : undefined
                      }
                      title={entity().project.name}
                      deadlineWarning={
                        statusOptionId(entity()) !==
                          PROPERTY_OPTION_IDS.STATUS.COMPLETED &&
                        statusOptionId(entity()) !==
                          PROPERTY_OPTION_IDS.STATUS.CANCELED
                      }
                      onClick={(event) =>
                        props.onOpen(entity().id, {
                          event,
                          newSplit:
                            event.shiftKey ||
                            event.ctrlKey ||
                            event.metaKey ||
                            event.altKey,
                        })
                      }
                    >
                      <PropertyValueIcon
                        optionId={statusOptionId(entity()) ?? ''}
                        class="size-3.5 shrink-0"
                      />
                      <Gantt.BarTitle>{entity().project.name}</Gantt.BarTitle>
                    </Gantt.Bar>
                  </Gantt.Row>
                </ganttMenus.Menu>
              )}
            />
          </Show>
        </Show>
        <ganttMenus.Dialogs />
      </ViewShell.Content>
    </MobileListLayout>
  );
}
