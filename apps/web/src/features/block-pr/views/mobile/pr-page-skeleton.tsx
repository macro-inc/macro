import { isMobile } from '@core/mobile/isMobile';
import {
  PrHeaderSkeleton,
  PrOverviewSkeleton,
  PrTabsSkeleton,
} from '../shared/pr-overview-skeleton';

/** The phone pager's header, full-width tabs and in-flow Overview card. */
export function PrPageMobileSkeleton() {
  return (
    <div class="flex min-h-0 flex-1 flex-col overflow-hidden pt-(--mobile-content-inset-top)">
      <div class="px-(--mobile-chrome-gutter) pt-6 pb-3">
        <PrHeaderSkeleton />
      </div>
      <div class="px-(--mobile-chrome-gutter) pt-3 pb-2">
        <PrTabsSkeleton size="lg" fullWidth />
      </div>
      <div class="flex min-h-0 flex-1 flex-col">
        <PrOverviewSkeleton phone={isMobile()} />
      </div>
    </div>
  );
}
