import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { useScrollDock } from '@components/app/mobile/float-regions/scroll-dock';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { useSplitHeaderScope } from '@components/app/SplitHeaderScope';
import { ScrollArea } from '@core/component/ScrollArea';
import { isMobile } from '@core/mobile/isMobile';
import { fireAndForget } from '@core/util/fireAndForget';
import Info from '@icon/system/regular/info.svg';
import { Button } from '@ui';
import { createSignal, Match, onCleanup, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import { PrStatusIcon } from '../../component/PrStatus';
import { usePrPage } from '../../context/pr-page-context';
import { PrChecksDialog } from '../../pr-checks-dialog';
import { prDiffTooLarge } from '../../primitives/pr-diff-state';
import {
  prLifecycleStatus,
  prReviewIslandVisible,
} from '../../primitives/pr-page-state';
import { PrBranchCopyPill } from '../shared/pr-branch';
import { PrChangesView } from '../shared/pr-changes';
import { PrFileList } from '../shared/pr-details';
import { PrPhoneReviewIslandContent } from '../shared/pr-file-navigation';
import {
  PrBranchPill,
  PrMetadataPills,
  PrStackPill,
  PrTitleRow,
} from '../shared/pr-header';
import { PrMergeBox } from '../shared/pr-merge-box';
import {
  PrHeaderSkeleton,
  PrOverviewSkeleton,
} from '../shared/pr-overview-skeleton';
import { createPrMobilePager, PrPagePager } from '../shared/pr-page-pager';
import type { PrPageViewProps } from '../shared/pr-page-view-props';
import { PrCommentForm, PrReviewForm } from '../shared/pr-review';
import { PrTabs, usePrTabSelection } from '../shared/pr-tabs';
import { PrDescription, PrTimeline } from '../shared/pr-timeline';
import { PrBranchSheetContent } from './pr-branch-sheet-content';
import { PrDetailsDrawer } from './pr-details-drawer';
import { PrPageMobileFrame } from './pr-page-frame';

type PhoneSheet = 'details' | 'review' | 'branch' | 'files';
type PrPhoneState = {
  sheet?: PhoneSheet;
  checksDialog: boolean;
  fileQuery: string;
  checksTrigger?: HTMLButtonElement;
};

export function PrPageMobile(props: PrPageViewProps) {
  const { page, status, retry } = usePrPage();
  const headerScope = useSplitHeaderScope();
  const { layout, review, model } = useChanges();
  const [state, setState] = createStore<PrPhoneState>({
    checksDialog: false,
    fileQuery: '',
  });
  const selectTab = usePrTabSelection();
  const flow = useFlow();
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const [band, setBand] = createSignal<HTMLDivElement>();
  const phone = createPrMobilePager({
    enabled: isMobile,
    active: () => (layout.changesVisible() ? 'changes' : 'overview'),
    select: selectTab,
  });
  const dock = useScrollDock(phone.scroller, {
    active: isMobile,
    blocked: () => state.sheet !== undefined || state.checksDialog,
    programmatic: () => phone.restoring() || phone.moving(),
  });
  const closeSheet = (sheet: PhoneSheet, open: boolean) => {
    if (!open && state.sheet === sheet) setState('sheet', undefined);
  };
  const openDetails = () => setState('sheet', 'details');
  const openChecks = (trigger: HTMLButtonElement) =>
    setState({ checksDialog: true, checksTrigger: trigger });
  const activateFile = (path: string) =>
    flow.task('pr.navigate-file', async (span) => {
      const id = page()?.id;
      if (id) span.setAttr('pr.id', id);
      dock.suppressProgrammaticScroll();
      setState('sheet', undefined);
      if (phone.moving()) phone.pager.cancel();
      await phone.select('changes');
      if (disposed) return;
      if (id !== undefined && page()?.id !== id) return;
      span.run(() => {
        phone.collapseHeader();
        review.activate(path);
      });
    });
  const openFile = (path: string) =>
    fireAndForget(activateFile(path), 'pr-file-navigation');
  const name = () => page()?.pullRequest.name ?? t('prPage.loading');

  return (
    <PrPageMobileFrame>
      <MobileHeader
        trailing={
          <MobileHeader.Island class="size-10 justify-center !px-0">
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={t('prPage.details')}
              onClick={openDetails}
            >
              <Info class="size-5" />
            </Button>
          </MobileHeader.Island>
        }
      >
        <Show when={isMobile() && (props.hosted || headerScope)}>
          <MobileHeader.Back onBack={props.onBack} />
        </Show>
        <MobileHeader.Title
          label={name()}
          icon={
            <PrStatusIcon status={prLifecycleStatus(page()?.pullRequest)} />
          }
        />
        {props.fileMenu}
      </MobileHeader>
      <div class="flex min-h-0 flex-1 flex-col">
        <PrPagePager
          controller={phone}
          page={page()}
          blocked={() => state.sheet !== undefined || state.checksDialog}
          overviewInsetInside={() =>
            isMobile() &&
            (page()?.pullRequest.status === 'open' ||
              (!page() && status?.() !== 'error'))
          }
          header={
            <div class="flex flex-col gap-4 px-(--mobile-chrome-gutter) pt-6 pb-3">
              <Show when={page()} fallback={<PrHeaderSkeleton />}>
                {(current) => (
                  <>
                    <PrTitleRow page={current()} onChecks={openChecks} />
                    <div class="min-w-0">
                      <PrMetadataPills
                        page={current()}
                        onTask={props.onTask}
                        branch={
                          <Switch>
                            <Match when={current().baseIsDefault}>
                              <PrBranchCopyPill page={current()} />
                            </Match>
                            <Match when={!current().baseIsDefault}>
                              <PrBranchPill
                                page={current()}
                                onClick={() => setState('sheet', 'branch')}
                              />
                            </Match>
                          </Switch>
                        }
                        stack={
                          <PrStackPill page={current()} onClick={openDetails} />
                        }
                      />
                    </div>
                  </>
                )}
              </Show>
            </div>
          }
          tabs={() => (
            <div class="relative px-(--mobile-chrome-gutter) pt-3 pb-2">
              <PrTabs
                size="lg"
                fullWidth
                onSelect={(tab) => {
                  dock.suppressProgrammaticScroll();
                  fireAndForget(phone.select(tab), 'pr-tab');
                }}
              />
            </div>
          )}
          overview={
            <div class="flex min-h-0 flex-1 flex-col">
              <Switch>
                <Match when={page()}>
                  {(current) => (
                    <>
                      <div class="px-(--mobile-chrome-gutter)">
                        <PrDescription page={current()} />
                        <PrTimeline
                          page={current()}
                          onFile={openFile}
                          scroller={phone.scroller()}
                        />
                        <PrCommentForm />
                      </div>
                      <div
                        class="mt-auto"
                        classList={{
                          'px-(--mobile-chrome-gutter) pb-6': !isMobile(),
                        }}
                      >
                        <PrMergeBox page={current()} phone={isMobile()} />
                      </div>
                    </>
                  )}
                </Match>
                <Match when={status?.() === 'error'}>
                  <div class="flex flex-col items-start gap-3 px-(--mobile-chrome-gutter) py-8 text-sm text-ink-muted">
                    <span>{t('prPage.loadError')}</span>
                    <Button size="sm" variant="secondary" onClick={retry}>
                      {t('prPage.retry')}
                    </Button>
                  </div>
                </Match>
                <Match when={true}>
                  <PrOverviewSkeleton phone={isMobile()} />
                </Match>
              </Switch>
            </div>
          }
          bandRef={setBand}
          changes={
            <PrChangesView
              scroller={phone.scroller()}
              resizeTarget={band()}
              onFile={openFile}
              showTree={!isMobile()}
              showDiffStyle={!isMobile()}
              showControls={!isMobile()}
              contentClass="px-(--mobile-chrome-gutter) pb-6"
            />
          }
        />
      </div>
      <FloatRegion region="accessory">
        <Show
          when={
            !prDiffTooLarge(model.changeset()) &&
            prReviewIslandVisible(layout.changesVisible(), model.files().length)
          }
        >
          <div class="flex justify-end px-(--mobile-chrome-gutter)">
            <div class="island pointer-events-auto flex items-center gap-1 rounded-full p-1">
              <PrPhoneReviewIslandContent
                onFiles={() => setState({ sheet: 'files', fileQuery: '' })}
                onReview={() => setState('sheet', 'review')}
                onFile={openFile}
              />
            </div>
          </div>
        </Show>
      </FloatRegion>
      <PrDetailsDrawer
        open={state.sheet === 'details'}
        onOpenChange={(open) => closeSheet('details', open)}
        page={page()}
        onAskMacro={props.onAskMacro}
        onTask={props.onTask}
        agentSessions={props.agentSessions}
        references={props.references}
      />
      <MobileDrawer
        open={state.sheet === 'review'}
        onOpenChange={(open) => closeSheet('review', open)}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content maxHeight={85} aria-label={t('prPage.review')}>
            <MobileDrawer.Handle />
            <ScrollArea.Root class="flex-auto">
              <ScrollArea.Viewport as={MobileDrawer.ScrollBody}>
                <PrReviewForm onSubmit={() => closeSheet('review', false)} />
              </ScrollArea.Viewport>
              <ScrollArea.Scrollbar />
            </ScrollArea.Root>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
      <MobileDrawer
        open={state.sheet === 'branch'}
        onOpenChange={(open) => closeSheet('branch', open)}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label={t('prPage.branch')}>
            <Show when={page()}>
              {(current) => <PrBranchSheetContent page={current()} />}
            </Show>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
      <MobileDrawer
        open={state.sheet === 'files'}
        onOpenChange={(open) => closeSheet('files', open)}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label={t('prPage.files')} maxHeight={85}>
            <MobileDrawer.Handle />
            <PickerSheet.Search
              label={t('prPage.searchFiles')}
              value={state.fileQuery}
              onValueChange={(value) => setState('fileQuery', value)}
            />
            <ScrollArea.Root class="flex-auto">
              <ScrollArea.Viewport as={MobileDrawer.ScrollBody} class="px-4">
                <Show when={page()}>
                  {(current) => (
                    <PrFileList
                      page={current()}
                      density="touch"
                      showDuplicatePaths
                      onFile={openFile}
                      filter={(path) =>
                        path
                          .toLowerCase()
                          .includes(state.fileQuery.trim().toLowerCase())
                      }
                    />
                  )}
                </Show>
              </ScrollArea.Viewport>
              <ScrollArea.Scrollbar />
            </ScrollArea.Root>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
      <Show when={page()}>
        {(current) => (
          <PrChecksDialog
            page={current()}
            open={state.checksDialog}
            onOpenChange={(open) => setState('checksDialog', open)}
            returnFocus={state.checksTrigger}
          />
        )}
      </Show>
      {props.shareModal}
    </PrPageMobileFrame>
  );
}
