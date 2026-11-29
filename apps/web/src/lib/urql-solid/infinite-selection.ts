import type { CombinedError } from '@urql/core';
import {
  createReactiveSelection,
  type ReactiveSelection,
} from './reactive-selection';
import type { UrqlInfiniteData } from './types';

type Select<PageData, PageParam, SelectedData> =
  | ((data: UrqlInfiniteData<PageData, PageParam>) => SelectedData)
  | undefined;

type SelectionCache<PageData, PageParam, SelectedData> = {
  pages: readonly PageData[];
  pageParams: readonly PageParam[];
  select: Select<PageData, PageParam, SelectedData>;
  previousData: SelectedData | undefined;
  selection: ReactiveSelection<SelectedData>;
};

type Selected<SelectedData> = {
  data: SelectedData | undefined;
  error: CombinedError | null;
};

function sameReferences<T>(left: readonly T[], right: readonly T[]): boolean {
  return (
    left.length === right.length &&
    left.every((value, index) => Object.is(value, right[index]))
  );
}

/**
 * A paged list's selected data. It keeps the selector's scope across
 * status-only emissions: live field dependencies invalidate the selection,
 * and call `changed`, even when its page references stay the same.
 */
export class InfiniteSelection<PageData, PageParam, SelectedData> {
  private cache: SelectionCache<PageData, PageParam, SelectedData> | undefined;
  private readonly changed: () => void;

  constructor(changed: () => void) {
    this.changed = changed;
  }

  derive(
    infiniteData: UrqlInfiniteData<PageData, PageParam>,
    select: Select<PageData, PageParam, SelectedData>,
    previousData: SelectedData | undefined
  ): Selected<SelectedData> {
    if (infiniteData.pages.length === 0) {
      this.cache?.selection.dispose();
      this.cache = undefined;
      return { data: previousData, error: null };
    }

    const cached = this.cache;
    if (
      cached !== undefined &&
      cached.select === select &&
      Object.is(cached.previousData, previousData) &&
      sameReferences(cached.pages, infiniteData.pages) &&
      sameReferences(cached.pageParams, infiniteData.pageParams)
    ) {
      return withPrevious(cached.selection.current(), previousData);
    }

    cached?.selection.dispose();
    const selection = createReactiveSelection(
      () => (select ? select(infiniteData) : (infiniteData as SelectedData)),
      this.changed
    );

    this.cache = {
      pages: infiniteData.pages,
      pageParams: infiniteData.pageParams,
      select,
      previousData,
      selection,
    };

    return withPrevious(selection.current(), previousData);
  }

  dispose(): void {
    this.cache?.selection.dispose();
  }
}

/** A selector that failed before it produced data leaves the previous data. */
function withPrevious<SelectedData>(
  selected: Selected<SelectedData>,
  previousData: SelectedData | undefined
): Selected<SelectedData> {
  return {
    ...selected,
    data:
      selected.error && selected.data === undefined
        ? previousData
        : selected.data,
  };
}
