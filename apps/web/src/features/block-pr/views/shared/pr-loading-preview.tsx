import { useChanges } from '@app/features/changes/changes';
import { fireAndForget } from '@core/util/fireAndForget';
import { Layer } from '@ui';
import { Show } from 'solid-js';
import { PrSlimBar } from '../pr-slim-bar';
import { PrChangesSkeleton } from './pr-changes-skeleton';
import {
  PrDetailsSkeleton,
  PrHeaderSkeleton,
  PrOverviewSkeleton,
} from './pr-overview-skeleton';
import { PrPageContent } from './pr-page-content';
import { createPrMobilePager, PrPagePager } from './pr-page-pager';
import { PrTabs } from './pr-tabs';

/** Isolated loading geometry uses the real scroll, header and content frame. */
export function PrOverviewLoadingPreview() {
  const { layout } = useChanges();
  const tab = () => (layout.changesVisible() ? 'changes' : 'overview');
  return (
    <div class="relative flex h-[44rem] w-full flex-col overflow-hidden @container/pr-page [--pr-header-inset:0px]">
      <PrPageContent
        tab={tab()}
        scrollerRef={() => undefined}
        header={
          <div class="flex flex-col gap-4 px-6 pb-3 pt-5 not-touch:@min-[720px]/pr-page:pt-6 not-touch:@min-[1224px]/pr-page:pt-7 not-touch:@min-[1441px]/pr-page:pt-8 touch:px-(--mobile-chrome-gutter) touch:pt-6">
            <PrHeaderSkeleton metadataClass="not-touch:pl-[34px]" />
          </div>
        }
        tabs={(scrolled, onScrollToTop) => (
          <PrSlimBar
            scrolled={scrolled()}
            changesVisible={layout.changesVisible()}
            onScrollToTop={onScrollToTop}
          />
        )}
      >
        <Show
          when={tab() === 'overview'}
          fallback={<PrChangesSkeleton contentClass="px-3 pb-6" />}
        >
          <div class="flex min-w-0">
            <main class="min-w-0 flex-1 px-4 pb-24 not-touch:@min-[720px]/pr-page:pl-[58px] not-touch:@min-[720px]/pr-page:pr-6 touch:px-(--mobile-chrome-gutter) touch:pb-6">
              <div class="w-full max-w-[680px]">
                <PrOverviewSkeleton />
              </div>
            </main>
            <aside class="hidden w-[360px] shrink-0 not-touch:@min-[1224px]/pr-page:block">
              <PrDetailsSkeleton />
            </aside>
          </div>
        </Show>
      </PrPageContent>
    </div>
  );
}

export function PrChangesLoadingPreview() {
  return (
    <Layer depth={1}>
      <div class="w-full bg-panel px-3 [--pr-page-height:40rem]">
        <PrChangesSkeleton contentClass="pb-6" />
      </div>
    </Layer>
  );
}

/** Phone loading keeps the loaded pager frame and the in-flow Overview Card. */
export function PrPhoneLoadingPreview() {
  const { layout } = useChanges();
  const phone = createPrMobilePager({
    active: () => (layout.changesVisible() ? 'changes' : 'overview'),
    select: (tab) => {
      if (tab === 'changes') layout.open();
      else layout.close();
    },
  });
  return (
    <div class="relative isolate flex h-[44rem] w-full max-w-[390px] flex-col overflow-hidden bg-panel @container/pr-page [--pr-header-inset:4rem]">
      <PrPagePager
        controller={phone}
        blocked={() => false}
        overviewInsetInside={() => true}
        header={
          <div class="px-(--mobile-chrome-gutter) pt-6 pb-3">
            <PrHeaderSkeleton />
          </div>
        }
        tabs={() => (
          <div class="px-(--mobile-chrome-gutter) pt-3 pb-2">
            <PrTabs
              fullWidth
              size="lg"
              onSelect={(tab) =>
                fireAndForget(phone.select(tab), 'pr-gallery-loading-tab')
              }
            />
          </div>
        )}
        overview={<PrOverviewSkeleton phone />}
        changes={
          <div class="px-(--mobile-chrome-gutter)">
            <PrChangesSkeleton contentClass="pb-6" />
          </div>
        }
      />
    </div>
  );
}
