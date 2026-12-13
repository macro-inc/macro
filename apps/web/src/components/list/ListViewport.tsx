import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, type JSX, Suspense } from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';
import { StickyVirtualizer } from './StickyVirtualizer';

/** Shared virtual row engine for unified lists. Controllers own focus and paging. */
export function ListViewport<T>(props: {
  items: readonly T[];
  focusedIndex: number;
  ref?: (handle?: VirtualizerHandle) => void;
  viewportRef?: (element: HTMLDivElement) => void;
  onScroll?: () => void;
  isSticky?: (item: T) => boolean;
  /** A host scroller can place its own summary and pinned chrome before the rows. */
  scrollContainer?: HTMLElement;
  scrollStart?: number;
  stickyInset?: number;
  /**
   * Stays at the top of this list's own scroller while the rows scroll under
   * it, and scrolls sideways with them. It needs its own opaque background.
   */
  pinnedStart?: JSX.Element;
  /** Scrolls above the rows, outside them, so list focus skips it. */
  start?: JSX.Element;
  /** Reserve floating touch chrome inside this list's own scroller. */
  touchInset?: boolean;
  /** Gets each drawn row's element, as when a host animates rows. */
  rowRef?: (element: HTMLDivElement, item: T) => void;
  children: (item: T) => JSX.Element;
}) {
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const [pinned, setPinned] = createSignal<HTMLDivElement>();
  const pinnedSize = createElementSize(pinned);
  const [start, setStart] = createSignal<HTMLDivElement>();
  const startSize = createElementSize(start);
  const [inset, setInset] = createSignal<HTMLDivElement>();
  const insetSize = createElementSize(inset);
  return (
    <div
      ref={(element) => {
        setViewport(element);
        if (!props.scrollContainer) props.viewportRef?.(element);
      }}
      // A list that scrolls itself: its feature's CSS can widen the rows.
      data-list-viewport={props.scrollContainer ? undefined : ''}
      class={
        props.scrollContainer
          ? 'min-w-0'
          : 'min-h-0 flex-1 overflow-auto overscroll-none'
      }
    >
      <div ref={setPinned} class="sticky top-0 z-2">
        {props.pinnedStart}
      </div>
      <div ref={setStart}>
        <div
          ref={setInset}
          aria-hidden
          class={
            props.touchInset
              ? 'h-0 touch:h-(--mobile-content-inset-top)'
              : 'h-0'
          }
        />
        {props.start}
      </div>
      <Suspense fallback={<Skeleton.List label={t('common.loading')} />}>
        <StickyVirtualizer
          ref={props.ref}
          data={props.items}
          isSticky={isTouchDevice() ? undefined : props.isSticky}
          scrollRef={props.scrollContainer ?? viewport()}
          startMargin={
            (props.scrollStart ?? 0) +
            (pinnedSize.height ?? 0) +
            (startSize.height ?? 0)
          }
          stickyInset={
            (props.stickyInset ?? insetSize.height ?? 0) +
            (pinnedSize.height ?? 0)
          }
          bufferSize={240}
          itemSize={44}
          keepMounted={
            props.focusedIndex >= 0 ? [props.focusedIndex] : undefined
          }
          onScroll={props.onScroll}
        >
          {(row) => (
            <div ref={(element) => props.rowRef?.(element, row)}>
              {props.children(row)}
            </div>
          )}
        </StickyVirtualizer>
      </Suspense>
      {props.touchInset && !props.scrollContainer && (
        <div
          aria-hidden
          class="h-0 touch:h-[calc(max(var(--safe-bottom,0px),var(--mobile-content-inset-bottom,0px))+16px)]"
        />
      )}
    </div>
  );
}
