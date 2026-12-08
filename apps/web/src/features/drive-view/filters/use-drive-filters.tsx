import type { ListFilterGroup } from '@app/components/view-shell';
import type {
  SearchableOptionSource,
  SearchableOptionSourceFactory,
} from '@app/features/next-soup/soup-view/filters-bar/option-source';
import type { SearchableOption } from '@app/features/next-soup/soup-view/filters-bar/searchable-multi-select';
import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import {
  useContactFilterLabels,
  useContactFilterOptions,
} from '@core/user/use-contact-filter-options';
import RobotIcon from '@icon/system/regular/robot.svg';
import UserIcon from '@icon/system/regular/user.svg';
import { useTagFilterGroup } from '@property/tags/use-tag-filter-group';
import { type Accessor, createMemo } from 'solid-js';
import { useDriveView } from '../context/drive-context';
import {
  DRIVE_CREATOR_PRESET_ME,
  DRIVE_CREATOR_PRESET_MY_AGENTS,
  DRIVE_CREATOR_PRESET_TEAM_AGENTS,
  type DriveModifiedPresetId,
  isDriveCreatorPreset,
} from '../core/drive-filters';
import {
  DRIVE_SHARE_SOURCE_FACET_ID,
  type DriveShareScope,
  driveShareScopeFromFacet,
} from '../core/drive-share-provenance';

export type DriveFilterGroupId =
  | 'type'
  | 'created-by'
  | 'modified'
  | 'tags'
  | 'scope';

const LEGACY_TYPE_FILTER_OPTIONS = [
  { id: 'database', label: 'Database', type: 'database' },
  { id: 'form', label: 'Form', type: 'form' },
  { id: 'doc-markdown', label: 'Markdown', type: 'md' },
  { id: 'doc-canvas', label: 'Canvas', type: 'canvas' },
  { id: 'doc-spreadsheet', label: 'Spreadsheet', type: 'spreadsheet' },
  { id: 'file-code', label: 'Code', type: 'code' },
  { id: 'file-image', label: 'Images', type: 'image' },
  { id: 'file-pdf', label: 'PDFs', type: 'pdf' },
  { id: 'file-docx', label: 'DOCX', type: 'write' },
  { id: 'file-video', label: 'Videos', type: 'video' },
  { id: 'doc-snippet', label: 'Snippets', type: 'snippet' },
  { id: 'doc-skill', label: 'Skills', type: 'skill' },
  { id: 'file-other', label: 'Other', type: 'files' },
] as const;

export function driveTypeFilterOptions(includeProjects = false) {
  return [
    ...(includeProjects
      ? [
          {
            id: 'project',
            label: t('drive.filterTypeProject'),
            type: 'initiative' as const,
          },
        ]
      : []),
    {
      id: 'database',
      label: t('drive.filterTypeDatabase'),
      type: 'database' as const,
    },
    { id: 'form', label: t('drive.filterTypeForm'), type: 'form' as const },
    {
      id: 'doc-markdown',
      label: t('drive.filterTypeMarkdown'),
      type: 'md' as const,
    },
    {
      id: 'doc-canvas',
      label: t('drive.filterTypeCanvas'),
      type: 'canvas' as const,
    },
    {
      id: 'doc-spreadsheet',
      label: t('drive.filterTypeSpreadsheet'),
      type: 'spreadsheet' as const,
    },
    {
      id: 'file-code',
      label: t('drive.filterTypeCode'),
      type: 'code' as const,
    },
    {
      id: 'file-image',
      label: t('drive.filterTypeImages'),
      type: 'image' as const,
    },
    {
      id: 'file-pdf',
      label: t('drive.filterTypePdfs'),
      type: 'pdf' as const,
    },
    {
      id: 'file-docx',
      label: t('drive.filterTypeDocx'),
      type: 'write' as const,
    },
    {
      id: 'file-video',
      label: t('drive.filterTypeVideos'),
      type: 'video' as const,
    },
    {
      id: 'doc-snippet',
      label: t('drive.filterTypeSnippets'),
      type: 'snippet' as const,
    },
    {
      id: 'doc-skill',
      label: t('drive.filterTypeSkills'),
      type: 'skill' as const,
    },
    {
      id: 'file-other',
      label: t('drive.filterTypeOther'),
      type: 'files' as const,
    },
  ] as const;
}

export function driveModifiedFilterOptions(): readonly {
  id: DriveModifiedPresetId;
  label: string;
}[] {
  return [
    { id: 'today', label: t('drive.filterModifiedToday') },
    { id: 'last-7-days', label: t('drive.filterModifiedLast7Days') },
    { id: 'last-30-days', label: t('drive.filterModifiedLast30Days') },
    { id: 'this-year', label: t('drive.filterModifiedThisYear') },
    { id: 'last-year', label: t('drive.filterModifiedLastYear') },
  ];
}

