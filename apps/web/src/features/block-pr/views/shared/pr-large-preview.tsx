import { useChanges } from '@app/features/changes/changes';
import type { ChangesController } from '@app/features/changes/primitives/create-changes';
import { Tabs } from '@ui';
import { createSignal } from 'solid-js';
import { PrChangesView } from './pr-changes';
import { PrTitleRow } from './pr-header';
import { PrPageContent } from './pr-page-content';
import { SamplePreview } from './pr-page-preview';
import { PrDescription, PrTimeline } from './pr-timeline';

// #region demo:large
/**
 * A 500-file pull request with a 5,000-line file and about 300 discussion
 * entries, composed like the routed page: one scroller owns both tabs, and
 * the hidden tab stays mounted. `ref` hands out the changes controller, so a
 * browser test can open a file at a line as a code link does.
 */
export function PrLargePreview(props: {
  ref?: (changes: ChangesController) => void;
}) {
  return (
    <SamplePreview scenario="large">
      {(page) => {
        const changes = useChanges();
        props.ref?.(changes);
        const { layout, review } = changes;
        const [scroller, setScroller] = createSignal<HTMLDivElement>();
        const openFile = (path: string) => {
          layout.open();
          review.activate(path);
        };
        return (
          <div class="flex h-[48rem] w-full flex-col overflow-hidden bg-panel @container/pr-page">
            <PrPageContent
              tab={layout.changesVisible() ? 'changes' : 'overview'}
              page={page()}
              scrollerRef={setScroller}
              header={
                <div class="px-6 pt-6 pb-4">
                  <PrTitleRow page={page()} onChecks={() => undefined} />
                </div>
              }
              tabs={() => (
                <div class="bg-panel px-6 py-2">
                  <Tabs
                    aria-label="Pull request tab"
                    value={layout.changesVisible() ? 'changes' : 'overview'}
                    onChange={(value) =>
                      value === 'changes' ? layout.open() : layout.close()
                    }
                    options={[
                      { value: 'overview', label: 'Overview' },
                      { value: 'changes', label: 'Changes' },
                    ]}
                  />
                </div>
              )}
            >
              <div classList={{ hidden: !layout.changesVisible() }}>
                <PrChangesView scroller={scroller()} />
              </div>
              <main
                class="px-6 pb-24"
                classList={{ hidden: layout.changesVisible() }}
              >
                <div class="w-full max-w-[680px]">
                  <PrDescription page={page()} />
                  <PrTimeline
                    page={page()}
                    onFile={openFile}
                    scroller={scroller()}
                  />
                </div>
              </main>
            </PrPageContent>
          </div>
        );
      }}
    </SamplePreview>
  );
}
// #endregion
