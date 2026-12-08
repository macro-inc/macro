import { CallsView } from '@app/features/calls-view/views/calls-view';
import { MobileSearchResults } from '@app/features/command/mobile/MobileSearchResults';
import type { SearchOperatorBinding } from '@app/features/next-soup/core/search-operators';
import { ViewTour } from '@app/features/tours/ViewTour';
import { usePosthog } from '@app/lib/analytics/posthog';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  RedirectSplit,
  usePageViewTracking,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { useViewRestoration } from '@components/app/split-layout/view-restoration';
import { useUserContext } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import type { SetPredicatesInput } from './filters/filter-store/predicates-store';
import type { Query } from './filters/filter-store/types';
import { getViewPreset } from './sidebar/soup-filter-presets';
import { SoupListSkeleton } from './soup-view/soup-list-skeleton';
import { SoupView } from './soup-view/soup-view';
import { foldersTour } from './tour';
import { useRecentViewFlag } from './use-recent-view-flag';

function TrackedRecentView() {
  useViewRestoration();
  usePageViewTracking('recent');
  const preset = getViewPreset('recent');
  return (
    <SoupView
      viewName="Recent"
      initialFilters={preset?.filters}
      initialClientFilters={preset?.clientFilters}
      initialClientSort={['touched_at']}
      disableLocalSearch
    />
  );
}

export const RecentRouteView = withAuth(() => {
  const enabled = useRecentViewFlag();
  const posthog = usePosthog();
  return (
    <Show
      when={enabled()}
      fallback={
        <Show
          when={posthog.flagsLoaded()}
          fallback={
            <div class="flex size-full min-h-0 flex-col pt-12">
              <SoupListSkeleton label="Loading Recent" />
            </div>
          }
        >
          <RedirectSplit to={{ type: 'component', id: 'home' }} />
        </Show>
      }
    >
      <TrackedRecentView />
    </Show>
  );
});

export const CallsRouteView = withAuth(() => {
  useViewRestoration();
  usePageViewTracking('calls');
  return <CallsView />;
});

export const FoldersRouteView = withAuth(() => {
  useViewRestoration();
  usePageViewTracking('folders');
  const user = useUserContext();
  const preset = getViewPreset('folders', undefined, {
    userId: user.userId(),
    isTeamAdmin: false,
  });
  return (
    <SoupView
      viewName="Folders"
      initialFilters={preset?.filters}
      initialClientFilters={preset?.clientFilters}
      initialGroupBy={preset?.groupBy}
      tour={<ViewTour tour={foldersTour} />}
    />
  );
});

type SearchRouteViewParams = {
  initialQuery?: string;
  initialBindings?: SearchOperatorBinding[];
  initialFilters?: Query;
  initialClientFilters?: SetPredicatesInput<string>;
};

export const SearchRouteView = withAuth(() => {
  const panel = useSplitPanelOrThrow();
  const params = (): SearchRouteViewParams => {
    const content = panel.handle.content();
    return content.type === 'component'
      ? ((content.params ?? {}) as SearchRouteViewParams)
      : {};
  };
  usePageViewTracking('search');
  const preset = getViewPreset('search');
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <SoupView
          viewName="Search"
          initialFilters={params().initialFilters ?? preset?.filters}
          initialClientFilters={
            params().initialClientFilters ?? preset?.clientFilters
          }
          initialSearchText={params().initialQuery}
          initialSearchBindings={params().initialBindings}
        />
      }
    >
      <MobileSearchResults />
    </Show>
  );
});
