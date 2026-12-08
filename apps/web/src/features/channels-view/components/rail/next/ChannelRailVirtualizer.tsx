import type { ListScrollHandle } from '@app/components/list';
import { onElementConnect } from '@core/util/onElementConnect';
import { Key } from '@solid-primitives/keyed';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import {
  createVirtualizer,
  defaultRangeExtractor,
  measureElement,
  type Range,
} from '@tanstack/solid-virtual';
import {
  batch,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  on,
  onCleanup,
  onMount,
  Show,
  untrack,
} from 'solid-js';

/** Rows rendered past each edge of the viewport. */
export const CHANNEL_RAIL_OVERSCAN = 6;

export type ChannelRailVirtualizerHandle = ListScrollHandle & {
  visibleRange: () => { startIndex: number; endIndex: number } | undefined;
  scrollMetrics: () => { size: number; offset: number; viewport: number };
  getScrollOffsetForIndex: (
    ...args: Parameters<ListScrollHandle['scrollToIndex']>
  ) => number | undefined;
};

export function scrollChannelRailTargetIntoView(
  container: HTMLElement,
  target: HTMLElement,
  padding: number,
  targetShift = 0
) {
  const bounds = target.getBoundingClientRect();
  const viewport = container.getBoundingClientRect();
  const scale = viewport.height / container.offsetHeight || 1;
  const top = (bounds.top - viewport.top) / scale + targetShift;
  const bottom = (bounds.bottom - viewport.top) / scale + targetShift;
  const gap = Math.min(
    padding,
    Math.max(0, (container.clientHeight - bounds.height / scale) / 2)
  );

  let offset = 0;
  if (top < gap) {
    offset = top - gap;
  } else if (bottom > container.clientHeight - gap) {
    offset = bottom - container.clientHeight + gap;
  }

  container.scrollTo({
    top: container.scrollTop + offset,
    behavior: 'instant',
  });
}
type ChannelRailVirtualizerProps<K extends string> = {
  keys: readonly K[];
  scrollRoot: HTMLDivElement | undefined;
  scrollMargin?: number;
  scrollPadding?: number;
  estimateSize: number;
  overscan?: number;
  keepMounted?: readonly number[];
  ref?: (handle: ChannelRailVirtualizerHandle | undefined) => void;
  onRangeChange?: () => void;
  children: (key: K, start: () => number) => JSX.Element;
};

