import { ListFilterDropdown } from '@app/components/view-shell';
import {
  type ConsolidatedFilter,
  ConsolidatedFilterChip,
  type FilterValue,
} from '@app/features/next-soup/soup-view/filters-bar/consolidated-filter-chip';
import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button, Tabs } from '@ui';
import { createMemo, For, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import type { DriveShareScope } from '../../core/drive-share-provenance';
import {
  type DriveFilterGroupId,
  driveModifiedFilterOptions,
  driveTypeFilterOptions,
  useDriveFilters,
} from '../../filters/use-drive-filters';
import { createDriveAskAi } from '../../primitives/drive-ask-ai';
import { folderToProjectEntity } from '../shared/use-drive-display-items';

type DriveFilters = ReturnType<typeof useDriveFilters>;

/**
 * The Soup filter bar's chip for one active Drive filter group. Each chip is
 * built once per group, with every field read through accessors or getters,
 * so a selection or a language change updates it in place and never closes
 * its open menu. Call it under an owner: its option lists are memos.
 */
function driveFilterChip(
  filters: DriveFilters,
  group: DriveFilterGroupId
): ConsolidatedFilter {
  const toggle = (id: string) =>
    filters.setSelected(group, id, !filters.isSelected(group, id));
  const base = {
    key: `drive-${group}`,
    onRemoveAll: () => filters.clearGroup(group),
    isValueActive: (id: string) => filters.isSelected(group, id),
  };

  return match(group)
    .with('tags', () => {
      const options = () => filters.tagGroup().options;
      return {
        ...base,
        get categoryLabel() {
          return t('drive.filterTagsLabel');
        },
        values: (): FilterValue[] =>
          filters.selectedIds('tags').map((id) => {
            const option = options().find((tag) => tag.id === id);
            return { id, label: option?.label ?? id, icon: option?.icon };
          }),
        searchableOptions: options,
        activeSearchableIds: () => [...filters.selectedIds('tags')],
        onSearchableChange: (ids: string[]) =>
          filters.setGroupSelection('tags', ids),
        get searchPlaceholder() {
          return t('drive.filterTagsSearchPlaceholder');
        },
      };
    })
    .with('type', () => {
      const options = createMemo(() =>
        driveTypeFilterOptions().map((option) => ({
          id: option.id,
          label: option.label,
          icon: () => <EntityIcon targetType={option.type} size="xs" />,
        }))
      );
      return {
        ...base,
        get categoryLabel() {
          return t('drive.filterTypeLabel');
        },
        multiple: true,
        get availableOptions() {
          return options();
        },
        onToggleValue: toggle,
        values: (): FilterValue[] =>
          options().filter((option) => filters.isSelected('type', option.id)),
      };
    })
    .with('created-by', () => ({
      ...base,
      get categoryLabel() {
        return t('drive.filterCreatorLabel');
      },
      values: (): FilterValue[] =>
        filters.selectedIds('created-by').map((id) => ({
          id,
          label: filters.creatorLabel(id),
          icon: filters.creatorPresets().find((preset) => preset.id === id)
            ?.icon,
        })),
      createSource: filters.creatorSource,
      activeSearchableIds: () => [...filters.selectedIds('created-by')],
      onSearchableChange: (ids: string[]) =>
        filters.setGroupSelection('created-by', ids),
      get searchPlaceholder() {
        return t('drive.filterPeopleSearchPlaceholder');
      },
      preserveOptionOrder: true,
    }))
    .with('modified', () => {
      const options = createMemo(() =>
        driveModifiedFilterOptions().map((option) => ({
          id: option.id,
          label: option.label,
        }))
      );
      return {
        ...base,
        get categoryLabel() {
          return t('drive.filterModifiedLabel');
        },
        get availableOptions() {
          return options();
        },
        onToggleValue: toggle,
        values: (): FilterValue[] =>
          options().filter((option) =>
            filters.isSelected('modified', option.id)
          ),
      };
    })
    .with('scope', () => {
      const options = createMemo(() => [
        { id: 'default', label: t('drive.filterSourceDefault') },
        { id: 'all', label: t('drive.filterScopeAll') },
        { id: 'attachments', label: t('drive.filterScopeAttachments') },
      ]);
      return {
        ...base,
        get categoryLabel() {
          return t('drive.filterSourceLabel');
        },
        get availableOptions() {
          return options();
        },
        // Picking the source already shown changes nothing; a new source
        // starts with no other filters.
        onToggleValue: (id: string) => {
          if (!filters.isSelected('scope', id))
            filters.setSelected('scope', id, true);
        },
        values: (): FilterValue[] =>
          options().filter((option) => filters.isSelected('scope', option.id)),
      };
    })
    .exhaustive();
}

/**
 * Secondary desktop row directly below Drive's top header: Ask AI, the Shared
 * with me scope switcher, the app's shared filter menu (`ListFilterDropdown`,
 * as flag-off Drive and other list views use), and the Soup filter bar's chips
 * for the active filters.
 */
export function DriveDesktopFilterBar(props: {
  filterOpen?: boolean;
  onFilterOpenChange?: (open: boolean) => void;
}) {
  const { state, sidebar } = useDriveView();
  const { host, selectedEntities } = useDriveRedesign();
  const filters = useDriveFilters();
  const askAi = createDriveAskAi(host.askAi, 'drive-ask-ai');

  const activeFolder = createMemo(() => {
    const id = state.projectId();
    if (!id) return undefined;
    const found = sidebar.folders().find((folder) => folder.id === id);
    return found ? folderToProjectEntity(found) : undefined;
  });

  const handleAskAi = () =>
    askAi.ask({
      selected: selectedEntities(),
      folder: activeFolder(),
      location: state.value().location,
      shareScope: filters.shareScope(),
      searchQuery: state.value().search,
    });

  // Ids are compared by value, so a chip stays mounted while its group stays
  // active; groups the location doesn't offer (Recent) show no chip.
  const activeGroups = createMemo(() =>
    filters
      .groups()
      .map((group) => group.id)
      .filter((group) =>
        group === 'scope'
          ? !filters.isSelected('scope', 'default')
          : filters.selectedIds(group).length > 0
      )
  );

  return (
    <div
      role="toolbar"
      aria-label={t('drive.viewOptions')}
      data-testid="drive-filter-bar"
      class="flex shrink-0 flex-wrap items-center gap-2 border-b border-edge-muted bg-panel/45 px-4 py-2"
    >
      <Button
        variant="secondary"
        size="sm"
        data-testid="drive-ask-ai"
        tooltip={t('drive.askAiTooltip')}
        disabled={askAi.pending()}
        class="text-xs font-medium text-ink"
        onClick={handleAskAi}
      >
        <SparkleIcon class="size-3.5 shrink-0 text-accent" aria-hidden="true" />
        <span>{t('drive.askAi')}</span>
      </Button>

      <div class="h-4 w-px shrink-0 bg-edge-muted" aria-hidden="true" />

      <Show when={filters.isShared()}>
        <Tabs<DriveShareScope>
          size="sm"
          aria-label={t('drive.sharedScopeLabel')}
          data-testid="drive-share-scope-tabs"
          value={filters.shareScope()}
          onChange={(value) => filters.setShareScope(value)}
          options={[
            { value: 'all', label: t('drive.sharedScopeAll') },
            { value: 'direct', label: t('drive.sharedScopeDirect') },
            {
              value: 'team_or_channel',
              label: t('drive.sharedScopeTeamOrChannel'),
            },
          ]}
        />
        <div class="h-4 w-px shrink-0 bg-edge-muted" aria-hidden="true" />
      </Show>

      <span data-testid="drive-filter-menu" class="inline-flex">
        <ListFilterDropdown
          size={filters.activeCount() ? 'sm' : 'icon-sm'}
          label={t('drive.filterFiles')}
          activeCount={filters.activeCount()}
          open={props.filterOpen}
          onOpenChange={props.onFilterOpenChange}
          groups={filters.groups()}
          isSelected={filters.isSelected}
          selectedIds={filters.selectedIds}
          onSelectionChange={filters.setSelected}
          onGroupSelectionChange={filters.setGroupSelection}
          onClear={filters.clear}
          clearLabel={t('drive.clearAllFilters')}
        />
      </span>

      <For each={activeGroups()}>
        {(group) => (
          <span data-testid={`drive-filter-${group}`} class="inline-flex">
            <ConsolidatedFilterChip filter={driveFilterChip(filters, group)} />
          </span>
        )}
      </For>

      <Show when={filters.activeCount() > 0}>
        <Button
          variant="ghost"
          size="xs"
          class="text-xs text-ink-muted hover:text-ink"
          onClick={filters.clear}
        >
          {t('drive.clearAllFilters')}
        </Button>
      </Show>
    </div>
  );
}
