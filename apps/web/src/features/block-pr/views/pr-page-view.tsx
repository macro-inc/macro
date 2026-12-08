import { ViewBreadcrumbs } from '@app/components/view-shell';
import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { SidePanel } from '@components/app/side-panel';
import { SidePanelContext } from '@components/app/side-panel/context';
import { ScrollArea } from '@core/component/ScrollArea';
import * as Popover from '@kobalte/core/popover';
import { Button } from '@ui';
import { createSignal, Match, Show, Switch, useContext } from 'solid-js';
import { createStore } from 'solid-js/store';
import { Transition } from 'solid-transition-group';
import { PrStatusIcon } from '../component/PrStatus';
import { usePrPage } from '../context/pr-page-context';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import { PrChecksDialog } from '../pr-checks-dialog';
import { createPrPageLayout } from '../primitives/create-pr-page-layout';
import { prLifecycleStatus } from '../primitives/pr-page-state';
import { PrPageTopBar } from './pr-page-top-bar';
import { PrReviewIsland } from './pr-review-island';
import { PrSlimBar } from './pr-slim-bar';
import { PrBranchPopover } from './shared/pr-branch';
import { PrChangesView } from './shared/pr-changes';
import { PrDetailsColumn, PrStackList } from './shared/pr-details';
import { PrMetadataPills, PrStackPill, PrTitleRow } from './shared/pr-header';
import { PrMergeBox } from './shared/pr-merge-box';
import {
  PrDetailsSkeleton,
  PrHeaderSkeleton,
  PrOverviewSkeleton,
} from './shared/pr-overview-skeleton';
import { PrPageContent } from './shared/pr-page-content';
import type { PrPageViewProps } from './shared/pr-page-view-props';
import { PrCommentForm } from './shared/pr-review';
import { PrDescription, PrTimeline } from './shared/pr-timeline';

