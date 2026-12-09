import { useViewShell } from '@app/components/view-shell';
import { SidebarCreateHeader } from '@app/components/view-shell/SidebarCreateButton';
import { useInlinePreviewLayout } from '@app/components/view-shell/use-inline-preview-layout';
import { calendarSearch } from '@app/features/calendar-view/calendar-url';
import { ViewTour } from '@app/features/tours/ViewTour';
import { createSearchParams, SplitRouter } from '@app/lib/split-router';
import { TraceFlow } from '@app/observability/flow';
import { homeCalendarRoute } from '@app/routes/routes';
import { useGlobalBlockOrchestrator } from '@components/app/GlobalAppState';
import { PreviewFrame, PreviewPanel } from '@components/app/PreviewPanel';
import type { PreviewSelection } from '@components/app/previewTarget';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { SplitPanel } from '@components/app/split-panel';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { lazyNamed } from '@core/util/lazyNamed';
import { ListEntityMetadataQueryProvider } from '@entity';
import { Skeleton } from '@ui';
import { onMount, Show, Suspense } from 'solid-js';
import { HomeChatStart } from './components/HomeChatStart';
import { HomeList } from './components/HomeList';
import { HomeListLayout } from './components/HomeListLayout';
import { HomeListSkeleton } from './components/HomeListSkeleton';
import { HomeReturnBreadcrumb } from './components/HomeReturnBreadcrumb';
import { HomeSetupPromotion } from './components/HomeSetupPromotion';
import { HomeTabs } from './components/HomeTabs';
import { HomeViewLayout } from './components/HomeViewLayout';
import {
  type HomePreviewOptions,
  HomeViewProvider,
  useHomeView,
} from './home-view-context';
import { homeTour } from './tour';
import type { HomeViewStateOptions } from './types';

// The project detail is EntityDetail's own lazy chunk; fetching it alongside
// the preview keeps a first open to one round trip.
const HomeProjectPreview = lazyNamed(
  () =>
    Promise.all([
      import('./components/HomeProjectPreview'),
      import('@app/features/projects/project-entity-detail'),
    ]).then(([preview]) => preview),
  'HomeProjectPreview'
);

// The calendar grid (FullCalendar) only loads once Home's calendar route opens.
const CalendarView = lazyNamed(
  () => import('@app/features/calendar-view/calendar-view'),
  'CalendarView'
);

export type HomeViewProps = {
  /** Explicit navigation state. When present, it wins over entry restoration. */
  initialState?: HomeViewStateOptions;
};

function HomeFallback() {
  const { state } = useHomeView();
  return (
    <div class="mt-3 min-h-0 min-w-0 flex-1 overflow-hidden touch:mt-0 touch:pt-(--mobile-content-inset-top)">
      <HomeListSkeleton
        grouped={state.groupBy === 'date' && !state.search.trim()}
      />
    </div>
  );
}

function HomeListPane(props: {
  hasPreview: boolean;
  onPreviewEntityChange: (
    entity: PreviewSelection | undefined,
    options?: HomePreviewOptions
  ) => void;
  onNewChat: () => void;
}) {
  const shell = useViewShell();
  const showContent = () => {
    if (shell.aside.isOverlay()) shell.aside.collapse();
  };

  return (
    <HomeListLayout
      tabs={
        <Suspense fallback={<HomeTabsSkeleton />}>
          <HomeTabs />
        </Suspense>
      }
      onNewChat={() => {
        props.onNewChat();
        showContent();
      }}
      footer={<HomeSetupPromotion class="px-(--sidebar-gutter) py-2" />}
    >
      <ViewTour tour={homeTour} />
      <Suspense fallback={<HomeFallback />}>
        <TraceFlow name="home.list">
          <HomeList
            hasPreview={props.hasPreview}
            onPreviewEntityChange={props.onPreviewEntityChange}
            onPreviewActivate={showContent}
          />
        </TraceFlow>
      </Suspense>
    </HomeListLayout>
  );
}

function HomeViewRoot() {
  const inlinePreviewLayout = useInlinePreviewLayout();
  const panel = useSplitPanelOrThrow();
  const { previewTarget, calendarOpen, openPreview, closePreview } =
    useHomeView();

  const newChat = closePreview;
  const onPreviewEntityChange = (
    entity: PreviewSelection | undefined,
    options?: HomePreviewOptions
  ) => {
    if (entity) openPreview(entity, options);
    else closePreview();
  };

  // The touch nav item calls this "Notifications".
  onMount(() =>
    panel.handle.setDisplayName(isTouchDevice() ? 'Notifications' : 'Home')
  );

  return (
    <ListEntityMetadataQueryProvider>
      <StaticMarkdownContext>
        <SplitPanel.Root>
          <SplitPanel.Body>
            <HomeViewLayout
              inlinePreview={inlinePreviewLayout()}
              list={
                <Suspense fallback={<HomeListPaneSkeleton />}>
                  <HomeListPane
                    hasPreview={previewTarget() !== undefined || calendarOpen()}
                    onPreviewEntityChange={onPreviewEntityChange}
                    onNewChat={newChat}
                  />
                </Suspense>
              }
            >
              <Suspense fallback={<HomePreviewSkeleton />}>
                <SplitRouter.Outlet
                  fallback={() => (
                    <Show when={isTouchDevice()} fallback={<HomeChatStart />}>
                      <div class="flex min-h-0 flex-1 items-center justify-center px-6 text-center text-ink-muted">
                        Select a notification to open it here.
                      </div>
                    </Show>
                  )}
                />
              </Suspense>
            </HomeViewLayout>
          </SplitPanel.Body>
        </SplitPanel.Root>
      </StaticMarkdownContext>
    </ListEntityMetadataQueryProvider>
  );
}