export function driveCreatorPresetLabel(id: string): string | undefined {
  if (id === DRIVE_CREATOR_PRESET_ME) return t('drive.filterCreatedByMe');
  if (id === DRIVE_CREATOR_PRESET_MY_AGENTS)
    return t('drive.filterCreatedByMyAgents');
  if (id === DRIVE_CREATOR_PRESET_TEAM_AGENTS)
    return t('drive.filterCreatedByTeamAgents');
  return undefined;
}

/**
 * A contact source with the creator presets (Me / My agents / Team agents)
 * listed above the people, matched by the same search. Preset ids never reach
 * the contact lookup.
 */
function withCreatorPresets(
  presets: Accessor<SearchableOption[]>,
  createSource: SearchableOptionSourceFactory
): SearchableOptionSourceFactory {
  return (selected, enabled) => {
    const source: SearchableOptionSource = createSource(
      () => selected().filter((id) => !isDriveCreatorPreset(id)),
      enabled
    );
    const matching = () => {
      const query = source.search().trim().toLowerCase();
      return presets().filter((preset) =>
        preset.label.toLowerCase().includes(query)
      );
    };
    return {
      ...source,
      options: createMemo(() => [...presets(), ...source.options()]),
      visibleIds: () => [
        ...matching().map((preset) => preset.id),
        ...source.visibleIds(),
      ],
    };
  };
}

/**
 * Filter model shared by Drive filter menus, drawers, and the redesign filter
 * bar. Preserves exact legacy groups and labels when `redesignEnabled` is off.
 */
