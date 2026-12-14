import { ViewShell } from '@app/components/view-shell';
import { getPreferredCalendarPeriodView } from '@app/features/calendar/calendar-preferences';
import {
  type CalendarPageId,
  type CalendarPagerContextValue,
  CalendarPagerValueProvider,
  useCalendarPager,
} from '@app/features/calendar/components/CalendarPagerContext';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { StagedCalendarPages } from '@app/features/calendar/components/StagedCalendarPages';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { useCalendarNavigation } from '@app/features/calendar/context/calendar-navigation-context';
import { createComposerPreviewNavigation } from '@app/features/calendar/core/composer-preview';
import type { ComposerRecovery } from '@app/features/calendar/core/composer-session';
import { CALENDAR_GRID_FULL_HEADER_WIDTH } from '@app/features/calendar/primitives/create-calendar-composer-pinning';
import { createVisiblePageLoad } from '@app/features/calendar/primitives/create-visible-page-load';
import { ViewTour } from '@app/features/tours/ViewTour';
import { t } from '@app/lib/i18n';
import { createSizeBreakpoints } from '@app/util/create-size-breakpoints';
import {
  useSplitDisplayName,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import { SplitPanel } from '@components/app/split-panel';
import {
  desktopPromptBottomInset,
  desktopPromptReach,
} from '@core/component/Toast/desktop-prompt-reach';
import { isMobile } from '@core/mobile/isMobile';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { useGraphqlCalendarHost } from '@queries/calendar/graphql/flag';
import { calendarCacheServed } from '@queries/calendar/graphql/readiness';
import { createEventListener } from '@solid-primitives/event-listener';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Layer } from '@ui';
import { SnapPager } from '@ui/components/SnapPager/SnapPager';
import { tourTarget } from '@ui/components/Tour';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  on,
  onCleanup,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { useCalendarOpening } from '../calendar-opening';
import { CalendarPeriodSkeleton } from '../calendar-view-skeleton';
import {
  CALENDAR_VIEWPORT_KEY,
  type CalendarViewportContext,
  CalendarViewportProvider,
  type CalendarViewportSnapshot,
  CalendarViewportSnapshotSchema,
} from '../context/calendar-viewport-context';
import { CALENDAR_TOUR, calendarTour } from '../tour';
import { AgendaContent } from '../views/agenda/AgendaContent';
import { AgendaSetup } from '../views/agenda/AgendaSetup';
import { CalendarPagePreloads } from '../views/CalendarPagePreloads';
import { CalendarWorkspaceNavigation } from '../views/CalendarWorkspaceNavigation';
import { CalendarComposerDock } from '../views/composer/CalendarComposerDock';
import { CalendarComposerHost } from '../views/composer/CalendarComposerHost';
import { MobileCalendarGridAxis } from '../views/mobile/calendar-grid-axis';
import { SelectedCalendarEvent } from '../views/SelectedCalendarEvent';
import { CalendarTaskMembershipProvider } from '../views/shared/calendar-tasks-list';
import { CalendarGridColumn } from './CalendarGridColumn';
import { CalendarSidebar } from './CalendarSidebar';
import { Header } from './Header';
import { Page } from './Page';
import { SetupStatus } from './SetupStatus';

/** One period's grid, starting beside what the active page shows by then. */
function CalendarPeriodPage(props: {
  id: CalendarPageId;
  useNarrowDayHeaders: boolean;
}) {
  const calendarPager = useCalendarPager();
  // Read once: FullCalendar takes its initial date only when it mounts.
  const initialDate = calendarPager.initialDateFor(props.id);
  const stage = useCalendarOpening();

  return (
    <Suspense
      fallback={
        <CalendarPeriodSkeleton period={getPreferredCalendarPeriodView()} />
      }
    >
      <Show
        when={stage() !== 'shell'}
        fallback={
          <CalendarPeriodSkeleton period={calendarPager.periodView()} />
        }
      >
        <Page
          id={props.id}
          initialDate={initialDate}
          useNarrowDayHeaders={props.useNarrowDayHeaders}
        />
      </Show>
    </Suspense>
  );
}

