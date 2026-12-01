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

/**
 * What a selection reads from its list, each at the moment it needs it: the
 * selector is not read while there are no pages, and the previous data is
 * read again after the selector ran, which can change it.
 */
type SelectionInputs<PageData, PageParam, SelectedData> = {
  select: () => Select<PageData, PageParam, SelectedData>;
  previousData: () => SelectedData | undefined;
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
  private readonly inputs: SelectionInputs<PageData, PageParam, SelectedData>;
  private readonly changed: () => void;

  constructor(
    inputs: SelectionInputs<PageData, PageParam, SelectedData>,
    changed: () => void
  ) {
    this.inputs = inputs;
    this.changed = changed;
  }

  derive(
    infiniteData: UrqlInfiniteData<PageData, PageParam>
  ): Selected<SelectedData> {
    const { previousData } = this.inputs;
    if (infiniteData.pages.length === 0) {
      this.cache?.selection.dispose();
      this.cache = undefined;
      return { data: previousData(), error: null };
    }

    const select = this.inputs.select();
    const cached = this.cache;
    if (
      cached !== undefined &&
      cached.select === select &&
      Object.is(cached.previousData, previousData()) &&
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
      previousData: previousData(),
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
  previousData: () => SelectedData | undefined
): Selected<SelectedData> {
  return {
    ...selected,
    data:
      selected.error && selected.data === undefined
        ? previousData()
        : selected.data,
  };
}
