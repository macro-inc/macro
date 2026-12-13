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

/** Unstarted holds new-task defaults and Reopen, Completed holds Complete. */
function isRequiredCategory(category: StatusCategory) {
  return category === 'unstarted' || category === 'completed';
}

/** Whether a required category keeps a named status once `id` leaves it. */
function keepsRequiredStatus(draft: StatusDraft, status: EditableStatus) {
  if (!isRequiredCategory(status.category)) return true;
  return categoryRows(withoutBlankNewStatuses(draft), status.category).some(
    (row) => row.id !== status.id
  );
}

/** Unstarted and Completed always keep a status: tasks fall back to them. */
export function canDeleteStatus(draft: StatusDraft, id: string) {
  const status = draft.find((candidate) => candidate.id === id);
  return !!status && keepsRequiredStatus(draft, status);
}

/**
 * Only an unsaved status moves to another category: a saved status's
 * category cannot be updated. The last status of a required category stays.
 */
/**
 * Why a status cannot change category: a saved status keeps its category, and
 * an unsaved one stays while its category needs it. Undefined when it can.
 */
export function categoryChangeBlock(
  draft: StatusDraft,
  id: string
): 'saved' | 'required' | undefined {
  const status = draft.find((candidate) => candidate.id === id);
  if (!status?.isNew) return 'saved';
  if (!keepsRequiredStatus(draft, status)) return 'required';
  return undefined;
}

export function canChangeCategory(draft: StatusDraft, id: string) {
  return categoryChangeBlock(draft, id) === undefined;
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

/**
 * Move a status one place. Past its category's end, a status that may change
 * category joins the next one: at its start going down, at its end going up.
 */
export function moveStatus(
  draft: StatusDraft,
  id: string,
  direction: -1 | 1
): StatusDraft {
  const status = draft.find((candidate) => candidate.id === id);
  if (!status) return draft;
  const rows = categoryRows(draft, status.category);
  const to = rows.indexOf(status) + direction;
  if (to >= 0 && to < rows.length)
    return placeStatus(draft, id, status.category, to);

  if (!canChangeCategory(draft, id)) return draft;
  const next =
    STATUS_CATEGORIES[STATUS_CATEGORIES.indexOf(status.category) + direction];
  if (!next) return draft;
  const index = direction === 1 ? 0 : categoryRows(draft, next).length;
  return placeStatus(draft, id, next, index);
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

/**
 * Names are required, unique in the catalog and at most 100 characters. Blank
 * new rows are not saved, so they do not count.
 */
export function isStatusDraftValid(edited: StatusDraft) {
  const draft = withoutBlankNewStatuses(edited);
  const names = new Set<string>();
  for (const status of draft) {
    const name = status.label.trim().toLowerCase();
    if (!name || [...name].length > 100 || names.has(name)) return false;
    names.add(name);
  }
  return STATUS_CATEGORIES.every(
    (category) =>
      !isRequiredCategory(category) || categoryRows(draft, category).length > 0
  );
}

/** A new row has an empty name until typed; until then it is not a change. */
function isBlankNewStatus(status: EditableStatus) {
  return status.isNew && !status.label.trim();
}

/** What a save sends: blank new rows are dropped, never sent. */
function withoutBlankNewStatuses(draft: StatusDraft): StatusDraft {
  return draft.filter((status) => !isBlankNewStatus(status));
}

/**
 * Rows that carry the unsaved dot: new, renamed, recoloured or moved. A row
 * moved when its place among the rows both lists hold changed, so deleting
 * or adding a row does not mark its neighbours.
 */
export function changedStatusIds(saved: StatusDraft, draft: StatusDraft) {
  const before = new Map(saved.map((status) => [status.id, status]));
  const kept = withoutBlankNewStatuses(draft);
  const keptIds = new Set(kept.map((status) => status.id));
  const position = (rows: StatusDraft, status: EditableStatus) =>
    categoryRows(rows, status.category)
      .filter((row) => keptIds.has(row.id) && before.has(row.id))
      .findIndex((row) => row.id === status.id);
  return new Set(
    kept
      .filter((status) => {
        const old = before.get(status.id);
        return (
          !old ||
          old.label !== status.label.trim() ||
          old.color !== status.color ||
          position(saved, old) !== position(kept, status)
        );
      })
      .map((status) => status.id)
  );
}

/**
 * A draft begun over `base`, laid over the catalog as saved now. A built-in
 * the catalog has since copied stands for its copy, a status saved since
 * editing began joins the draft instead of being archived by it, a status
 * archived elsewhere leaves it, and a new status that has been saved is no
 * longer new.
 */
export function rebaseStatusDraft(
  base: StatusDraft,
  edited: StatusDraft,
  saved: StatusDraft
): StatusDraft {
  const byId = new Map(saved.map((status) => [status.id, status]));
  const copies = new Map(
    saved.flatMap((status) =>
      status.sourceOptionId ? [[status.sourceOptionId, status] as const] : []
    )
  );
  const savedFor = (status: EditableStatus) =>
    byId.get(status.id) ??
    (status.sourceOptionId ? copies.get(status.sourceOptionId) : undefined);

  const rows = edited.flatMap((status): EditableStatus[] => {
    if (status.isNew && !byId.has(status.id)) return [status];
    const current = savedFor(status);
    if (!current) return [];
    return [
      {
        ...status,
        id: current.id,
        sourceOptionId: current.sourceOptionId,
        category: current.category,
        isNew: false,
      },
    ];
  });

  const known = new Set([
    ...rows.map((status) => status.id),
    ...base.flatMap((status) => savedFor(status)?.id ?? []),
  ]);
  const joined = [...rows, ...saved.filter((status) => !known.has(status.id))];
  return STATUS_CATEGORIES.flatMap((category) =>
    joined.filter((status) => status.category === category)
  );
}

/** The writes that turn `saved` into `draft`, leaving blank new rows out. */
export function statusChanges(
  saved: StatusDraft,
  edited: StatusDraft
): StatusChanges {
  const draft = withoutBlankNewStatuses(edited);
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
