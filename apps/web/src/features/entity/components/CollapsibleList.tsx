import ChevronDownIcon from '@icon/system/regular/caret-down.svg?component-solid';
import { cn } from '@ui';
import { createSignal, For, type JSX, Show } from 'solid-js';

interface ToggleButtonProps {
  hasMore: boolean;
  showAll: boolean;
  toggle: (e: MouseEvent) => void;
  getExpandTextFn: (count: number) => string;
  collapseText?: string;
  visibleCount: number;
  itemsLength: number;
}

function ToggleButton(props: ToggleButtonProps) {
  return (
    <Show when={props.hasMore}>
      <button
        type="button"
        class="w-full flex items-center gap-1 px-3 py-1.5 text-[0.6875rem] text-ink-muted/70 hover:text-ink-muted hover:bg-ink-muted/6"
        data-collapsible-toggle
        data-collapsible-state={props.showAll ? 'expanded' : 'collapsed'}
        onClick={props.toggle}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
        }}
      >
        <ChevronDownIcon
          class={cn('size-2.5', {
            'rotate-180': props.showAll,
          })}
        />
        <Show
          when={!props.showAll}
          fallback={props.collapseText ?? 'Show less'}
        >
          {props.getExpandTextFn(props.itemsLength - props.visibleCount)}
        </Show>
      </button>
    </Show>
  );
}

interface CollapsibleListProps<T> {
  items: T[];
  visibleCount?: number;
  children: (item: T, index?: number, count?: number) => JSX.Element;
  expandText?: (count: number) => string;
  /** The label folding the list again; a translated host passes its own. */
  collapseText?: string;
  togglePosition?: 'top' | 'bottom';
  /**
   * When set, the expanded/collapsed choice is kept under this key outside the
   * component instance. A consumer living inside a list row that virtua remounts
   * on data refetch (e.g. notification stacks) would otherwise reset to collapsed
   * on every remount. The new instance re-seeds from the user's last toggle.
   */
  persistKey?: string;
}

const persistedExpandState = new Map<string, boolean>();

/**
 * Generic collapsible list component
 * - Shows a limited number of items initially
 * - Provides "Show N more" / "Collapse" buttons
 * - Supports thread border for visual hierarchy
 *
 * NOTE: This component uses <For> which compares items by referential equality.
 * If items array is recreated with new object references on every render,
 * all children will remount. To prevent this, ensure stable object references
 * in the parent component using reconcile() or proper memoization.
 */
export function CollapsibleList<T>(props: CollapsibleListProps<T>) {
  const [showAll, setShowAll] = createSignal(
    props.persistKey !== undefined
      ? (persistedExpandState.get(props.persistKey) ?? false)
      : false
  );

  const visibleCount = () => props.visibleCount ?? 3;

  const visibleItems = () => {
    if (props.items.length <= visibleCount() || showAll()) {
      return props.items;
    }
    return props.items.slice(0, visibleCount());
  };

  const count = () => props.items.length;
  const hasMore = () => props.items.length > visibleCount();
  const position = () => props.togglePosition ?? 'top';

  const getExpandTextFn = () =>
    props.expandText ?? ((count: number) => `Show ${count} More`);

  // Let the virtualizer (virtua) handle scroll anchoring on item resize via
  // its built-in ACTION_ITEM_RESIZE logic and overflow-anchor: none. Manually
  // shifting scrollTop here fights that logic and causes the viewport to
  // drift across expand/collapse cycles.
  const toggle = (e: MouseEvent) => {
    e.stopPropagation();
    setShowAll((prev) => {
      const next = !prev;
      if (props.persistKey !== undefined) {
        persistedExpandState.set(props.persistKey, next);
      }
      return next;
    });
  };

  const toggleButtonProps = () => ({
    hasMore: hasMore(),
    showAll: showAll(),
    toggle,
    getExpandTextFn: getExpandTextFn(),
    collapseText: props.collapseText,
    visibleCount: visibleCount(),
    itemsLength: props.items.length,
  });

  return (
    <>
      <Show when={position() === 'top'}>
        <ToggleButton {...toggleButtonProps()} />
      </Show>
      <For each={visibleItems()}>
        {(child, index) => props.children(child, index(), count())}
      </For>
      <Show when={position() === 'bottom'}>
        <ToggleButton {...toggleButtonProps()} />
      </Show>
    </>
  );
}
