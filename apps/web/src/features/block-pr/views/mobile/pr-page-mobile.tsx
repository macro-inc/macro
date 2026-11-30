import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { useSplitHeaderScope } from '@components/app/SplitHeaderScope';
import { isMobile } from '@core/mobile/isMobile';
import Chat from '@icon/system/regular/chat.svg';
import Info from '@icon/system/regular/info.svg';
import { Button, CountBadge, cn } from '@ui';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import { PrStatusIcon } from '../../component/PrStatus';
import { usePrPage } from '../../context/pr-page-context';
import { PrChecksDialog } from '../../pr-checks-dialog';
import { prLifecycleStatus } from '../../primitives/pr-page-state';
import { PrBranchCopyPill } from '../shared/pr-branch';
import { PrChangesView } from '../shared/pr-changes';
import { PrFileList } from '../shared/pr-details';
import {
  PrBranchPill,
  PrMetadataPills,
  PrStackPill,
  PrStatusFade,
  PrTitleRow,
} from '../shared/pr-header';
import { PrMergeBox } from '../shared/pr-merge-box';
import { PrPageContent } from '../shared/pr-page-content';
import type { PrPageViewProps } from '../shared/pr-page-view-props';
import { PrCommentForm, PrReviewForm } from '../shared/pr-review';
import { PrTabs } from '../shared/pr-tabs';
import { PrDescription, PrTimeline } from '../shared/pr-timeline';
import { PrBranchSheetContent } from './pr-branch-sheet-content';
import { PrDetailsDrawer } from './pr-details-drawer';
import { PrPageMobileFrame } from './pr-page-frame';

type PhoneSheet = 'details' | 'review' | 'branch' | 'files';
type PrPhoneState = {
  sheet?: PhoneSheet;
  checksDialog: boolean;
  checksTrigger?: HTMLButtonElement;
};

export function PrPageMobile(props: PrPageViewProps) {
  const { page, actions, status, retry } = usePrPage();
  const headerScope = useSplitHeaderScope();
  const { layout, review, model } = useChanges();
  const [state, setState] = createStore<PrPhoneState>({
    checksDialog: false,
  });
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const closeSheet = (sheet: PhoneSheet, open: boolean) => {
    if (!open && state.sheet === sheet) setState('sheet', undefined);
  };
  const openDetails = () => setState('sheet', 'details');
  const openChecks = (trigger: HTMLButtonElement) =>
    setState({ checksDialog: true, checksTrigger: trigger });
  const openFile = (path: string) => {
    setState('sheet', undefined);
    layout.open();
    review.activate(path);
  };
  const name = () => page()?.pullRequest.name ?? t('prPage.loading');
  const viewedCount = () =>
    model.files().filter((file) => page()?.viewedFiles?.includes(file.path))
      .length;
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
        <PrPageContent
          contentClass="[--mobile-content-inset-top:0px] pb-[var(--mobile-content-inset-bottom,var(--safe-bottom,0px))]"
          tab={layout.changesVisible() ? 'changes' : 'overview'}
          scrollerRef={setScroller}
          page={page()}
          header={
            <div class="flex flex-col gap-4 px-3 pt-6 pb-3">
              <Show
                when={page()}
                fallback={
                  <ListSkeleton.Root label={t('prPage.loading')}>
                    <ListSkeleton.Bar class="h-6 w-4/5" />
                  </ListSkeleton.Root>
                }
              >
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
          tabs={(scrolled) => (
            <div
              class={cn('relative px-3 pt-3 pb-2', scrolled() && 'bg-panel')}
            >
              <Show when={scrolled()}>
                <div class="pointer-events-none absolute inset-x-0 -top-[var(--pr-header-inset,0px)] bottom-0 bg-panel">
                  <PrStatusFade page={page()} strip />
                </div>
              </Show>
              <div class="relative">
                <PrTabs size="lg" fullWidth />
              </div>
            </div>
          )}
        >
          <div class="px-3" classList={{ hidden: !layout.changesVisible() }}>
            <PrChangesView scroller={scroller()} contentClass="pb-6" />
          </div>
          <div
            class="px-3 pb-6"
            classList={{ hidden: layout.changesVisible() }}
          >
            <Switch>
              <Match when={page()}>
                {(current) => (
                  <>
                    <PrDescription page={current()} />
                    <PrTimeline page={current()} onFile={openFile} />
                    <PrCommentForm />
                    <PrMergeBox page={current()} />
                  </>
                )}
              </Match>
              <Match when={status?.() === 'error'}>
                <div class="flex flex-col items-start gap-3 py-8 text-sm text-ink-muted">
                  <span>{t('prPage.loadError')}</span>
                  <Button size="sm" variant="secondary" onClick={retry}>
                    {t('prPage.retry')}
                  </Button>
                </div>
              </Match>
              <Match when={true}>
                <ListSkeleton.Root
                  label={t('prPage.loading')}
                  class="flex flex-col gap-4 py-8"
                >
                  <ListSkeleton.Bar class="w-full" />
                  <ListSkeleton.Bar class="w-4/5" />
                  <ListSkeleton.Bar class="w-3/4" />
                </ListSkeleton.Root>
              </Match>
            </Switch>
          </div>
        </PrPageContent>
      </div>
      <FloatRegion region="accessory">
        <Show
          when={
            actions.submitReview.available() ||
            (layout.changesVisible() && page()?.viewedFiles)
          }
        >
          <div class="flex justify-end px-(--mobile-chrome-gutter)">
            <div class="island pointer-events-auto flex items-center gap-1 rounded-full p-1">
              <Show when={layout.changesVisible() && page()?.viewedFiles}>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setState('sheet', 'files')}
                >
                  {t('prPage.viewedProgress', {
                    count: viewedCount(),
                    total: model.files().length,
                  })}
                </Button>
              </Show>
              <Show when={actions.submitReview.available()}>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setState('sheet', 'review')}
                >
                  <Chat class="size-5" />
                  {t('prPage.review')}
                  <Show when={page()?.pendingComments.length}>
                    <CountBadge count={page()?.pendingComments.length ?? 0} />
                  </Show>
                </Button>
              </Show>
            </div>
          </div>
        </Show>
      </FloatRegion>
      <PrDetailsDrawer
        open={state.sheet === 'details'}
        onOpenChange={(open) => closeSheet('details', open)}
        page={page()}
        share={props.share}
        shareEnabled={props.shareEnabled}
        onTask={props.onTask}
      />
      <MobileDrawer
        open={state.sheet === 'review'}
        onOpenChange={(open) => closeSheet('review', open)}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content maxHeight={85} aria-label={t('prPage.review')}>
            <MobileDrawer.Handle />
            <MobileDrawer.ScrollBody>
              <PrReviewForm onSubmit={() => closeSheet('review', false)} />
            </MobileDrawer.ScrollBody>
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
            <MobileDrawer.ScrollBody class="px-4">
              <Show when={page()}>
                {(current) => (
                  <PrFileList
                    page={current()}
                    density="touch"
                    onFile={openFile}
                  />
                )}
              </Show>
            </MobileDrawer.ScrollBody>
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
