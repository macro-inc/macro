import type { SearchableOption } from '@app/features/next-soup/soup-view/filters-bar/searchable-multi-select';
import { TASK_VIEWER } from './task-facets';

export function taskAssigneeSelection(
  ids: readonly string[],
  viewerId: string | undefined,
  includeViewer: boolean
): string[] {
  return [
    ...new Set(
      ids.map((id) => (includeViewer && id === viewerId ? TASK_VIEWER : id))
    ),
  ];
}

export function setTaskAssigneeSelected(
  ids: readonly string[],
  optionId: string,
  selected: boolean,
  viewerId: string | undefined
): string[] {
  const matches = (id: string) =>
    id === optionId || (optionId === TASK_VIEWER && id === viewerId);
  if (!selected) return ids.filter((id) => !matches(id));
  if (ids.some(matches)) return [...ids];
  return [...ids, optionId];
}

export function taskAssigneeOptions(
  options: SearchableOption[],
  viewer: SearchableOption | undefined,
  viewerId: string | undefined
): SearchableOption[] {
  if (!viewer) return options;
  const self = options.find((option) => option.id === viewerId);
  return [
    { ...viewer, label: self ? `${viewer.label} ${self.label}` : viewer.label },
    ...options.filter((option) => option.id !== viewerId),
  ];
}
