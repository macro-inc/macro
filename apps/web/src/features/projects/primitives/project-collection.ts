import { createDisclosureState } from '@app/components/list/create-disclosure-state';
import { createListController } from '@app/components/list/create-list-controller';
import {
  buildFlatSoupRows,
  buildGroupedSoupRows,
  createSoupLoadMoreRow,
  isSoupRowVisible,
} from '@app/features/soup/collection/rows';
import {
  deduplicateItems,
  groupSoupEntities,
} from '@app/features/soup/collection/transforms';
import type { SoupRow } from '@app/features/soup/collection/types';
import { t } from '@app/lib/i18n';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { ProjectRow, ProjectsContext } from '../context/projects-context';
import {
  DEFAULT_PROJECT_SETTINGS,
  MAX_PROJECT_TAG_FILTERS,
  MAX_PROJECT_TAG_SETS,
  type ProjectCollectionSettings,
  type ProjectFilters,
  type ProjectListGroupBy,
  type ProjectScope,
  type ProjectTagFilter,
  projectTagSetCount,
} from '../core/project';

export type { ProjectListGroupBy } from '../core/project';

export type ProjectListEntity = ProjectRow & {
  id: string;
  type: 'initiative';
  /** The user or tag group this copy of a fanned-out row is listed under. */
  assigneeGroup?: string;
  tagGroup?: string;
};

/** The viewer's tags, as the list needs them to filter and group by tag. */
export type ProjectTagCatalog = {
  /** The tag definition that owns an option, when the viewer can see it. */
  definitionId(optionId: string): string | undefined;
  label(optionId: string): string | undefined;
  /** Every tag the viewer can filter by, in their tag sets' order. */
  options: Accessor<readonly ProjectTagOption[]>;
  /** False until the viewer's tags first load. */
  ready: Accessor<boolean>;
};

export type ProjectTagOption = { id: string; label: string; color?: string };

const NO_TAGS: ProjectTagCatalog = {
  options: () => [],
  definitionId: () => undefined,
  label: () => undefined,
  ready: () => true,
};
export type ProjectListItem = SoupRow<ProjectListEntity>;
export type ProjectListActivation = { event?: MouseEvent; newSplit?: boolean };

export type ProjectCollectionSnapshot = {
  layout?: 'list' | 'gantt';
  search: string;
  status: string;
  priority: string;
  dueBefore: string;
  dueAfter: string;
  mine: boolean;
  tags?: readonly ProjectTagFilter[];
  sort: NonNullable<ProjectFilters['sort']>;
  groupBy: ProjectListGroupBy;
  scrollOffset: number;
  collapsedGroupIds: string[];
  focusKey?: string;
};

export type ProjectsViewState =
  | { kind: 'loading' }
  | { kind: 'error'; error: Error }
  | { kind: 'ready'; rows: readonly ProjectRow[]; backgroundError?: Error };

function restoredSettings(
  initial: ProjectCollectionSnapshot | undefined
): ProjectCollectionSettings {
  if (!initial) return { ...DEFAULT_PROJECT_SETTINGS, tags: [] };
  return {
    layout: initial.layout ?? 'list',
    status: initial.status,
    priority: initial.priority,
    dueBefore: initial.dueBefore,
    dueAfter: initial.dueAfter,
    mine: initial.mine,
    tags: (initial.tags ?? []).map((tag) => ({ ...tag })),
    sort: initial.sort,
    groupBy: initial.groupBy,
  };
}

