import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { Skeleton } from '@ui/components/Skeleton';
import {
  PrDetailsSkeleton,
  PrHeaderSkeleton,
  PrOverviewSkeleton,
  PrTabsSkeleton,
} from './shared/pr-overview-skeleton';
import {
  PR_HEADER_BAND_CLASS,
  PR_MAIN_COLUMN_CLASS,
  PR_PAGE_WIDTH_CLASS,
  PR_TABS_BAR_CLASS,
  PR_TABS_GAP_CLASS,
  PR_TABS_ROW_CLASS,
  PR_TABS_WIDTH_CLASS,
} from './shared/pr-page-classes';

/** The desktop page's top bar, header band, tab bar, Overview and Details. */
export function PrPageSkeleton() {
  return (
    <>
      <span class="flex h-10 shrink-0 items-center justify-between gap-2 px-2">
        <Skeleton.Breadcrumb />
        <ViewSkeleton.Control control={3} />
      </span>
      <div class="min-h-0 flex-1 overflow-hidden">
        <div class={PR_PAGE_WIDTH_CLASS}>
          <div class={PR_HEADER_BAND_CLASS}>
            <PrHeaderSkeleton metadataClass="pl-8.5" />
          </div>
        </div>
        <div class={PR_TABS_BAR_CLASS}>
          <div class={PR_TABS_WIDTH_CLASS}>
            <div class={PR_TABS_ROW_CLASS}>
              <PrTabsSkeleton />
            </div>
          </div>
        </div>
        <div aria-hidden="true" class={PR_TABS_GAP_CLASS} />
        <div class={PR_PAGE_WIDTH_CLASS}>
          <div class="flex min-w-0">
            <div class={PR_MAIN_COLUMN_CLASS}>
              <div class="w-full max-w-170">
                <PrOverviewSkeleton />
              </div>
            </div>
            <div class="hidden w-90 shrink-0 @min-[1224px]/pr-page:block">
              <PrDetailsSkeleton />
            </div>
          </div>
        </div>
      </div>
    </>
  );
}
