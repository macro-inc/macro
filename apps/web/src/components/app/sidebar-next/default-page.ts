import { CALENDAR_VIEW_ID } from '@app/features/calendar-view/types';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import {
  ENABLE_CALLS,
  enableActivityFeed,
  enablePasswords,
  enableSuggestions,
  enableTasksReviews,
  enableUnifiedNotifications,
  enableWhatsappLinked,
  featureFlagAnswer,
  type RemoteFlag,
} from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  defaultNavItem,
  HOME_NAV_ITEM,
  type NavItemGates,
  type SidebarNextNavItem,
} from './nav-items';
import { loadSidebarPrefs, type SidebarPrefs } from './use-sidebar-prefs';

type FlagAnswer = (flag: RemoteFlag) => boolean | undefined;

/**
 * Which destinations the app may open to. A flag with no answer yet counts as
 * on, so a launch before flags load still opens the person's top item; a view
 * whose flag turns out off handles that as it does a typed URL. Customers and
 * the Passwords team vault wait on team data, and count as available the same
 * way.
 */
export function landingNavItemGates(
  answer: FlagAnswer
): Omit<NavItemGates, 'prefs'> {
  const notOff = (flag: RemoteFlag) => answer(flag) !== false;
  return {
    showNotifications: notOff(enableUnifiedNotifications),
    showForYou: notOff(enableSuggestions),
    showCustomers: true,
    showCalls: ENABLE_CALLS,
    showReviews: notOff(enableTasksReviews),
    showActivity: notOff(enableActivityFeed),
    showPasswords: notOff(enablePasswords),
    showExternal: notOff(enableWhatsappLinked),
  };
}

/** The default page for these preferences and flag answers. */
export function resolveDefaultPage(
  prefs: SidebarPrefs,
  answer: FlagAnswer
): SidebarNextNavItem {
  return defaultNavItem({ ...landingNavItemGates(answer), prefs });
}

/**
 * The default page, where the app opens (launch, sign-in, `/`, a new tab): the
 * top item on this device's sidebar, or Home. Read at the moment of use, so it
 * follows the latest saved preferences. Touch devices navigate with the
 * mobile dock, which has its own order, so they open Home.
 */
export function defaultPage(): SidebarNextNavItem {
  if (isTouchDevice()) return HOME_NAV_ITEM;
  return resolveDefaultPage(loadSidebarPrefs(), featureFlagAnswer);
}

/** The default page as a split's content: what a new split opens. */
export function defaultPageContent(): SplitContent {
  const page = defaultPage();
  return {
    type: 'component',
    id: page.id === 'calendar' ? CALENDAR_VIEW_ID : page.id,
    params: page.params,
  };
}
