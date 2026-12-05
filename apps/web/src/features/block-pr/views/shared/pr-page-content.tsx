import { ScrollArea } from '@core/component/ScrollArea';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { cn, Layer } from '@ui';
import {
  type Accessor,
  createEffect,
  createSignal,
  type JSX,
  on,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import {
  PR_HEADER_FALLBACK_HEIGHT,
  prSlimBarVisible,
} from '../../primitives/pr-page-state';
import { PrStatusFade, prStatusFadeState } from './pr-header';

/** One background and vertical scroll owner for both PR tabs. */
export function PrPageContent(props: {
  tab: 'overview' | 'changes';
  header: JSX.Element;
  page?: PrPageReadModel;
  tabs: (scrolled: Accessor<boolean>, scrollToTop: () => void) => JSX.Element;
  children: JSX.Element;
  contentClass?: string;
  scrollerRef: (element: HTMLDivElement) => void;
  bandRef?: (element: HTMLDivElement) => void;
}) {
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [header, setHeader] = createSignal<HTMLDivElement>();
  const [tabs, setTabs] = createSignal<HTMLDivElement>();
  const [size, setSize] = createStore({
    page: 0,
    tabs: 0,
    header: 0,
    scrollTop: 0,
  });
  const positions = { overview: 0, changes: 0 };
  createResizeObserver(scroller, (box) => setSize('page', box.height));
  createResizeObserver(tabs, (_box, element) =>
    setSize('tabs', element.getBoundingClientRect().height)
  );
  // Measure title/pills without the phone inset, which scrolls behind the islands.
  createResizeObserver(header, (_box, element) =>
    setSize('header', element.getBoundingClientRect().height)
  );
  const scrolled = () => prSlimBarVisible(size.scrollTop, size.header);
  const scrollToTop = () => {
    const reduced = window.matchMedia(
      '(prefers-reduced-motion: reduce)'
    ).matches;
    scroller()?.scrollTo({ top: 0, behavior: reduced ? 'instant' : 'smooth' });
  };
  // Restore the page DOM, not a second nested scroller, when tabs change.
  createEffect(
    on(
      () => props.tab,
      (tab) => {
        const element = scroller();
        if (element) {
          element.scrollTop = positions[tab];
          setSize('scrollTop', element.scrollTop);
        }
      }
    )
  );
  return (
    <ScrollArea.Root class="flex-1">
      <ScrollArea.Viewport
        ref={(element) => {
          setScroller(element);
          props.scrollerRef(element);
        }}
        class="pr-status-tint group/pr-scroll relative isolate bg-panel"
        data-pr-status={prStatusFadeState(props.page)}
        style={{
          '--pr-tint-pin-offset': `${size.header > 0 ? size.header : PR_HEADER_FALLBACK_HEIGHT}px`,
          '--pr-page-height': `${size.page}px`,
          '--pr-tabs-height': `${size.tabs}px`,
          '--pr-tabs-offset':
            'calc(var(--pr-header-inset, 0px) + var(--pr-tabs-height))',
        }}
        onScroll={(event) => {
          if (event.target !== event.currentTarget) return;
          positions[props.tab] = event.currentTarget.scrollTop;
          setSize('scrollTop', event.currentTarget.scrollTop);
        }}
      >
        {/* Cap page paint within short panes without clipping its negative-top extension. */}
        <div class="relative min-h-full">
          <PrStatusFade />
          <div
            ref={(element) => props.bandRef?.(element)}
            class="relative w-full pt-[var(--pr-header-inset,0px)]"
          >
            <div
              ref={setHeader}
              class="relative mx-auto w-full @min-[1441px]/pr-page:max-w-[1376px]"
            >
              {props.header}
            </div>
          </div>
          <div
            ref={setTabs}
            class="sticky top-[var(--pr-header-inset,0px)] z-20"
          >
            {props.tabs(scrolled, scrollToTop)}
          </div>
          <div
            aria-hidden="true"
            class="h-0 not-touch:@min-[720px]/pr-page:h-1 not-touch:@min-[1224px]/pr-page:h-2 not-touch:@min-[1441px]/pr-page:h-3"
          />
          <Layer depth={1}>
            <div
              class={cn(
                'relative mx-auto min-h-[calc(var(--pr-page-height)-var(--pr-tabs-offset))] w-full @min-[1441px]/pr-page:max-w-[1376px]',
                props.contentClass
              )}
            >
              {props.children}
            </div>
          </Layer>
        </div>
      </ScrollArea.Viewport>
      <ScrollArea.Scrollbar class="z-30" />
    </ScrollArea.Root>
  );
}
