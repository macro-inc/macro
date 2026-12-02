import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableNotificationsFeed } from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { Accessor } from 'solid-js';

/**
 * Whether desktop Notifications shows its feed of cards beside the list:
 * `enable-notifications-feed` on, and not a touch device, where the list
 * alone is the view.
 */
export function useNotificationsFeedFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableNotificationsFeed);

  return () => flag().enabled && !isTouchDevice();
}
