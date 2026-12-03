import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableArtifacts } from '@core/constant/featureFlags';
import { isTauri } from '@core/util/platform';
import type { Accessor } from 'solid-js';

/**
 * Whether Home widgets, and the actions that add them, show for the person:
 * artifacts are on for them (widgets started as artifacts' and roll out with
 * them) and this is the web app. The native apps are
 * left out until their webviews are known to load an artifact's frame: the
 * navigation plugin refuses any origin but the app's own, and WebKit asks it
 * about iframes too, so on iOS the frame is cancelled and opened in Safari.
 */
export function useHomeWidgetsAvailable(): Accessor<boolean> {
  const flag = useFeatureFlag(enableArtifacts);
  return () => flag().enabled && !isTauri();
}