export function useDriveFilters() {
  const { state, redesignEnabled, projectFoldersEnabled } = useDriveView();
  const isRedesign = () => redesignEnabled?.() ?? false;
  const isProjectFolders = () => projectFoldersEnabled?.() ?? false;

  const tagGroup = useTagFilterGroup();

  // Menu structure only depends on location/scope, not the selected facets.
  // Reading the whole state in `groups` remounts its submenus on each selection.
  const showLegacyCreators = createMemo(() => {
    const { location, scope } = state.value();
    if (location.kind === 'folder') return true;
    return location.tab !== 'owned' || scope !== 'default';
  });

  const isRecent = createMemo(() => {
    const location = state.value().location;
    return location.kind === 'tab' && location.tab === 'recent';
  });

  const isShared = createMemo(() => {
    const location = state.value().location;
    return location.kind === 'tab' && location.tab === 'shared';
  });

  // Only the redesign names creators by contact; flag-off Drive keeps its
  // lookups as they were.
  const nonPresetCreatorIds = createMemo(() =>
    isRedesign()
      ? (state.value().facets['created-by'] ?? []).filter(
          (id) => !isDriveCreatorPreset(id)
        )
      : []
  );
  const contactLabels = useContactFilterLabels(nonPresetCreatorIds);

  const creatorLabel = (id: string) =>
    driveCreatorPresetLabel(id) ?? contactLabels().get(id)?.label ?? id;

  const creatorPresets = createMemo((): SearchableOption[] => [
    ...(isShared()
      ? []
      : [
          {
            id: DRIVE_CREATOR_PRESET_ME,
            label: t('drive.filterCreatedByMe'),
            icon: () => <UserIcon class="size-3.5 text-ink-muted" />,
          },
        ]),
    {
      id: DRIVE_CREATOR_PRESET_MY_AGENTS,
      label: t('drive.filterCreatedByMyAgents'),
      icon: () => <RobotIcon class="size-3.5 text-ink-muted" />,
    },
    {
      id: DRIVE_CREATOR_PRESET_TEAM_AGENTS,
      label: t('drive.filterCreatedByTeamAgents'),
      icon: () => <RobotIcon class="size-3.5 text-ink-muted" />,
    },
  ]);
  const creatorSource = withCreatorPresets(
    creatorPresets,
    useContactFilterOptions
  );

  const groups = createMemo(() => {
    const groups: ListFilterGroup<DriveFilterGroupId, string>[] = [];

    if (!isRedesign()) {
      if (!isRecent()) {
        const tags = tagGroup();
        if (tags.options.length > 0) groups.push(tags);

        groups.push({
          id: 'type',
          label: 'Type',
          options: LEGACY_TYPE_FILTER_OPTIONS.map((option) => ({
            id: option.id,
            label: option.label,
            icon: () => <EntityIcon targetType={option.type} size="xs" />,
          })),
        });

        if (showLegacyCreators()) {
          groups.push({
            id: 'created-by',
            label: 'Created by',
            searchPlaceholder: 'Search creators...',
            options: [],
            createSource: useContactFilterOptions,
          });
        }
      }

      groups.push({
        id: 'scope',
        label: 'Files',
        selectionMode: 'single',
        defaultOptionId: 'default',
        options: [
          { id: 'default', label: 'Default' },
          { id: 'all', label: 'All files' },
          { id: 'attachments', label: 'Email attachments' },
        ],
      });

      return groups;
    }

    if (!isRecent()) {
      const tags = tagGroup();

      if (tags.options.length > 0)
        groups.push({
          ...tags,
          label: t('drive.filterTagsLabel'),
          searchPlaceholder: t('drive.filterTagsSearchPlaceholder'),
        });

      groups.push({
        id: 'type',
        label: t('drive.filterTypeLabel'),
        options: driveTypeFilterOptions(isProjectFolders()).map((option) => ({
          id: option.id,
          label: option.label,
          icon: () => <EntityIcon targetType={option.type} size="xs" />,
        })),
      });

      groups.push({
        id: 'created-by',
        label: t('drive.filterCreatorLabel'),
        searchPlaceholder: t('drive.filterPeopleSearchPlaceholder'),
        options: creatorPresets(),
        createSource: creatorSource,
      });

      groups.push({
        id: 'modified',
        label: t('drive.filterModifiedLabel'),
        selectionMode: 'single',
        options: driveModifiedFilterOptions().map((option) => ({
          id: option.id,
          label: option.label,
        })),
      });
    }

    groups.push({
      id: 'scope',
      label: t('drive.filterSourceLabel'),
      selectionMode: 'single',
      defaultOptionId: 'default',
      options: [
        { id: 'default', label: t('drive.filterSourceDefault') },
        { id: 'all', label: t('drive.filterScopeAll') },
        { id: 'attachments', label: t('drive.filterScopeAttachments') },
      ],
    });

    return groups;
  });

  const setTagSelected = (id: string, selected: boolean) => {
    const ids = (state.value().facets.tags ?? []).filter(
      (value) => value !== id
    );

    if (selected) ids.push(id);

    state.setTags(ids);
  };

  const setModifiedPreset = (id: string | undefined) =>
    state.setFacetValues('modified', id ? [id] : []);

  const isSelected = (group: DriveFilterGroupId, id: string) => {
    if (group === 'scope') return state.value().scope === id;

    return state.value().facets[group]?.includes(id) ?? false;
  };

  const setSelected = (
    group: DriveFilterGroupId,
    id: string,
    selected: boolean
  ) => {
    if (group === 'scope') {
      if (id === 'default' || id === 'all' || id === 'attachments')
        state.setScope(id);

      return;
    }

    if (group === 'tags') {
      setTagSelected(id, selected);

      return;
    }

    if (group === 'modified') {
      setModifiedPreset(selected ? id : undefined);
      return;
    }

    state.setFacetSelected(group, id, selected);
  };

  /**
   * Replaces a group's whole selection in one write, so a chip never sees
   * its group empty on the way from one value to another.
   */
  const setGroupSelection = (
    group: DriveFilterGroupId,
    ids: readonly string[]
  ) => {
    if (group === 'scope') {
      const [id] = ids;
      if (id) setSelected('scope', id, true);
      return;
    }
    if (group === 'tags') {
      state.setTags([...ids]);
      return;
    }
    state.setFacetValues(group, ids);
  };

  const clearGroup = (group: DriveFilterGroupId) => {
    if (group === 'scope') {
      state.setScope('default');
      return;
    }
    if (group === 'tags') {
      state.setTags([]);
      return;
    }
    const existing = state.value().facets[group] ?? [];
    for (const id of existing) {
      state.setFacetSelected(group, id, false);
    }
  };

  const shareScope = () =>
    driveShareScopeFromFacet(state.value().facets[DRIVE_SHARE_SOURCE_FACET_ID]);

  const setShareScope = (next: DriveShareScope) => {
    const existing = state.value().facets[DRIVE_SHARE_SOURCE_FACET_ID] ?? [];
    for (const id of existing) {
      if (id !== next) {
        state.setFacetSelected(DRIVE_SHARE_SOURCE_FACET_ID, id, false);
      }
    }
    if (next !== 'all' && !existing.includes(next)) {
      state.setFacetSelected(DRIVE_SHARE_SOURCE_FACET_ID, next, true);
    }
  };

  const activeCount = () => {
    const { facets, scope } = state.value();

    const facetCount = Object.entries(facets).reduce(
      (count, [facetId, ids]) =>
        facetId === DRIVE_SHARE_SOURCE_FACET_ID ? count : count + ids.length,
      0
    );

    return facetCount + (scope === 'default' ? 0 : 1);
  };

  return {
    groups,
    tagGroup,
    creatorPresets,
    creatorSource,
    isRecent,
    isShared,
    creatorLabel,
    shareScope,
    setShareScope,
    isSelected,
    setGroupSelection,
    selectedIds: (group: DriveFilterGroupId) =>
      group === 'scope'
        ? [state.value().scope]
        : (state.value().facets[group] ?? []),
    setSelected,
    clearGroup,
    activeCount,
    clear: state.clearFilters,
  };
}
