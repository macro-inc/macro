import { ScrollArea } from '@core/component/ScrollArea';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Layer } from '@ui';
import { createPager, Pager, PagerSwipeGestures } from '@ui/components/Pager';
import {
  type Accessor,
  batch,
  createEffect,
  createSignal,
  type JSX,
  on,
  Show,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { PrStatusFade, prStatusFadeState } from './pr-header';

export type PrPageTab = 'overview' | 'changes';
export type PrTabSelectionSource = 'tap' | 'gesture';
const PR_PAGE_ORDER: readonly PrPageTab[] = ['overview', 'changes'];

type PagerGeometry = {
  header?: number;
  band: number;
  tabs: number;
  viewport: number;
  bodies: Record<PrPageTab, number>;
  collapse: number;
  depths: Record<PrPageTab, number>;
};

/** One native scroller, a shared collapsing band, and independent body depths.
 * Pager owns horizontal input/motion; this controller only coordinates geometry.
 */
export function createPrMobilePager(options: {
  active: () => PrPageTab;
  enabled?: Accessor<boolean>;
  select: (tab: PrPageTab, source: PrTabSelectionSource) => void;
}) {
  const enabled = () => options.enabled?.() ?? true;
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [restoring, setRestoring] = createSignal(false);
  const [geometry, setGeometry] = createStore<PagerGeometry>({
    band: 0,
    tabs: 0,
    viewport: 0,
    bodies: { overview: 0, changes: 0 },
    collapse: 0,
    depths: { overview: 0, changes: 0 },
  });
  let previousTop = 0;
  let expectedTop: number | undefined;
  let restoreVersion = 0;
  let committing = false;
  let controlledPage = options.active();
  const collapse = () => Math.min(geometry.collapse, geometry.header ?? 0);
  const minimumBodyHeight = () =>
    Math.max(0, geometry.viewport - geometry.band + (geometry.header ?? 0));
  const depth = (tab: PrPageTab) => {
    const bodyHeight = Math.max(geometry.bodies[tab], minimumBodyHeight());
    const maximum = geometry.band + bodyHeight - geometry.viewport - collapse();
    return Math.max(0, Math.min(geometry.depths[tab], maximum));
  };
  const bodyOffset = (tab: PrPageTab) => depth(options.active()) - depth(tab);
  const visibleHeaderHeight = () => geometry.band - collapse();

  const restore = (tab: PrPageTab) => {
    const element = scroller();
    if (!element) return;
    const top = collapse() + depth(tab);
    // Grow the range before restoring. A destination can be deeper than the
    // source, including when the Solid update is inside a batched tab event.
    const viewport = pager.viewport();
    if (viewport) {
      const requiredHeight = geometry.viewport - geometry.band + top;
      viewport.style.height = `${Math.max(pagerHeight(), requiredHeight)}px`;
    }
    if (Math.abs(element.scrollTop - top) < 0.5) {
      if (Math.abs(previousTop - top) >= 0.5) {
        restoreVersion += 1;
        setRestoring(true);
        expectedTop = top;
      }
      previousTop = top;
      return;
    }
    restoreVersion += 1;
    setRestoring(true);
    element.scrollTop = top;
    previousTop = element.scrollTop;
    expectedTop = previousTop;
  };

  const pager = createPager<PrPageTab>({
    pageOrder: () => PR_PAGE_ORDER,
    activePage: options.active,
    canChangePage: (change) => change.source !== 'gesture' || enabled(),
    onPageChange: (tab, change) => {
      // Pager requires the controlled selection to change synchronously, before
      // its rail resets. Preserve collapse while rebasing the native scrollTop.
      committing = true;
      try {
        options.select(tab, change.source === 'gesture' ? 'gesture' : 'tap');
        restore(tab);
      } finally {
        committing = false;
      }
    },
  });
  createEffect(
    on(enabled, (current) => {
      if (!current) pager.cancel();
    })
  );
  const moving = () => pager.phase() !== 'idle';
  const pagerHeight = () => {
    let height = Math.max(
      minimumBodyHeight(),
      geometry.bodies[options.active()]
    );
    if (moving()) {
      for (const tab of PR_PAGE_ORDER) {
        height = Math.max(
          height,
          geometry.bodies[tab] + bodyOffset(tab),
          geometry.viewport - geometry.band + collapse() + depth(tab)
        );
      }
    }
    return height;
  };

  const onScroll = (event: Event & { currentTarget: HTMLDivElement }) => {
    const element = event.currentTarget;
    if (event.target !== element) return;
    const maximum = Math.max(0, element.scrollHeight - element.clientHeight);
    const top = Math.max(0, Math.min(element.scrollTop, maximum));
    if (expectedTop !== undefined && Math.abs(top - expectedTop) < 0.5) {
      expectedTop = undefined;
      previousTop = top;
      // Keep the imperative-scroll guard alive for other listeners on this event.
      const version = restoreVersion;
      queueMicrotask(() => {
        if (version === restoreVersion) setRestoring(false);
      });
      return;
    }
    expectedTop = undefined;
    setRestoring(false);
    if (moving()) {
      restore(options.active());
      return;
    }
    const delta = top - previousTop;
    previousTop = top;
    const tab = options.active();
    let nextCollapse = collapse();
    let nextDepth = depth(tab);
    if (delta >= 0) {
      const consumed = Math.min(delta, (geometry.header ?? 0) - nextCollapse);
      nextCollapse += consumed;
      nextDepth += delta - consumed;
    } else {
      const consumed = Math.min(-delta, nextDepth);
      nextDepth -= consumed;
      nextCollapse = Math.max(0, nextCollapse + delta + consumed);
    }
    batch(() => {
      setGeometry('collapse', nextCollapse);
      setGeometry('depths', tab, nextDepth);
    });
  };

  // These are imperative DOM restorations after route changes or measured
  // content/viewport changes, not a second source of controlled tab state.
  createEffect(
    on(
      [
        options.active,
        () => geometry.header,
        () => geometry.band,
        () => geometry.viewport,
        () => geometry.bodies.overview,
        () => geometry.bodies.changes,
      ],
      () => {
        const tab = options.active();
        if (tab !== controlledPage) {
          controlledPage = tab;
          if (moving() && !committing) pager.cancel();
        }
        restore(tab);
      }
    )
  );

  return {
    pager,
    enabled,
    scroller,
    setScroller,
    geometry,
    collapse,
    depth,
    bodyOffset,
    visibleHeaderHeight,
    contentScrolled: () => depth(options.active()) > 0,
    minimumBodyHeight,
    pagerHeight,
    moving,
    restoring,
    onScroll,
    measureLayout: (metrics: {
      header: number;
      band: number;
      tabs: number;
      viewport: number;
    }) => {
      const wasCollapsed =
        geometry.header !== undefined && collapse() >= geometry.header;
      batch(() => {
        setGeometry({
          ...metrics,
          collapse: wasCollapsed ? metrics.header : collapse(),
        });
        for (const tab of PR_PAGE_ORDER) setGeometry('depths', tab, depth(tab));
      });
    },
    measureBody: (tab: PrPageTab, height: number) =>
      batch(() => {
        setGeometry('bodies', tab, Math.max(0, height));
        setGeometry('depths', tab, depth(tab));
      }),
    select: (tab: PrPageTab) => pager.goTo(tab, { animate: enabled() }),
    collapseHeader: () => {
      setGeometry('collapse', geometry.header ?? 0);
      restore(options.active());
    },
  };
}

export type PrMobilePager = ReturnType<typeof createPrMobilePager>;

/** Phone-only paging keeps one native vertical scroller and one shared header.
 * Each body keeps its depth below the shared collapsing header, so restoring a
 * page never restores a conflicting title-band position.
 */
export function PrPagePager(props: {
  controller: PrMobilePager;
  page?: PrPageReadModel;
  header: JSX.Element;
  tabs: (collapsed: Accessor<boolean>) => JSX.Element;
  overview: JSX.Element;
  changes: JSX.Element;
  /** The phone Overview Card owns bottom clearance while it is mounted. */
  overviewInsetInside?: Accessor<boolean>;
  blocked: Accessor<boolean>;
  bandRef?: (element: HTMLDivElement) => void;
}) {
  const phone = props.controller;
  const [header, setHeader] = createSignal<HTMLDivElement>();
  const [band, setBand] = createSignal<HTMLDivElement>();
  const [tabs, setTabs] = createSignal<HTMLDivElement>();
  const [visibleHeader, setVisibleHeader] = createSignal<HTMLDivElement>();
  const [overview, setOverview] = createSignal<HTMLDivElement>();
  const [changes, setChanges] = createSignal<HTMLDivElement>();
  // Read one complete layout snapshot. Measuring title/tabs independently can
  // temporarily clamp a saved content depth against half-updated rotation data.
  createResizeObserver(
    () =>
      [phone.scroller(), header(), band(), tabs()].filter(
        (element): element is HTMLDivElement => element !== undefined
      ),
    () => {
      const title = header();
      const tabRow = tabs();
      const viewport = phone.scroller();
      const visible = visibleHeader();
      if (!title || !tabRow || !viewport || !visible) return;
      const headerHeight = title.getBoundingClientRect().height;
      const tabsHeight = tabRow.getBoundingClientRect().height;
      const viewportHeight = viewport.getBoundingClientRect().height;
      if (headerHeight === 0 || viewportHeight === 0) return;
      const inset =
        Number.parseFloat(getComputedStyle(visible).paddingTop) || 0;
      phone.measureLayout({
        header: headerHeight,
        tabs: tabsHeight,
        band: inset + headerHeight + tabsHeight,
        viewport: viewportHeight,
      });
    }
  );
  createResizeObserver(overview, (_box, element) =>
    phone.measureBody('overview', element.getBoundingClientRect().height)
  );
  createResizeObserver(changes, (_box, element) =>
    phone.measureBody('changes', element.getBoundingClientRect().height)
  );
  const collapsed = () =>
    phone.geometry.header !== undefined &&
    phone.collapse() >= phone.geometry.header;
  const pinned = () => collapsed() || phone.contentScrolled();
  const bodyStyle = (tab: 'overview' | 'changes'): JSX.CSSProperties => {
    const offset = phone.bodyOffset(tab);
    // Keep collapse travel in the Pager, not in a short Overview whose Card
    // already owns the bottom inset and must reach the visible viewport edge.
    const minimumHeight =
      tab === 'overview' && props.overviewInsetInside?.()
        ? Math.max(0, phone.geometry.viewport - phone.visibleHeaderHeight())
        : phone.minimumBodyHeight();
    return {
      transform: offset === 0 ? undefined : `translate3d(0, ${offset}px, 0)`,
      'min-height': `${minimumHeight}px`,
      // Sticky top compensates the incoming body's vertical translation;
      // the inset-owning Overview measures against the visible header.
      '--pr-tabs-offset': `${phone.visibleHeaderHeight() - offset}px`,
      '--pr-body-header-offset': `${phone.visibleHeaderHeight()}px`,
    };
  };
  return (
    <Pager.Root controller={phone.pager}>
      <ScrollArea.Root class="flex-1">
        <ScrollArea.Viewport
          ref={phone.setScroller}
          class="pr-status-tint group/pr-scroll relative isolate bg-panel [overflow-anchor:none]"
          classList={{ 'pr-status-tint--phone': phone.enabled() }}
          data-pr-status={prStatusFadeState(props.page)}
          style={{
            '--pr-tint-pin-offset': `${phone.geometry.header ?? 0}px`,
            'overflow-y': phone.moving() ? 'hidden' : 'auto',
            '--pr-page-height': `${phone.geometry.viewport}px`,
            '--pr-tabs-height': `${phone.geometry.tabs}px`,
          }}
          onScroll={phone.onScroll}
        >
          {/* Cap page paint within short panes without clipping its negative-top extension. */}
          <div class="relative min-h-full">
            <PrStatusFade />
            <div
              ref={(element) => {
                setBand(element);
                props.bandRef?.(element);
              }}
              class="pointer-events-none sticky top-0 z-20"
              style={{
                height:
                  phone.geometry.header === undefined
                    ? undefined
                    : `calc(var(--pr-header-inset, 0px) + ${phone.geometry.header + phone.geometry.tabs}px)`,
              }}
            >
              <div
                ref={setVisibleHeader}
                class="pointer-events-auto relative overflow-clip pt-[var(--pr-header-inset,0px)]"
                classList={{ 'bg-panel': pinned() }}
              >
                <Show when={pinned()}>
                  <PrStatusFade strip />
                </Show>
                <div
                  class="relative overflow-clip"
                  inert={collapsed()}
                  aria-hidden={collapsed()}
                  style={{
                    height:
                      phone.geometry.header === undefined
                        ? undefined
                        : `${phone.geometry.header - phone.collapse()}px`,
                  }}
                >
                  <div
                    ref={setHeader}
                    style={{ transform: `translateY(${-phone.collapse()}px)` }}
                  >
                    {props.header}
                  </div>
                </div>
                <div ref={setTabs} class="relative">
                  {props.tabs(collapsed)}
                </div>
              </div>
            </div>
            <Layer depth={1}>
              <Pager.Viewport
                style={{ height: `${phone.pagerHeight()}px`, overflow: 'clip' }}
              >
                <Pager.Page id="overview">
                  <div
                    ref={setOverview}
                    class="relative [--mobile-content-inset-top:0px]"
                    classList={{
                      'flex flex-col': phone.enabled(),
                      'pb-[var(--mobile-content-inset-bottom,var(--safe-bottom,0px))]':
                        !props.overviewInsetInside?.(),
                    }}
                    style={bodyStyle('overview')}
                  >
                    {props.overview}
                  </div>
                </Pager.Page>
                <Pager.Page id="changes">
                  <div
                    ref={setChanges}
                    class="relative [--mobile-content-inset-top:0px] pb-[var(--mobile-content-inset-bottom,var(--safe-bottom,0px))]"
                    style={bodyStyle('changes')}
                  >
                    {props.changes}
                  </div>
                </Pager.Page>
              </Pager.Viewport>
            </Layer>
          </div>
        </ScrollArea.Viewport>
        <ScrollArea.Scrollbar
          class="z-30"
          insets={{ start: phone.visibleHeaderHeight(), end: 0 }}
        />
      </ScrollArea.Root>
      <PagerSwipeGestures
        edgeInset={24}
        canStart={() => phone.enabled() && !props.blocked()}
      />
    </Pager.Root>
  );
}
