import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';

/**
 * A route's frame while its code loads, for routes without a view-accurate
 * `*-view-skeleton.tsx` yet. Shown at once: the pane around it is real chrome.
 */
export function RouteSkeleton() {
  return (
    <Skeleton.Pane
      label={t('common.loading')}
      delay={0}
      class="touch:pt-(--mobile-content-inset-top)"
    />
  );
}

/**
 * A child detail route while its code loads, so it suspends into its own
 * boundary instead of re-skeletoning the parent's list.
 */
export function RouteDetailSkeleton() {
  return (
    <Skeleton.Pane
      label={t('common.loading')}
      class="touch:pt-(--mobile-content-inset-top)"
    />
  );
}
