import type { ListFilterGroup } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import {
  useContactFilterLabels,
  useContactFilterOptions,
} from '@core/user/use-contact-filter-options';
import { useTagFilterGroup } from '@property/tags/use-tag-filter-group';
import { createMemo } from 'solid-js';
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

export function driveTypeFilterOptions() {
  return [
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
 * Filter model shared by Drive filter menus, drawers, and the redesign filter
 * bar. Preserves exact legacy groups and labels when `redesignEnabled` is off.
 */
export function useDriveFilters() {
  const { state, redesignEnabled } = useDriveView();
  const isRedesign = () => redesignEnabled?.() ?? false;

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

      if (tags.options.length > 0) groups.push(tags);

      groups.push({
        id: 'type',
        label: t('drive.filterTypeLabel'),
        options: driveTypeFilterOptions().map((option) => ({
          id: option.id,
          label: option.label,
          icon: () => <EntityIcon targetType={option.type} size="xs" />,
        })),
      });

      const creatorPresets = [
        ...(isShared()
          ? []
          : [
              {
                id: DRIVE_CREATOR_PRESET_ME,
                label: t('drive.filterCreatedByMe'),
              },
            ]),
        {
          id: DRIVE_CREATOR_PRESET_MY_AGENTS,
          label: t('drive.filterCreatedByMyAgents'),
        },
        {
          id: DRIVE_CREATOR_PRESET_TEAM_AGENTS,
          label: t('drive.filterCreatedByTeamAgents'),
        },
      ];

      groups.push({
        id: 'created-by',
        label: t('drive.filterCreatorLabel'),
        searchPlaceholder: t('drive.filterPeopleSearchPlaceholder'),
        options: creatorPresets,
        createSource: useContactFilterOptions,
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

  const setModifiedPreset = (id: string | undefined) => {
    const current = state.value().facets.modified ?? [];
    for (const existing of current) {
      if (existing !== id) {
        state.setFacetSelected('modified', existing, false);
      }
    }
    if (id && !current.includes(id)) {
      state.setFacetSelected('modified', id, true);
    }
  };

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
    isRecent,
    isShared,
    creatorLabel,
    shareScope,
    setShareScope,
    isSelected,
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