export function PrPageView(props: PrPageViewProps) {
  const { page, status, retry } = usePrPage();
  const { layout, review } = useChanges();
  const sidePanel = useContext(SidePanelContext);
  const {
    setRoot,
    width,
    floatingDetails,
    dockedDetails,
    dockedPresent,
    animateDetails,
    finishDockedExit,
  } = createPrPageLayout(layout.changesVisible, sidePanel);
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [band, setBand] = createSignal<HTMLDivElement>();
  const [panels, setPanels] = createStore<{
    sectionOpen: boolean;
    dialogOpen: boolean;
    detailsOpen: boolean;
    trigger?: HTMLButtonElement;
  }>({ sectionOpen: true, dialogOpen: false, detailsOpen: false });
  const openChecks = (trigger: HTMLButtonElement) =>
    setPanels({ dialogOpen: true, trigger });
  const openFile = (path: string) => {
    if (floatingDetails()) setPanels('detailsOpen', false);
    layout.open();
    review.activate(path);
  };
  const Details = () => (
    <Show
      when={page()}
      fallback={
        <Show when={status?.() !== 'error'}>
          <PrDetailsSkeleton />
        </Show>
      }
    >
      {(current) => (
        <PrDetailsColumn
          page={current()}
          onFile={openFile}
          onTask={props.onTask}
          checksOpen={panels.sectionOpen}
          agentSessions={props.agentSessions}
          onChecksOpenChange={(open) => setPanels('sectionOpen', open)}
        />
      )}
    </Show>
  );
  const name = () => page()?.pullRequest.name ?? t('prPage.loading');
  const islandInset = () => {
    if (!floatingDetails() && dockedPresent()) return 360;
    if (layout.changesVisible() && width() >= 1162 && layout.treeOpen())
      return 360;
    return 0;
  };
  return (
    <div
      ref={setRoot}
      class="relative flex size-full min-h-0 min-w-0 flex-col overflow-hidden @container/pr-page"
    >
      <Show when={props.hosted && page()}>
        {(current) => (
          <ViewBreadcrumbs.Item
            value={`pr:${current().id}`}
            order={1}
            metadata={{ type: 'pr', id: current().id }}
          >
            {(item) => (
              <ViewBreadcrumbs.Button
                class="gap-2"
                isActive={item.isActive()}
                onClick={item.onSelect}
                tooltip={name()}
              >
                <PrStatusIcon
                  status={prLifecycleStatus(current().pullRequest)}
                  class="shrink-0"
                />
                <span class="min-w-0 truncate">{name()}</span>
              </ViewBreadcrumbs.Button>
            )}
          </ViewBreadcrumbs.Item>
        )}
      </Show>

      {/* Register the real content so shared Details keyboard commands remain available. */}
      <Show when={!floatingDetails()}>
        <SidePanel.Section
          id="pr-details"
          title={t('prPage.details')}
          defaultOpen
          render={() => <Details />}
        />
      </Show>
      <PrPageTopBar
        {...props}
        page={page()}
        changesVisible={layout.changesVisible()}
        floatingDetails={floatingDetails()}
        detailsOpen={width() > 0 && panels.detailsOpen}
        onDetailsOpenChange={(open) => setPanels('detailsOpen', open)}
        checksOpen={panels.sectionOpen}
        onChecksOpenChange={(open) => setPanels('sectionOpen', open)}
        onFile={openFile}
        agentSessions={props.agentSessions}
      />
      <PrPageContent
        tab={layout.changesVisible() ? 'changes' : 'overview'}
        scrollerRef={setScroller}
        bandRef={setBand}
        page={page()}
        header={
          <div class="relative flex flex-col gap-4 px-6 pb-3 pt-5 @max-[719px]/pr-page:px-4 @min-[720px]/pr-page:pt-6 @min-[1224px]/pr-page:pt-7 @min-[1441px]/pr-page:pt-8">
            <Show
              when={page()}
              fallback={<PrHeaderSkeleton metadataClass="pl-[34px]" />}
            >
              {(current) => (
                <>
                  <PrTitleRow
                    page={current()}
                    onChecks={openChecks}
                    stack={<PrStackPopover page={current()} />}
                  />
                  <div class="pl-[34px]">
                    <PrMetadataPills
                      page={current()}
                      branch={<PrBranchPopover page={current()} />}
                      onTask={props.onTask}
                    />
                  </div>
                </>
              )}
            </Show>
          </div>
        }
        tabs={(scrolled, onScrollToTop) => (
          <PrSlimBar
            page={page()}
            scrolled={scrolled()}
            changesVisible={layout.changesVisible()}
            onScrollToTop={onScrollToTop}
          />
        )}
      >
        <div classList={{ hidden: !layout.changesVisible() }}>
          <PrChangesView scroller={scroller()} resizeTarget={band()} />
        </div>
        <div
          class="flex min-w-0"
          classList={{ hidden: layout.changesVisible() }}
        >
          <main class="min-w-0 flex-1 px-4 pb-24 @min-[720px]/pr-page:pl-[58px] @min-[720px]/pr-page:pr-6">
            <div class="w-full max-w-[680px]">
              <Switch>
                <Match when={page()}>
                  {(current) => (
                    <>
                      <PrDescription page={current()} />
                      <PrTimeline
                        page={current()}
                        onFile={openFile}
                        scroller={scroller()}
                      />
                      <PrCommentForm />
                      <PrMergeBox page={current()} />
                    </>
                  )}
                </Match>
                <Match when={status?.() === 'error'}>
                  <div class="flex flex-col items-start gap-3 py-10 text-sm text-ink-muted">
                    <span>{t('prPage.loadError')}</span>
                    <Button size="sm" variant="secondary" onClick={retry}>
                      {t('prPage.retry')}
                    </Button>
                  </div>
                </Match>
                <Match when={true}>
                  <PrOverviewSkeleton />
                </Match>
              </Switch>
            </div>
          </main>
          <Show when={!floatingDetails() && dockedPresent()}>
            <aside
              aria-label={t('prPage.details')}
              aria-hidden={!dockedDetails()}
              inert={!dockedDetails()}
              class="sticky flex w-[360px] shrink-0 flex-col self-start overflow-hidden"
              style={{
                top: 'var(--pr-tabs-height)',
                'max-height':
                  'calc(var(--pr-page-height) - var(--pr-tabs-height))',
              }}
            >
              <ScrollArea.Root>
                <ScrollArea.Viewport class="overflow-x-hidden">
                  <Transition
                    appear={animateDetails()}
                    enterActiveClass={
                      animateDetails()
                        ? 'transition-[opacity,translate] duration-120 ease-out motion-reduce:duration-0'
                        : 'transition-none'
                    }
                    enterClass="opacity-0 translate-x-full"
                    enterToClass="opacity-100 translate-x-0"
                    exitActiveClass={
                      animateDetails()
                        ? 'transition-[opacity,translate] duration-70 ease-out motion-reduce:duration-0'
                        : 'transition-none'
                    }
                    exitClass="opacity-100 translate-x-0"
                    exitToClass="opacity-0 translate-x-full"
                    onAfterExit={finishDockedExit}
                  >
                    <Show when={dockedDetails()}>
                      <div class="w-[360px] shrink-0">
                        <Details />
                      </div>
                    </Show>
                  </Transition>
                </ScrollArea.Viewport>
                <ScrollArea.Scrollbar />
              </ScrollArea.Root>
            </aside>
          </Show>
        </div>
      </PrPageContent>
      <PrReviewIsland insetRight={islandInset()} />
      <Show when={page()}>
        {(current) => (
          <PrChecksDialog
            page={current()}
            open={panels.dialogOpen}
            onOpenChange={(open) => setPanels('dialogOpen', open)}
            returnFocus={panels.trigger}
          />
        )}
      </Show>
      {props.shareModal}
    </div>
  );
}

function PrStackPopover(props: { page: PrPageReadModel; class?: string }) {
  const [open, setOpen] = createSignal(false);
  return (
    <Popover.Root placement="bottom-end" open={open()} onOpenChange={setOpen}>
      <Popover.Trigger as={PrStackPill} page={props.page} class={props.class} />
      <Popover.Portal>
        <Popover.Content
          class="menu-surface z-modal min-w-64 max-w-[min(400px,90vw)] rounded-xl p-3"
          aria-label={t('prPage.stack')}
        >
          <PrStackList page={props.page} onOpen={() => setOpen(false)} />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