export function createProjectCollection(capabilities: {
  createSource: ProjectsContext['createCollectionSource'];
  userId: Accessor<string | undefined>;
  scope?: Accessor<ProjectScope>;
  enabled?: Accessor<boolean>;
  tags?: ProjectTagCatalog;
  onOpen?: (id: string, metadata?: ProjectListActivation) => void;
  initialState?: ProjectCollectionSnapshot;
  captureState?: (read: Accessor<ProjectCollectionSnapshot>) => void;
  search?: { value: Accessor<string>; onChange: (value: string) => void };
  settings?: {
    value: Accessor<ProjectCollectionSettings>;
    update: (patch: Partial<ProjectCollectionSettings>) => void;
  };
}) {
  const initial = capabilities.initialState;
  const [localSettings, setLocalSettings] =
    createStore<ProjectCollectionSettings>(restoredSettings(initial));
  const settings = capabilities.settings?.value ?? (() => localSettings);
  const updateSettings = capabilities.settings?.update ?? setLocalSettings;
  const layout = () => settings().layout;
  const setLayout = (layout: ProjectCollectionSettings['layout']) => {
    updateSettings({ layout });
    return layout;
  };
  const [localSearch, setLocalSearch] = createSignal(initial?.search ?? '');
  const search = capabilities.search?.value ?? localSearch;
  const setSearch = capabilities.search?.onChange ?? setLocalSearch;
  const query = debouncedDependent(search, 150);
  const status = () => settings().status;
  const setStatus = (status: string) => updateSettings({ status });
  const priority = () => settings().priority;
  const setPriority = (priority: string) => updateSettings({ priority });
  const dueBefore = () => settings().dueBefore;
  const setDueBefore = (dueBefore: string) => updateSettings({ dueBefore });
  const dueAfter = () => settings().dueAfter;
  const setDueAfter = (dueAfter: string) => updateSettings({ dueAfter });
  const mine = () => settings().mine;
  const setMine = (mine: boolean) => updateSettings({ mine });
  const catalog = capabilities.tags ?? NO_TAGS;
  const tags = () => settings().tags;
  const setTags = (tags: readonly ProjectTagFilter[]) =>
    updateSettings({ tags: tags.map((tag) => ({ ...tag })) });
  /** Selected option ids, for menus that pick tags by option. */
  const tagIds = () => tags().map((tag) => tag.optionId);
  /** The filter with this tag added, unless it can't take one more. */
  const tagsWith = (optionId: string) => {
    const rest = tags().filter((tag) => tag.optionId !== optionId);
    const propertyDefinitionId = catalog.definitionId(optionId);
    if (!propertyDefinitionId) return undefined;
    const next = [...rest, { propertyDefinitionId, optionId }];
    // Saved views and entry state keep no more than these.
    if (next.length > MAX_PROJECT_TAG_FILTERS) return undefined;
    if (projectTagSetCount(next) > MAX_PROJECT_TAG_SETS) return undefined;
    return next;
  };
  /** Whether a menu may offer this tag: selected, or room for one more. */
  const canSelectTag = (optionId: string) =>
    tagIds().includes(optionId) || tagsWith(optionId) !== undefined;
  /** Selects a tag the viewer can see, or clears any selected one. */
  const selectTag = (optionId: string, selected: boolean) => {
    if (!selected)
      return setTags(tags().filter((tag) => tag.optionId !== optionId));
    const next = tagsWith(optionId);
    if (next) setTags(next);
  };
  const sort = () => settings().sort;
  const setSort = (sort: ProjectCollectionSettings['sort']) =>
    updateSettings({ sort });
  const groupBy = () => settings().groupBy;
  const setGroupBy = (groupBy: ProjectListGroupBy) =>
    updateSettings({ groupBy });
  const [scrollOffset, setScrollOffset] = createSignal(
    initial?.scrollOffset ?? 0
  );
  const disclosure = createDisclosureState({
    defaultExpanded: true,
    initialToggledKeys: initial?.collapsedGroupIds,
  });
  const scope = capabilities.scope ?? (() => 'all');
  const source = capabilities.createSource(
    () => ({
      query: query().trim() || undefined,
      status: status() || undefined,
      priority: priority() || undefined,
      dueBefore: dueBefore()
        ? new Date(`${dueBefore()}T23:59:59.999`).toISOString()
        : undefined,
      dueAfter: dueAfter()
        ? new Date(`${dueAfter()}T00:00:00`).toISOString()
        : undefined,
      assignee:
        scope() === 'assigned-to-me' || mine()
          ? capabilities.userId()
          : undefined,
      owner: scope() === 'created-by-me' ? capabilities.userId() : undefined,
      tags: tags(),
      sort: sort(),
      descending: true,
    }),
    () => {
      if (capabilities.enabled && !capabilities.enabled()) return false;
      return scope() === 'all' || Boolean(capabilities.userId());
    }
  );
  const state = createMemo((): ProjectsViewState => {
    const rows = source.rows();
    if (rows === undefined) {
      const error = source.error();
      if (error) return { kind: 'error', error };
      return { kind: 'loading' };
    }
    // Tag sections need the tags' names; without them every project would
    // first land under No tag and then move.
    if (groupBy() === 'tag' && !catalog.ready()) return { kind: 'loading' };
    return {
      kind: 'ready',
      rows,
      backgroundError: source.error(),
    };
  });
  const entities = (): ProjectListEntity[] => {
    const current = state();
    return current.kind === 'ready'
      ? deduplicateItems([...current.rows], {
          getKey: (row) => row.project.id,
          resolveConflict: (_, latest) => latest,
        }).map((row) => ({
          ...row,
          id: row.project.id,
          type: 'initiative',
        }))
      : [];
  };
  const groupProperty = (row: ProjectRow) =>
    row.properties.find(
      (property) =>
        property.propertyDefinitionId ===
        (groupBy() === 'priority'
          ? SYSTEM_PROPERTY_IDS.PRIORITY
          : groupBy() === 'assignee'
            ? SYSTEM_PROPERTY_IDS.ASSIGNEES
            : SYSTEM_PROPERTY_IDS.STATUS)
    );
  const tagGroups = (row: ProjectRow) => [
    ...new Set(
      (row.tagProperties ?? []).flatMap((property) =>
        property.value?.type === 'SelectOption'
          ? property.value.value.filter((id) => catalog.label(id) !== undefined)
          : []
      )
    ),
  ];
  const fanOut = (): ProjectListEntity[] => {
    if (groupBy() === 'tag')
      return entities().flatMap((row) => {
        const ids = tagGroups(row);
        return (ids.length ? ids : ['']).map((tagGroup) => ({
          ...row,
          tagGroup,
        }));
      });
    if (groupBy() !== 'assignee') return entities();
    return entities().flatMap((row) => {
      const property = groupProperty(row);
      const ids =
        property?.valueType === 'ENTITY'
          ? (property.value
              ?.filter((ref) => ref.entity_type === 'USER')
              .map((ref) => ref.entity_id) ?? [])
          : [];
      return (ids.length ? [...new Set(ids)] : ['']).map((assigneeGroup) => ({
        ...row,
        assigneeGroup,
      }));
    });
  };
  const groups = createMemo(() =>
    groupSoupEntities(fanOut(), {
      getGroupId: (row) => {
        if (groupBy() === 'tag') return row.tagGroup ?? '';
        const property = groupProperty(row);
        if (property?.valueType === 'SELECT_STRING')
          return property.value?.[0] ?? '';
        if (groupBy() === 'assignee') return row.assigneeGroup ?? '';
        return '';
      },
      getGroupLabel: (id, row) => {
        if (groupBy() === 'tag')
          return id ? (catalog.label(id) ?? id) : t('viewMenus.noTag');
        if (!id)
          return groupBy() === 'assignee' ? 'Unassigned' : `No ${groupBy()}`;
        const option = groupProperty(row)?.options?.find(
          (option) => option.id === id
        );
        return option?.value.type === 'string' ? option.value.value : id;
      },
      // Tags read alphabetically, with untagged projects last.
      compareGroups:
        groupBy() === 'tag'
          ? (left, right) => {
              if (!left.id || !right.id)
                return Number(!left.id) - Number(!right.id);
              return left.label.localeCompare(right.label);
            }
          : undefined,
    })
  );
  const items = createMemo<ProjectListItem[]>(() => {
    const rows =
      groupBy() === 'none'
        ? buildFlatSoupRows(entities())
        : buildGroupedSoupRows(groups());
    const visible = rows.filter((row) =>
      isSoupRowVisible(row, disclosure.isExpanded)
    );
    if (source.hasMore())
      visible.push(
        createSoupLoadMoreRow({
          scopeId: 'initiatives',
          label: 'Load more projects',
          isLoading: source.loadingMore(),
        })
      );
    return visible;
  });
  const list = createListController<ProjectListItem, ProjectListActivation>({
    items,
    initialFocusKey: initial?.focusKey,
    getKey: (row) => row.id,
    selection: {
      getKey: (row) => (row.kind === 'entity' ? row.entity.id : row.id),
    },
    isNavigable: (row) => row.kind !== 'section-header',
    isSelectable: (row) => row.kind === 'entity',
    onActivate: ({ item, metadata }) => {
      if (item.kind === 'group-header') disclosure.toggle(item.groupId);
      else if (item.kind === 'load-more')
        fireAndForget(source.loadMore(), 'projects');
      else if (item.kind === 'entity')
        capabilities.onOpen?.(item.entity.id, metadata);
    },
  });
  capabilities.captureState?.(() => ({
    layout: layout(),
    search: search(),
    status: status(),
    priority: priority(),
    dueBefore: dueBefore(),
    dueAfter: dueAfter(),
    mine: mine(),
    tags: tags(),
    sort: sort(),
    groupBy: groupBy(),
    scrollOffset: scrollOffset(),
    collapsedGroupIds: [...disclosure.toggledKeys()],
    focusKey: list.focus.key(),
  }));
  return {
    scope,
    settings,
    updateSettings,
    layout,
    setLayout: (value: 'list' | 'gantt') => setLayout(value),
    state,
    search,
    setSearch,
    status,
    setStatus,
    priority,
    setPriority,
    dueBefore,
    setDueBefore,
    dueAfter,
    setDueAfter,
    mine,
    setMine,
    tags,
    setTags,
    tagIds,
    selectTag,
    canSelectTag,
    tagCatalog: catalog,
    sort,
    setSort,
    groupBy,
    setGroupBy,
    groups,
    items,
    list,
    disclosure,
    scrollOffset,
    setScrollOffset,
    refresh: source.refresh,
    hasMore: source.hasMore,
    loadMore: source.loadMore,
    loadingMore: source.loadingMore,
  };
}
