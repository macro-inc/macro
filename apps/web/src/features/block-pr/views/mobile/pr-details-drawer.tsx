import { MobileDrawer } from '@app/components/app/mobile/MobileDrawer';
import { t } from '@app/lib/i18n';
import { ScrollArea } from '@core/component/ScrollArea';
import { Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { createPrChecksView } from '../../primitives/create-pr-checks-view';
import {
  PrChecksList,
  PrLabelList,
  PrLinkedWorkList,
  PrStackList,
} from '../shared/pr-details';
import { PrDetailsActions } from '../shared/pr-details-actions';
import type { PrPageViewProps } from '../shared/pr-page-view-props';
import { PrReviewerList } from '../shared/pr-reviewers';
import { PrChecksSheetBody } from './pr-checks-sheet';

type PrDetailsDrawerProps = Pick<
  PrPageViewProps,
  'onAskMacro' | 'onTask' | 'agentSessions' | 'references'
> & {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  page?: PrPageReadModel;
};

export function PrDetailsDrawer(props: PrDetailsDrawerProps) {
  return (
    <Show when={props.open && props.page}>
      {(page) => <PrDetailsDrawerSession {...props} page={page()} />}
    </Show>
  );
}

function DetailsChecks(props: { page: PrPageReadModel; onBack: () => void }) {
  const view = createPrChecksView(() => props.page.pullRequest.checks);
  return <PrChecksSheetBody {...view} onBack={props.onBack} />;
}

function PrDetailsDrawerSession(
  props: PrDetailsDrawerProps & { page: PrPageReadModel }
) {
  const [state, setState] = createStore({ checks: false, snapPoint: 0 });
  const openChecks = () => setState({ checks: true, snapPoint: 0.5 });
  const back = () => setState({ checks: false, snapPoint: 1 });
  return (
    <MobileDrawer
      open
      onOpenChange={props.onOpenChange}
      restoreFocus
      snapPoints={state.checks ? [0, 0.5, 1] : [0, 1]}
      defaultSnapPoint={state.checks ? 0.5 : 1}
      activeSnapPoint={state.snapPoint}
      onActiveSnapPointChange={(point) => {
        if (typeof point === 'number') setState('snapPoint', point);
      }}
      allowSkippingSnapPoints={false}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <Show
          when={state.checks}
          fallback={
            <MobileDrawer.Content
              maxHeight={85}
              aria-label={t('prPage.details')}
            >
              <MobileDrawer.Handle class="pt-4 pb-6" />
              <ScrollArea.Root class="flex-auto">
                <ScrollArea.Viewport as={MobileDrawer.ScrollBody} class="gap-4">
                  <PrDetailsActions
                    page={props.page}
                    onAction={() => props.onOpenChange(false)}
                  />
                  <Show when={props.page.stack}>
                    <div>
                      <MobileDrawer.Label>
                        {t('prPage.stack')}
                      </MobileDrawer.Label>
                      <MobileDrawer.Section class="px-3">
                        <PrStackList
                          page={props.page}
                          density="touch"
                          onOpen={() => props.onOpenChange(false)}
                        />
                      </MobileDrawer.Section>
                    </div>
                  </Show>
                  <Show
                    when={props.page.reviewers || props.page.requestedReviewers}
                  >
                    <div>
                      <MobileDrawer.Label>
                        {t('prPage.reviewers')}
                      </MobileDrawer.Label>
                      <MobileDrawer.Section class="px-3">
                        <PrReviewerList page={props.page} density="touch" />
                      </MobileDrawer.Section>
                    </div>
                  </Show>
                  <div>
                    <MobileDrawer.Label>
                      {t('prPage.checks')}
                    </MobileDrawer.Label>
                    <MobileDrawer.Section class="px-3">
                      <PrChecksList
                        page={props.page}
                        density="touch"
                        onViewAll={openChecks}
                      />
                    </MobileDrawer.Section>
                  </div>
                  <Show when={props.page.pullRequest.labels?.length}>
                    <div>
                      <MobileDrawer.Label>
                        {t('prPage.labels')}
                      </MobileDrawer.Label>
                      <MobileDrawer.Section class="px-3 py-3">
                        <PrLabelList page={props.page} />
                      </MobileDrawer.Section>
                    </div>
                  </Show>
                  <Show when={props.agentSessions}>
                    {(renderSessions) =>
                      renderSessions()(
                        (headerAction, content) => (
                          <div>
                            <MobileDrawer.Label class="flex items-center justify-between gap-2">
                              <span>{t('prPage.sessions')}</span>
                              {headerAction}
                            </MobileDrawer.Label>
                            <MobileDrawer.Section class="px-3">
                              {content}
                            </MobileDrawer.Section>
                          </div>
                        ),
                        () => props.onOpenChange(false)
                      )
                    }
                  </Show>
                  <Show when={props.page.links?.tasks.length}>
                    <div>
                      <MobileDrawer.Label>
                        {t('prPage.linkedWork')}
                      </MobileDrawer.Label>
                      <MobileDrawer.Section class="px-3">
                        <PrLinkedWorkList
                          page={props.page}
                          density="touch"
                          onTask={props.onTask}
                        />
                      </MobileDrawer.Section>
                    </div>
                  </Show>
                  <Show when={props.references}>
                    {(renderReferences) =>
                      renderReferences()(
                        (count, content) => (
                          <div>
                            <MobileDrawer.Label class="flex items-center justify-between gap-2">
                              <span>{t('prPage.references')}</span>
                              <span class="font-normal text-ink-muted">
                                {count()}
                              </span>
                            </MobileDrawer.Label>
                            <MobileDrawer.Section class="px-3 py-1">
                              {content}
                            </MobileDrawer.Section>
                          </div>
                        ),
                        () => props.onOpenChange(false)
                      )
                    }
                  </Show>
                </ScrollArea.Viewport>
                <ScrollArea.Scrollbar />
              </ScrollArea.Root>
            </MobileDrawer.Content>
          }
        >
          <MobileDrawer.FixedContent
            targetHeight={100}
            maxHeight={100}
            fitSnapPoint
            opaque
            class="gap-4 overflow-hidden rounded-[2.5rem] px-4 [--mobile-sheet-radius:2.5rem]"
          >
            <DetailsChecks page={props.page} onBack={back} />
          </MobileDrawer.FixedContent>
        </Show>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
