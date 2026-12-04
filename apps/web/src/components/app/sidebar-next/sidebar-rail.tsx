import {
  RailArtifactPins,
  useArtifactGalleryEntry,
  useRailArtifactPins,
} from '@app/features/block-artifact/components/rail-pins';
import { useCalendarPreferences } from '@app/features/calendar/utils/preferences';
import { useHasActiveChannelsCall } from '@app/features/channels-view/use-has-active-call';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { globalSplitManager } from '@app/signal/splitLayout';
import { navigateToSidebarView } from '@components/app/app-sidebar/sidebar';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { enableTimeTracking } from '@core/constant/featureFlags';
import {
  appNavigationAttribute,
  hotkeyScopeNeutralAttribute,
} from '@core/dom-selectors';
import { lazyNamed } from '@core/util/lazyNamed';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import {
  createMemo,
  createSignal,
  For,
  Match,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { useNavigationUnread } from '../use-navigation-unread';
import { SidebarRailCreateButton } from './create-button';
import { FooterActions } from './footer-actions';
import { ListNav, type ListNavProps } from './list-nav';
import { MoreMenu } from './more-menu';
import { visibleNavItems } from './nav-items';
import { useNextMeetingBadge } from './queries/use-next-meeting-badge';
import { railNavFitCount } from './rail-fit';
import { ReturnToCallButton } from './return-to-call-button';
import { SearchRailButton } from './search-bar-button';
import { useNavItemGates } from './use-nav-item-gates';

const RunningTimerRail = lazyNamed(
  () => import('../../../features/time-tracking/running-timer-indicator'),
  'RunningTimerRail'
);

function ChannelsListNav(props: Omit<ListNavProps, 'activeCall'>) {
  const hasActiveCall = useHasActiveChannelsCall();
  return <ListNav {...props} activeCall={hasActiveCall()} />;
}

function CalendarListNav(props: Omit<ListNavProps, 'badge'>) {
  const badge = useNextMeetingBadge();
  return <ListNav {...props} badge={badge()?.label} />;
}

/**
 * The app sidebar: a single always-narrow column of 40px icon buttons, labels
 * in tooltips.
 *
 * Always narrow by design — there is no slim mode or hover-peek overlay.
 * `cmd+.` toggles navigation in the active workspace. The `g`-prefixed
 * nav shortcuts are registered by `GoToHotkeys`, which `Layout` mounts
 * separately. Each button's tooltip carries its shortcut, and after `g` is
 * pressed each button shows its destination key in a corner badge.
 *
 * Buttons that don't fit the window's height move into the More menu, so the
 * rail never cuts one in half.
 */
export const SidebarRail = () => {
  const gates = useNavItemGates();
  const timeTrackingFlag = useFeatureFlag(enableTimeTracking);
  const analytics = useAnalytics();
  const layout = useSplitLayout();
  const unread = useNavigationUnread();
  const [calendarPreferences] = useCalendarPreferences();
  const artifactPins = useRailArtifactPins();
  const artifactGallery = useArtifactGalleryEntry();

  // The nav and the spacer under More share the rail's free height: the
  // spacer (flex-basis 0) only takes what the nav leaves, and an overflowing
  // nav shrinks to what is left. Their sum is the room for nav buttons however
  // many are shown, so re-measure when either resizes (window height, footer
  // buttons appearing). Buttons past what fits go to the More menu.
  let nav: HTMLElement | undefined;
  let spacer: HTMLDivElement | undefined;
  const [fitCount, setFitCount] = createSignal(Number.POSITIVE_INFINITY);
  createResizeObserver(
    () => [nav, spacer],
    () => {
      if (!nav || !spacer) return;
      const room =
        nav.getBoundingClientRect().height +
        spacer.getBoundingClientRect().height;
      setFitCount(railNavFitCount(room));
    }
  );
  // Memoized so a fit change only re-slices: Home is rebuilt on every call,
  // and a new object would remount its button.
  const navItems = createMemo(() => visibleNavItems(gates()));
  const railItems = () => navItems().slice(0, fitCount());
  const overflowItems = () => navItems().slice(fitCount());

  const _openHome = (event: MouseEvent) => {
    if (event.button !== 0) return;
    event.preventDefault();
    analytics.track('sidebar_click', { view: 'home' });
    navigateToSidebarView({
      viewId: 'home',
      shiftKey: event.shiftKey,
      openWithSplit: layout.openWithSplit,
      referredFrom: 'sidebar',
    });
    globalSplitManager()?.returnFocus();
  };

  return (
    <div
      {...hotkeyScopeNeutralAttribute}
      data-ui="sidebar-rail"
      class="relative flex h-full w-14 shrink-0 flex-col items-center gap-1 overflow-hidden bg-page px-2 pb-3 pt-2"
    >
      <SidebarRailCreateButton />
      <SearchRailButton />

      <nav
        ref={nav}
        {...appNavigationAttribute}
        class="min-h-0 overflow-y-auto pt-4"
      >
        <ul class="flex flex-col items-center gap-1">
          <For each={railItems()}>
            {(item) => (
              <li class="flex">
                <Switch
                  fallback={
                    <ListNav
                      item={item}
                      unread={unread.has(item.id)}
                      unreadCount={unread.count(item.id)}
                    />
                  }
                >
                  <Match when={item.id === 'channels'}>
                    <Suspense
                      fallback={
                        <ListNav
                          item={item}
                          unread={unread.has(item.id)}
                          unreadCount={unread.count(item.id)}
                        />
                      }
                    >
                      <ChannelsListNav
                        item={item}
                        unread={unread.has(item.id)}
                        unreadCount={unread.count(item.id)}
                      />
                    </Suspense>
                  </Match>
                  <Match
                    when={
                      item.id === 'calendar' &&
                      calendarPreferences.showNextMeetingBadge
                    }
                  >
                    <Suspense fallback={<ListNav item={item} />}>
                      <CalendarListNav item={item} />
                    </Suspense>
                  </Match>
                </Switch>
              </li>
            )}
          </For>
        </ul>
      </nav>

      <MoreMenu gates={gates()} overflowItems={overflowItems()} />

      <RailArtifactPins pins={artifactPins()} gallery={artifactGallery()} />

      <div ref={spacer} class="min-h-0 flex-1" />

      <ReturnToCallButton />
      <Show when={timeTrackingFlag().enabled}>
        <Suspense>
          <RunningTimerRail />
        </Suspense>
      </Show>
      <FooterActions />
    </div>
  );
};