function HomeTabsSkeleton() {
  return (
    <Skeleton.Root
      label="Loading Home tabs"
      class="flex h-10 min-w-0 flex-1 items-center gap-2"
    >
      <Skeleton.Box radius="full" class="h-8 w-16" />
      <Skeleton.Box radius="full" class="h-8 w-20" />
      <Skeleton.Box radius="full" class="h-8 w-16" />
    </Skeleton.Root>
  );
}

/** The list pane's header and rows, before the pane itself can render. */
function HomeListPaneSkeleton() {
  return (
    <div class="flex size-full min-h-0 flex-col">
      <Show when={!isTouchDevice()}>
        <SidebarCreateHeader
          title="Home"
          label="New chat"
          onCreate={() => {}}
        />
      </Show>
      <div class="mt-3 min-h-0 min-w-0 flex-1 overflow-hidden touch:mt-0 touch:pt-(--mobile-content-inset-top)">
        <HomeListSkeleton grouped />
      </div>
    </div>
  );
}

function HomePreviewSkeleton() {
  return <Skeleton.DocPage label="Loading preview" />;
}

/**
 * Home's frame while sign-in is confirmed: the view's layout, header, and list
 * skeleton. Home's persisted state and list query key on the user, so the view
 * itself waits for identity; the frame keeps the screen from going blank.
 */
export function HomePendingView() {
  const inlinePreviewLayout = useInlinePreviewLayout();
  return (
    <SplitPanel.Root>
      <SplitPanel.Body>
        <HomeViewLayout
          inlinePreview={inlinePreviewLayout()}
          list={<HomeListPaneSkeleton />}
        >
          <div class="size-full" />
        </HomeViewLayout>
      </SplitPanel.Body>
    </SplitPanel.Root>
  );
}

/** The Calendar view aimed at an event, inside Home's inline preview chrome. */
function HomeCalendarRouteContent() {
  const panel = useSplitPanelOrThrow();
  const { closePreview, calendarRefocus } = useHomeView();
  const [search] = createSearchParams(calendarSearch);

  return (
    <div class="flex size-full min-h-0">
      <PreviewFrame
        splitPanelContext={panel}
        headerLeading={<HomeReturnBreadcrumb onReturn={closePreview} />}
        hideHeader={!isTouchDevice()}
        locationKey={() => `${search.eventId}:${search.occurrenceKey}`}
      >
        <CalendarView
          route={homeCalendarRoute}
          refocus={calendarRefocus}
          headerLeading={
            <Show when={!isTouchDevice()}>
              <HomeReturnBreadcrumb onReturn={closePreview} />
            </Show>
          }
        />
      </PreviewFrame>
    </div>
  );
}

export function HomeCalendarRouteView() {
  return (
    <Suspense
      fallback={
        <Skeleton.CalendarGrid
          label="Loading calendar"
          dayCount={isTouchDevice() ? 1 : 7}
        />
      }
    >
      <HomeCalendarRouteContent />
    </Suspense>
  );
}

function HomeDetailRouteContent() {
  const panel = useSplitPanelOrThrow();
  const orchestrator = useGlobalBlockOrchestrator();
  const { previewTarget, previewNavigationRequest, closePreview } =
    useHomeView();

  return (
    <Suspense fallback={<HomePreviewSkeleton />}>
      <Show
        when={previewTarget()?.blockType === 'initiative'}
        fallback={
          <PreviewPanel
            target={previewTarget()}
            navigationRequest={previewNavigationRequest()}
            orchestrator={orchestrator}
            splitPanelContext={panel}
            headerLeading={<HomeReturnBreadcrumb onReturn={closePreview} />}
            onReturnToList={closePreview}
          />
        }
      >
        <HomeProjectPreview />
      </Show>
    </Suspense>
  );
}

export function HomeDetailRouteView() {
  return (
    <Suspense fallback={<HomePreviewSkeleton />}>
      <HomeDetailRouteContent />
    </Suspense>
  );
}

/** Composable heterogeneous Home built on the shared view and Soup primitives. */
export function HomeView(props: HomeViewProps) {
  return (
    <Suspense fallback={<HomePendingView />}>
      <HomeViewProvider initialState={props.initialState}>
        <HomeViewRoot />
      </HomeViewProvider>
    </Suspense>
  );
}
