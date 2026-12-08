import { useActivityFeedFlag } from '@app/features/activity/use-activity-feed-flag';
import { useCustomersEntry } from '@app/features/crm/customers-entry';
import { useSuggestionsFlag } from '@app/features/suggestions/use-suggestions-flag';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import {
  ENABLE_CALLS,
  enablePasswords,
  enableTasksReviews,
  enableWhatsappLinked,
} from '@core/constant/featureFlags';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { type Accessor, createMemo } from 'solid-js';
import type { NavItemGates } from './nav-items';
import { useSidebarPrefs } from './use-sidebar-prefs';

/**
 * Subscribes to feature flags so flags that resolve after mount reach the
 * rendered list. Shared by the sidebar's nav and the More menu so the two
 * agree about which apps exist.
 */
export function useNavItemGates(): Accessor<NavItemGates> {
  const suggestions = useSuggestionsFlag();
  const reviews = useFeatureFlag(enableTasksReviews);
  const activity = useActivityFeedFlag();
  const passwords = useFeatureFlag(enablePasswords);
  const team = useCurrentTeamQuery(() => passwords().enabled);
  const external = useFeatureFlag(enableWhatsappLinked);
  const customers = useCustomersEntry();
  const { prefs } = useSidebarPrefs();

  return createMemo(() => ({
    showForYou: suggestions(),
    showCustomers: customers(),
    showCalls: ENABLE_CALLS,
    showReviews: reviews().enabled,
    showActivity: activity(),
    // Passwords is a team vault: no team, no entry at all.
    showPasswords:
      passwords().enabled && team.isSuccess && Boolean(team.data?.team),
    showExternal: external().enabled,
    prefs: prefs(),
  }));
}
