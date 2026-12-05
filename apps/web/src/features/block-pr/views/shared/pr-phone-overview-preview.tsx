import { useChanges } from '@app/features/changes/changes';
import { fireAndForget } from '@core/util/fireAndForget';
import { PrChangesView } from './pr-changes';
import { PrMetadataPills, PrTitleRow } from './pr-header';
import { PrMergeBox } from './pr-merge-box';
import { createPrMobilePager, PrPagePager } from './pr-page-pager';
import { SamplePreview } from './pr-page-preview';
import { PrTabs } from './pr-tabs';
import { PrDescription, PrTimeline } from './pr-timeline';

/** The phone Overview owns the bottom clearance inside its last in-flow Card. */
export function PrPhoneOverviewPreview() {
  return (
    <SamplePreview scenario="author-ready" reviewWrites={false}>
      {(page) => {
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
              page={page()}
              blocked={() => false}
              overviewInsetInside={() => true}
              header={
                <div class="flex flex-col gap-4 px-(--mobile-chrome-gutter) pt-6 pb-3">
                  <PrTitleRow page={page()} onChecks={() => undefined} />
                  <PrMetadataPills page={page()} onTask={() => undefined} />
                </div>
              }
              tabs={() => (
                <div class="px-(--mobile-chrome-gutter) pt-3 pb-2">
                  <PrTabs
                    fullWidth
                    size="lg"
                    onSelect={(tab) =>
                      fireAndForget(phone.select(tab), 'pr-gallery-phone-tab')
                    }
                  />
                </div>
              )}
              overview={
                <div class="flex min-h-0 w-full flex-1 flex-col">
                  <div class="px-(--mobile-chrome-gutter)">
                    <PrDescription page={page()} />
                    <PrTimeline page={page()} onFile={() => undefined} />
                  </div>
                  <div class="mt-auto w-full">
                    <PrMergeBox page={page()} phone />
                  </div>
                </div>
              }
              changes={
                <PrChangesView
                  scroller={phone.scroller()}
                  showTree={false}
                  showControls={false}
                  showDiffStyle={false}
                  contentClass="px-(--mobile-chrome-gutter) pb-6"
                />
              }
            />
          </div>
        );
      }}
    </SamplePreview>
  );
}
