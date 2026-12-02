import { invalidateTags, useTagsQuery } from '@queries/properties/tags';
import { type Accessor, createEffect, createMemo } from 'solid-js';

/**
 * Drops deleted tags from a list view's tag filter selection, as the Search
 * view's tag filter does (`createTagFilter`). A tag deleted while selected
 * (here, in another tab, or by a teammate) otherwise stays selected and in the
 * filter count, though it no longer filters: `tagFacetOption` resolves an id
 * the listed tag sets lack to nothing.
 *
 * Missing from the list is not proof of deletion: a cached list can predate a
 * tag a teammate just made. A tag is dropped only when a settled list newer
 * than its selection in this view lacks it; an older list is refetched instead.
 */
export function useDropDeletedTags(options: {
  selected: Accessor<readonly string[]>;
  remove: (optionIds: string[]) => void;
  /** False while the selection stays as stored, as a saved view's own filters do. */
  enabled?: Accessor<boolean>;
}): void {
  const tagsQuery = useTagsQuery();
  // The query serves an empty placeholder until its first response, so only a
  // finished, real response says which tags exist.
  const settled = () =>
    tagsQuery.isSuccess &&
    !tagsQuery.isPlaceholderData &&
    !tagsQuery.isFetching;
  const listed = createMemo(
    () =>
      new Set(
        (tagsQuery.data ?? []).flatMap((set) =>
          set.options.map((option) => option.id)
        )
      )
  );

  const selectedSince = new Map<string, number>();
  // The list a refetch was asked for, so a refetch that brings no newer list
  // (offline, or a failed request) is not asked for again.
  let refetchedFor: number | undefined;
  createEffect(() => {
    const selected = options.selected();
    for (const optionId of selectedSince.keys()) {
      if (!selected.includes(optionId)) selectedSince.delete(optionId);
    }
    for (const optionId of selected) {
      if (!selectedSince.has(optionId)) selectedSince.set(optionId, Date.now());
    }

    if (options.enabled?.() === false || !settled()) return;

    const ids = listed();
    const missing = selected.filter((optionId) => !ids.has(optionId));
    if (missing.length === 0) return;

    const listedAt = tagsQuery.dataUpdatedAt;
    const deleted = missing.filter((optionId) => {
      const since = selectedSince.get(optionId);
      return since !== undefined && listedAt > since;
    });

    if (deleted.length > 0) options.remove(deleted);
    if (deleted.length < missing.length && refetchedFor !== listedAt) {
      refetchedFor = listedAt;
      invalidateTags();
    }
  });
}
