import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableSlides } from '@core/constant/featureFlags';
import type { CanvasDocumentProps } from './CanvasDocument';

/**
 * Whether a canvas here offers decks (its Slides view, and importing Claude
 * decks), for {@link CanvasDocumentProps.decks}: undefined until PostHog
 * answers, so a canvas that opens on its slides waits rather than opening on
 * its board.
 */
export function useDecksOffered(): () => boolean | undefined {
  const flag = useFeatureFlag(enableSlides);
  return () => (flag().loading ? undefined : flag().enabled);
}