function VirtualRows<K extends string>(
  props: ChannelRailVirtualizerProps<K> & { scrollRoot: HTMLDivElement }
) {
  const [viewportHeight, setViewportHeight] = createSignal(
    props.scrollRoot.clientHeight
  );
  createResizeObserver(
    () => props.scrollRoot,
    () => setViewportHeight(props.scrollRoot.clientHeight)
  );
  const scrollPadding = () =>
    Math.min(
      props.scrollPadding ?? 0,
      Math.max(0, (viewportHeight() - props.estimateSize) / 2)
    );

  const unmeasured = new Set<string>();
  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    get count() {
      return props.keys.length;
    },
    get getItemKey() {
      const keys = props.keys;
      return (index: number) => keys[index];
    },
    getScrollElement: () => props.scrollRoot,
    estimateSize: () => props.estimateSize,
    // A transition updates these keys before it updates the rows on screen,
    // so a row can be measured at an index that now belongs to another key.
    // Keep that key's size instead of giving it this row's height, and read
    // the row from the DOM once it shows its own index again.
    measureElement: (element, entry, instance) => {
      const index = instance.indexFromElement(element);
      const key = instance.options.getItemKey(index);
      const shown = element.dataset.key;
      if (shown !== key) {
        if (shown !== undefined) unmeasured.add(shown);
        return instance.itemSizeCache.get(key) ?? props.estimateSize;
      }
      if (!entry && unmeasured.delete(key)) return element.offsetHeight;

      return measureElement(element, entry, instance);
    },
    initialOffset: () => props.scrollRoot.scrollTop,
    get scrollMargin() {
      return props.scrollMargin ?? 0;
    },
    get scrollPaddingStart() {
      return scrollPadding();
    },
    get scrollPaddingEnd() {
      return scrollPadding();
    },
    get overscan() {
      return props.overscan ?? CHANNEL_RAIL_OVERSCAN;
    },
    get rangeExtractor() {
      const retained = props.keepMounted ?? [];
      return (range: Range) => {
        const indexes = new Set(defaultRangeExtractor(range));

        for (const index of retained) {
          if (index >= 0 && index < range.count) indexes.add(index);
        }

        return [...indexes].sort((a, b) => a - b);
      };
    },
  });

  // TanStack reconciles its store by index; snapshot rows before keying by identity.
  const virtualRows = createMemo(() =>
    virtualizer.getVirtualItems().map((row) => ({ ...row }))
  );

  const handle: ChannelRailVirtualizerHandle = {
    scrollToIndex: (index, options) => {
      const align = options?.align;

      virtualizer.scrollToIndex(index, {
        align: !align || align === 'nearest' ? 'auto' : align,
        behavior: 'auto',
      });
    },
    getScrollOffsetForIndex: (index, options) => {
      const align = options?.align;
      return virtualizer.getOffsetForIndex(
        index,
        !align || align === 'nearest' ? 'auto' : align
      )?.[0];
    },
    visibleRange: () => {
      virtualizer.getVirtualItems();
      return virtualizer.range ?? undefined;
    },
    scrollMetrics: () => ({
      size: virtualizer.getTotalSize(),
      offset: props.scrollRoot.scrollTop,
      viewport: props.scrollRoot.clientHeight,
    }),
  };

  onMount(() => {
    props.ref?.(handle);
    props.onRangeChange?.();
  });

  onCleanup(() => props.ref?.(undefined));

  let rows: HTMLDivElement | undefined;
  // A row that resizes while a transition is pending is measured against the
  // pending keys: its resize is dropped when its index is past their end, and
  // later measurements without a resize reuse the cached size. Once the keys
  // are committed, read every attached row that shows its own key again: all
  // heights first, then every change in one batch.
  const remeasureShownRows = () => {
    if (!rows?.isConnected) return;

    const shown: { element: HTMLDivElement; index: number; height: number }[] =
      [];
    for (const element of rows.children) {
      if (!(element instanceof HTMLDivElement)) continue;

      const index = Number(element.dataset.index);
      if (element.dataset.key !== virtualizer.options.getItemKey(index)) {
        continue;
      }
      shown.push({ element, index, height: element.offsetHeight });
    }

    batch(() => {
      for (const { element, index, height } of shown) {
        const key = virtualizer.options.getItemKey(index);
        if (virtualizer.elementsCache.get(key) !== element) {
          virtualizer.measureElement(element);
        }
        if (virtualizer.itemSizeCache.get(key) !== height) {
          virtualizer.resizeItem(index, height);
        }
      }
    });
  };
  createEffect(
    on(
      () => props.keys,
      () => {
        if (!rows) return;
        onElementConnect(rows, () => queueMicrotask(remeasureShownRows));
      },
      { defer: true }
    )
  );

  createEffect(
    on(
      [
        () => virtualizer.getVirtualItems().map((row) => row.index),
        () => virtualizer.getTotalSize(),
      ],
      () => props.onRangeChange?.()
    )
  );

  return (
    <div
      ref={rows}
      class="relative w-full"
      style={{ height: `${virtualizer.getTotalSize()}px` }}
    >
      <Key each={virtualRows()} by="key">
        {(row) => {
          // The virtualizer's key, which can be ahead of props.keys during a transition.
          const key = untrack(() => row().key) as K;
          let element: HTMLDivElement | undefined;

          createEffect(
            on(
              () => row().index,
              (index) => {
                if (!element) return;

                element.dataset.index = String(index);
                // A transition that is redone leaves rows it built but never
                // attached. Measuring one would size its key at zero and stop
                // observing the attached row with that key, so measure a row
                // once it is attached.
                const row = element;
                onElementConnect(row, () => virtualizer.measureElement(row));
              }
            )
          );

          onCleanup(() => virtualizer.measureElement(null));

          return (
            <div
              ref={(node) => {
                element = node;
              }}
              data-index={row().index}
              data-key={key}
              class="absolute left-0 w-full"
              style={{
                top: `${row().start - (props.scrollMargin ?? 0)}px`,
              }}
            >
              {props.children(key, () => row().start)}
            </div>
          );
        }}
      </Key>
    </div>
  );
}

/** Observe only connected scroll roots, including roots attached after Suspense. */
export function ChannelRailVirtualizer<K extends string>(
  props: ChannelRailVirtualizerProps<K>
) {
  const [connectedRoot, setConnectedRoot] = createSignal<HTMLDivElement>();

  createEffect(
    on(
      () => props.scrollRoot,
      (root) => {
        setConnectedRoot(undefined);

        if (!root) return;

        let active = true;
        onCleanup(() => {
          active = false;
        });

        onElementConnect(root, () => {
          if (active) setConnectedRoot(root);
        });
      }
    )
  );

  // Until there is a root to scroll, hold the height the rows will take, so a
  // list that measures this one meanwhile places what follows where it stays.
  return (
    <Show
      when={connectedRoot()}
      keyed
      fallback={
        <div
          style={{ height: `${props.keys.length * props.estimateSize}px` }}
        />
      }
    >
      {(root) => <VirtualRows {...props} scrollRoot={root} />}
    </Show>
  );
}
