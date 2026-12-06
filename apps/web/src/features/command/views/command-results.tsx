import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { CommandMenuEmptyState } from '@ui';
import { Skeleton, type SkeletonWidth } from '@ui/components/Skeleton';
import {
  createEffect,
  createSelector,
  createSignal,
  For,
  on,
  Show,
} from 'solid-js';
import { type VirtualizerHandle, VList } from 'virtua/solid';
import { CommandItem } from '../CommandItem';
import type { CommandMenuItem, PaginationControls } from '../useCommandItems';
import { createSearchingLine } from './searching-line';

const VIRTUAL_ITEM_HEIGHT = 40;
const LIST_PADDING = 16;
const MAX_LIST_HEIGHT = VIRTUAL_ITEM_HEIGHT * 8 + LIST_PADDING;
const LOAD_MORE_THRESHOLD = VIRTUAL_ITEM_HEIGHT * 3;
const EMPTY_STATE_HEIGHT = VIRTUAL_ITEM_HEIGHT * 1.5 + LIST_PADDING;
const SEARCHING_ROW_HEIGHT = 28;
const SKELETON_ROW_WIDTHS: readonly SkeletonWidth[] = [
  '3/5',
  '2/5',
  '1/2',
  '2/3',
  '1/3',
];
const SKELETON_HEIGHT =
  VIRTUAL_ITEM_HEIGHT * SKELETON_ROW_WIDTHS.length + LIST_PADDING;

type CommandResultsProps = {
  items: CommandMenuItem[];
  selectedIndex: number;
  onSelect: (item: CommandMenuItem, openInNewSplit: boolean) => void;
  onItemMouseMove: (index: number) => void;
  scrollSelectedIntoView: boolean;
  pagination?: PaginationControls;
  loading?: boolean;
  /** The typed search has not been answered yet, whatever is already listed. */
  searching?: boolean;
  label?: string;
};

/** The same result rows, virtualization, and pagination in the menu and embedded search. */
export function CommandResults(props: CommandResultsProps) {
  // Rows from faster sources can be listed while the search is still running;
  // a slow one says so below them instead of leaving the list looking final.
  const searchingLine = createSearchingLine(
    () => props.searching ?? false,
    () => props.items.length > 0
  );
  const height = () => {
    if (!props.items.length)
      return props.loading ? SKELETON_HEIGHT : EMPTY_STATE_HEIGHT;

    const rows = Math.min(
      MAX_LIST_HEIGHT,
      props.items.length * VIRTUAL_ITEM_HEIGHT + LIST_PADDING
    );
    return searchingLine.present() ? rows + SEARCHING_ROW_HEIGHT : rows;
  };
  return (
    <div
      role="listbox"
      aria-label={props.label ?? t('commandMenu.searchResults')}
      aria-busy={props.loading || props.searching || undefined}
      class="flex flex-col overflow-hidden transition-[height] duration-60 ease-out p-2"
      style={{ height: `${height()}px` }}
    >
      <Show
        when={props.items.length}
        fallback={
          <Show when={!props.loading} fallback={<CommandResultsSkeleton />}>
            <CommandMenuEmptyState>
              <span role="status">{t('commandMenu.noResultsFound')}</span>
            </CommandMenuEmptyState>
          </Show>
        }
      >
        <div class="min-h-0 flex-1">
          <VirtualizedCommandList {...props} />
        </div>
        <Show when={searchingLine.present()}>
          <p
            ref={searchingLine.fadeIn}
            role="status"
            class="flex h-7 shrink-0 items-center px-2 text-xs text-ink-muted"
          >
            {t('commandMenu.searching')}
          </p>
        </Show>
      </Show>
    </div>
  );
}

/** Result rows at the command row height while the first results load. */
function CommandResultsSkeleton() {
  return (
    <Skeleton.Root label={t('commandMenu.searching')} class="flex flex-col">
      <For each={SKELETON_ROW_WIDTHS}>
        {(width) => (
          <div class="flex h-10 items-center gap-2 px-2">
            <Skeleton.Box radius="sm" class="size-4" />
            <Skeleton.Line width={width} />
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

/** Virtualized command list component */
function VirtualizedCommandList(props: {
  items: CommandMenuItem[];
  selectedIndex: number;
  onSelect: (item: CommandMenuItem, openInNewSplit: boolean) => void;
  onItemMouseMove: (index: number) => void;
  scrollSelectedIntoView: boolean;
  pagination?: PaginationControls;
}) {
  const [virtualizerHandle, setVirtualizerHandle] =
    createSignal<VirtualizerHandle>();
  const [viewport, setViewport] = createSignal<HTMLDivElement>();

  const loadMoreNearEnd = () => {
    const pagination = props.pagination;
    const handle = virtualizerHandle();
    if (!handle || !pagination?.hasMore() || pagination.isLoadingMore()) return;
    // The list grows with its rows, and virtua measures its viewport a frame
    // or more later: read the element's own height, and again as it grows.
    const height = viewport()?.clientHeight ?? handle.viewportSize;
    const remaining = handle.scrollSize - handle.scrollOffset - height;
    if (remaining <= LOAD_MORE_THRESHOLD)
      fireAndForget(pagination.loadMore(), 'command-menu');
  };
  // A page that lands while the list is still growing is checked again once
  // it has grown, so an underfilled list keeps loading without a scroll.
  createResizeObserver(viewport, loadMoreNearEnd);

  createEffect(
    on(
      () => [
        virtualizerHandle(),
        props.items.length,
        props.pagination?.hasMore(),
        props.pagination?.isLoadingMore(),
      ],
      loadMoreNearEnd
    )
  );

  createEffect(() => {
    const index = props.selectedIndex;
    const handle = virtualizerHandle();
    if (
      !props.scrollSelectedIntoView ||
      index < 0 ||
      index >= props.items.length ||
      !handle
    ) {
      return;
    }
    // Skip when all items fit: scrolling would be a no-op at the final
    // container size, but during the height transition the container is
    // briefly clipped and scrollToIndex shifts scrollTop, hiding the search
    // row across category switches.
    if (props.items.length * VIRTUAL_ITEM_HEIGHT <= MAX_LIST_HEIGHT) {
      return;
    }
    handle.scrollToIndex(index, { align: 'nearest' });
  });

  const selector = createSelector(
    () => props.selectedIndex,
    (ndx, selected) => ndx === selected
  );

  return (
    <div ref={setViewport} class="h-full">
      <VList
        ref={setVirtualizerHandle}
        data={props.items}
        style={{ height: '100%' }}
        class="scrollbar-hidden"
        onScroll={loadMoreNearEnd}
      >
        {(item, index) => (
          <CommandItem
            item={item}
            index={index()}
            selected={selector(index())}
            onSelect={props.onSelect}
            onMouseMove={props.onItemMouseMove}
          />
        )}
      </VList>
    </div>
  );
}