function CalendarPages() {
  const stage = useCalendarOpening();
  const calendarView = useCalendarView();
  const calendarPager = useCalendarPager();
  const calendarCacheHost = useGraphqlCalendarHost();
  // Until the visible page has loaded, nothing else loads: the hidden pages
  // and ranges wait, so opening the calendar reads one range.
  const visibleLoaded = createVisiblePageLoad({
    view: calendarPager.periodView,
    // Even a fresh cache hit must wait for the first grid to mount before
    // the deferred load check can release neighbors and range preloads.
    active: () => (stage() === 'grid' ? calendarPager.activeData() : undefined),
  });
  // On the phone apps every range crosses the native bridge, and a cache that
  // is still starting, or slow to fill, sends each range to the server too:
  // until it serves a viewport itself, only the visible page's neighbors load.
  const cacheServing = () => {
    const host = calendarCacheHost();
    return !isNativeMobilePlatform() || !host || calendarCacheServed(host);
  };
  const fixedTimeAxis = () =>
    isMobile() && calendarPager.periodView() !== 'dayGridMonth';

  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const viewportSize = createElementSize(viewport);
  const breakpoints = createSizeBreakpoints(
    () => viewportSize.width ?? undefined,
    {
      fullDayHeaders: { min: CALENDAR_GRID_FULL_HEADER_WIDTH },
    }
  );
  const useNarrowDayHeaders = () =>
    viewportSize.width !== null && !breakpoints.fullDayHeaders();
  const pageIsInert = (id: CalendarPageId) => {
    if (!calendarPager.isActive(id)) return true;
    if (isMobile() && calendarPager.periodView() === 'dayGridMonth')
      return false;
    return calendarPager.pager.phase() !== 'idle';
  };
  let resizeFrame: number | undefined;
  let previousPosition = calendarPager.pager.position();
  let animation: Animation | undefined;
  createEffect(() => {
    const position = calendarPager.pager.position();
    const nativeScrolling = calendarPager.pager.nativeScrolling();
    const direction = Math.sign(position - previousPosition);
    previousPosition = position;
    animation?.cancel();
    animation = undefined;
    const element = viewport();
    if (!direction || nativeScrolling || !element?.animate) return;
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
    animation = element.animate(
      [
        { transform: `translateX(${direction * 2}%)`, opacity: 0.75 },
        { transform: 'translateX(0)', opacity: 1 },
      ],
      { duration: 140, easing: 'ease-out' }
    );
  });

  createEffect(
    on(
      () => [viewportSize.width, viewportSize.height] as const,
      ([width, height]) => {
        if (width === null || height === null) return;
        if (resizeFrame !== undefined) cancelAnimationFrame(resizeFrame);
        resizeFrame = requestAnimationFrame(() => {
          resizeFrame = undefined;
          calendarPager.updateSize();
        });
      }
    )
  );

  onCleanup(() => {
    animation?.cancel();
    if (resizeFrame !== undefined) cancelAnimationFrame(resizeFrame);
  });

  return (
    <CalendarGridColumn
      syncing={calendarPager.activeData()?.isSyncing() ?? false}
      data={calendarPager.activeData()}
    >
      <CalendarPagePreloads ready={() => visibleLoaded() && cacheServing()} />
      <div
        ref={setViewport}
        class="relative flex min-w-0 min-h-0 flex-1 overflow-hidden"
        role="region"
        aria-label={t('calendar.periods')}
      >
        <Show when={fixedTimeAxis()}>
          <MobileCalendarGridAxis
            root={() => calendarPager.activePage()?.element()}
            viewport={viewport}
            paused={() => calendarPager.pager.phase() !== 'idle'}
          />
        </Show>
        <SnapPager.Viewport
          class="size-full min-w-0 min-h-0"
          style={{
            width: fixedTimeAxis()
              ? 'calc(100% - var(--calendar-phone-axis-width))'
              : undefined,
            'margin-left': fixedTimeAxis()
              ? 'var(--calendar-phone-axis-width)'
              : undefined,
          }}
        >
          <StagedCalendarPages
            inert={pageIsInert}
            paused={() => !visibleLoaded()}
            reach={() => (cacheServing() ? Number.POSITIVE_INFINITY : 1)}
          >
            {(id) => (
              <CalendarPeriodPage
                id={id}
                useNarrowDayHeaders={useNarrowDayHeaders()}
              />
            )}
          </StagedCalendarPages>
        </SnapPager.Viewport>
        <Show when={viewport()}>
          {(boundary) => (
            <SelectedCalendarEvent
              boundary={boundary()}
              anchor={calendarView.selectedEventAnchor}
              event={calendarView.selectedEvent}
              selection={calendarView.selectedEventKey}
              focusRequest={calendarView.selectedEventFocusRequest}
              timeFormat={() => calendarView.displaySettings.timeFormat}
              onClose={calendarView.closeEventDetails}
            />
          )}
        </Show>
        <SetupStatus data={calendarPager.activeData()} />
      </div>
    </CalendarGridColumn>
  );
}

