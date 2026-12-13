import type { TaskStatusCategory } from '@property/utils/task-status';
import type { PropertyOption } from '@service-properties/generated/schemas/propertyOption';

export type StatusCategory = TaskStatusCategory;

/** Every catalog lists its categories in this fixed order. */
export const STATUS_CATEGORIES: readonly StatusCategory[] = [
  'backlog',
  'unstarted',
  'started',
  'completed',
  'canceled',
];

/** The server keeps at most this many active custom statuses per catalog. */
export const MAX_ACTIVE_CUSTOM_STATUSES = 50;

export type EditableStatus = {
  id: string;
  label: string;
  color: string | null;
  category: StatusCategory;
  /** The built-in this catalog's copy stands for, when it is one. */
  sourceOptionId: string | null;
  /** Not saved yet: only an unsaved status changes category. */
  isNew: boolean;
};

/** One catalog's active statuses, in display order. */
export type StatusDraft = readonly EditableStatus[];

export type StatusChanges = {
  created: EditableStatus[];
  updated: { id: string; name?: string; color?: string | null }[];
  archived: string[];
  /** Every active id in display order, when the order changed. */
  order: string[] | null;
};

const isCategory = (
  group: string | null | undefined
): group is StatusCategory =>
  STATUS_CATEGORIES.some((category) => category === group);

/**
 * A catalog's statuses among `options`: those it owns, and the built-ins it
 * has no copy of yet. The server copies every built-in into the catalog on
 * its first edit of one, so a built-in stands for its copy here.
 */
export function catalogOptions(
  options: readonly PropertyOption[],
  owns: (option: PropertyOption) => boolean
): PropertyOption[] {
  const copied = new Set(
    options.filter(owns).map((option) => option.source_option_id)
  );
  return options.flatMap((option) => {
    if (owns(option)) return [option];
    if (option.owner || copied.has(option.id)) return [];
    return [{ ...option, source_option_id: option.id }];
  });
}

/** A catalog's active statuses, grouped by category in display order. */
export function draftFromOptions(
  options: readonly PropertyOption[]
): StatusDraft {
  const statuses = options.flatMap((option): EditableStatus[] =>
    !option.archived &&
    isCategory(option.group) &&
    option.value.type === 'string'
      ? [
          {
            id: option.id,
            label: option.value.value,
            color: option.color ?? null,
            category: option.group,
            sourceOptionId: option.source_option_id ?? null,
            isNew: false,
          },
        ]
      : []
  );
  return STATUS_CATEGORIES.flatMap((category) =>
    statuses.filter((status) => status.category === category)
  );
}

export function categoryRows(draft: StatusDraft, category: StatusCategory) {
  return draft.filter((status) => status.category === category);
}

/** Unstarted and Completed always keep a status: tasks fall back to them. */
export function canDeleteStatus(draft: StatusDraft, id: string) {
  const status = draft.find((candidate) => candidate.id === id);
  if (!status) return false;
  if (status.category !== 'unstarted' && status.category !== 'completed')
    return true;
  return categoryRows(draft, status.category).length > 1;
}

export function canAddStatus(draft: StatusDraft) {
  return (
    draft.filter((status) => status.sourceOptionId === null).length <
    MAX_ACTIVE_CUSTOM_STATUSES
  );
}

/** A blank status at the end of its category, to be named in place. */
export function addStatus(
  draft: StatusDraft,
  category: StatusCategory,
  id: string
): StatusDraft {
  const added: EditableStatus = {
    id,
    label: '',
    color: null,
    category,
    sourceOptionId: null,
    isNew: true,
  };
  return placeIn(draft, added);
}

export function editStatus(
  draft: StatusDraft,
  id: string,
  change: Partial<Pick<EditableStatus, 'label' | 'color'>>
): StatusDraft {
  return draft.map((status) =>
    status.id === id ? { ...status, ...change } : status
  );
}

export function deleteStatus(draft: StatusDraft, id: string): StatusDraft {
  return draft.filter((status) => status.id !== id);
}

/** Move a status one place within its category. */
export function moveStatus(
  draft: StatusDraft,
  id: string,
  direction: -1 | 1
): StatusDraft {
  const status = draft.find((candidate) => candidate.id === id);
  if (!status) return draft;
  const rows = categoryRows(draft, status.category);
  const to = rows.indexOf(status) + direction;
  if (to < 0 || to >= rows.length) return draft;
  return placeStatus(draft, id, status.category, to);
}

/**
 * Put a status at `index` of `category`. A saved status keeps its category,
 * so moving it to another one is refused.
 */
export function placeStatus(
  draft: StatusDraft,
  id: string,
  category: StatusCategory,
  index: number
): StatusDraft {
  const status = draft.find((candidate) => candidate.id === id);
  if (!status || (!status.isNew && status.category !== category)) return draft;
  return placeIn(deleteStatus(draft, id), { ...status, category }, index);
}

function placeIn(
  draft: StatusDraft,
  status: EditableStatus,
  index = Number.POSITIVE_INFINITY
): StatusDraft {
  return STATUS_CATEGORIES.flatMap((category) => {
    const rows = categoryRows(draft, category);
    if (category !== status.category) return rows;
    return [...rows.slice(0, index), status, ...rows.slice(index)];
  });
}

/** Names are required, unique in the catalog and at most 100 characters. */
export function isStatusDraftValid(draft: StatusDraft) {
  const names = new Set<string>();
  for (const status of draft) {
    const name = status.label.trim().toLowerCase();
    if (!name || [...name].length > 100 || names.has(name)) return false;
    names.add(name);
  }
  return STATUS_CATEGORIES.every(
    (category) =>
      (category !== 'unstarted' && category !== 'completed') ||
      categoryRows(draft, category).length > 0
  );
}

export function changedStatusIds(saved: StatusDraft, draft: StatusDraft) {
  const before = new Map(saved.map((status) => [status.id, status]));
  return new Set(
    draft
      .filter((status) => {
        const old = before.get(status.id);
        return !old || old.label !== status.label || old.color !== status.color;
      })
      .map((status) => status.id)
  );
}

/** The writes that turn `saved` into `draft`. */
export function statusChanges(
  saved: StatusDraft,
  draft: StatusDraft
): StatusChanges {
  const before = new Map(saved.map((status) => [status.id, status]));
  const kept = new Set(draft.map((status) => status.id));
  const ids = draft.map((status) => status.id);
  const savedIds = saved.filter((status) => kept.has(status.id));
  return {
    created: draft
      .filter((status) => status.isNew)
      .map((status) => ({ ...status, label: status.label.trim() })),
    updated: draft.flatMap((status) => {
      const old = before.get(status.id);
      if (!old) return [];
      const name = status.label.trim();
      const change = {
        id: status.id,
        ...(name !== old.label ? { name } : {}),
        ...(status.color !== old.color ? { color: status.color } : {}),
      };
      return Object.keys(change).length > 1 ? [change] : [];
    }),
    archived: saved
      .filter((status) => !kept.has(status.id))
      .map((status) => status.id),
    order:
      draft.some((status) => status.isNew) ||
      savedIds.some((status, index) => ids[index] !== status.id)
        ? ids
        : null,
  };
}

export function hasStatusChanges(saved: StatusDraft, draft: StatusDraft) {
  const changes = statusChanges(saved, draft);
  return (
    changes.created.length > 0 ||
    changes.updated.length > 0 ||
    changes.archived.length > 0 ||
    changes.order !== null
  );
}