function CalendarPageContent(props: {
  gridPager: Accessor<CalendarPagerContextValue | undefined>;
}) {
  const calendar = useCalendarView();
  const composerHost = useCalendarComposerHost();
  const boundarySize = createElementSize(() => composerHost?.boundary());
  const [windowVersion, setWindowVersion] = createSignal(0);
  createEventListener(
    () => window,
    'resize',
    () => setWindowVersion((value) => value + 1)
  );
  // Keep the desktop grid and agenda ending cleanly above any bottom-right
  // persistent prompt (e.g. Enable notifications) so no cell or drop target
  // sits under it. Measure the outer host rather than this node to avoid a
  // resize loop.
  const promptBottomMargin = () => {
    if (isMobile()) return undefined;
    const prompt = desktopPromptReach();
    if (prompt.bottom <= 0) return undefined;
    void boundarySize.width;
    void boundarySize.height;
    void windowVersion();
    const boundary = composerHost?.boundary()?.getBoundingClientRect();
    const inset = desktopPromptBottomInset({
      container: boundary ?? {
        left: 0,
        right: window.innerWidth,
        bottom: window.innerHeight,
      },
      viewport: { width: window.innerWidth, height: window.innerHeight },
      prompt,
      gap: 12,
    });
    return inset > 0 ? `${inset}px` : undefined;
  };
  return (
    <Layer offset={1}>
      <div
        ref={tourTarget(CALENDAR_TOUR.grid)}
        class="calendar-view-content flex min-w-0 min-h-0 flex-1 flex-col not-touch:m-3 not-touch:overflow-hidden not-touch:rounded-xl not-touch:bg-surface"
        classList={{
          'phone-month-content':
            isMobile() &&
            props.gridPager() !== undefined &&
            calendar.displaySettings.periodView === 'dayGridMonth',
        }}
        style={{ 'margin-bottom': promptBottomMargin() }}
      >
        <Show
          when={props.gridPager()}
          fallback={
            <div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
              <AgendaContent />
              <AgendaSetup />
            </div>
          }
        >
          {(pager) => (
            <CalendarPagerValueProvider value={pager()}>
              <SnapPager.Root controller={pager().pager}>
                <CalendarPages />
              </SnapPager.Root>
            </CalendarPagerValueProvider>
          )}
        </Show>
      </div>
    </Layer>
  );
}

function WorkspaceContent(props: {
  headerLeading?: JSX.Element;
  gridPager: Accessor<CalendarPagerContextValue | undefined>;
  claimPreviewNavigation: ReturnType<typeof createComposerPreviewNavigation>;
}) {
  const panel = useSplitPanelOrThrow();
  const composerHost = useCalendarComposerHost();
  const composerPinned = () => composerHost?.leftPanelPinned() ?? false;
  const navigation = useCalendarNavigation();
  const rangeReady = createMemo(() => Boolean(navigation.displayRange()));
  createEffect(
    on(
      () =>
        [
          composerHost?.previewOwner(),
          composerHost?.preview()?.start,
          rangeReady(),
        ] as const,
      ([owner, start, ready]) => {
        if (!owner || !start || !ready) return;
        const range = navigation.displayRange();
        if (!range || !props.claimPreviewNavigation(owner, start)) return;
        const date = new Date(start.length === 10 ? `${start}T00:00` : start);
        if (date < range.start || date >= range.end) navigation.gotoDate(date);
      }
    )
  );

  // An inline preview keeps its host's name.
  useSplitDisplayName(() => (panel.isInlinePreview ? undefined : 'Calendar'));

  return (
    <Switch>
      <Match when={panel.isInlinePreview}>
        <div class="flex size-full min-h-0 min-w-0 flex-col">
          <Header presentation="preview" leading={props.headerLeading} />
          <main class="flex min-h-0 flex-1">
            <CalendarComposerDock />
            <CalendarPageContent gridPager={props.gridPager} />
          </main>
        </div>
      </Match>
      <Match when={!panel.isInlinePreview}>
        <SplitPanel.Root>
          <SplitPanel.Body>
            <div class="flex size-full min-h-0 min-w-0">
              <CalendarComposerDock />
              <ViewShell.Root
                contentLayout="collection"
                asidePreferenceKey="calendar"
                resizable
                aside={
                  !isMobile() && composerPinned()
                    ? false
                    : { preserveDuringResize: false }
                }
                main={{ preferredWidth: 640 }}
                class="min-w-0 flex-1 !w-auto"
              >
                <ViewShell.Aside>
                  <CalendarSidebar />
                </ViewShell.Aside>
                <ViewShell.Main class="relative">
                  <Header presentation="workspace" />
                  <ViewTour tour={calendarTour} />
                  <ViewShell.Content class="flex min-h-0 flex-1">
                    <CalendarPageContent gridPager={props.gridPager} />
                  </ViewShell.Content>
                </ViewShell.Main>
              </ViewShell.Root>
            </div>
          </SplitPanel.Body>
        </SplitPanel.Root>
      </Match>
    </Switch>
  );
}

export function Workspace(props: {
  headerLeading?: JSX.Element;
  recovery?: ComposerRecovery;
}) {
  const calendarView = useCalendarView();
  const panel = useSplitPanelOrThrow();
  const stored = CalendarViewportSnapshotSchema.safeParse(
    panel.handle.currentEntryState()?.[CALENDAR_VIEWPORT_KEY]
  );
  const initial =
    !panel.isInlinePreview && stored.success ? stored.data : undefined;
  let carriedDate = initial ? new Date(initial.date) : new Date();
  let capture = (): CalendarViewportSnapshot => ({
    date: carriedDate.getTime(),
  });
  let restoring = true;
  const viewport: CalendarViewportContext = {
    get initial() {
      return restoring ? initial : undefined;
    },
    register(read) {
      restoring = false;
      capture = read;
      return () => {
        if (capture === read) capture = () => ({ date: carriedDate.getTime() });
      };
    },
  };
  if (!panel.isInlinePreview) {
    onCleanup(
      panel.handle.registerEntryStateCaptor(CALENDAR_VIEWPORT_KEY, () =>
        capture()
      )
    );
  }
  const claimPreviewNavigation = createComposerPreviewNavigation();

  return (
    <CalendarViewportProvider value={viewport}>
      <CalendarComposerHost recovery={props.recovery}>
        <CalendarWorkspaceNavigation
          periodView={() => calendarView.displaySettings.periodView}
          initialDate={carriedDate}
          onDateCarry={(next) => {
            carriedDate = next;
          }}
          showWeekends={() => calendarView.displaySettings.showWeekends}
          weekStartsOn={() => calendarView.displaySettings.weekStartsOn}
          onNavigate={calendarView.closeEventDetails}
          onViewChange={calendarView.setPeriodView}
        >
          {(active) => (
            <CalendarTaskMembershipProvider>
              <WorkspaceContent
                headerLeading={props.headerLeading}
                gridPager={active.gridPager}
                claimPreviewNavigation={claimPreviewNavigation}
              />
            </CalendarTaskMembershipProvider>
          )}
        </CalendarWorkspaceNavigation>
      </CalendarComposerHost>
    </CalendarViewportProvider>
  );
}
