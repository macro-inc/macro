import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowLineUp from '@icon/system/regular/arrow-line-up.svg';
import { Button, cn } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import { usePrPage } from '../context/pr-page-context';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import type { PrActionKey } from '../primitives/create-pr-actions';
import { prLifecycleStatus } from '../primitives/pr-page-state';
import { PrStatusFade } from './shared/pr-header';
import { PrMergeButton } from './shared/pr-merge-box';
import { PrTabs } from './shared/pr-tabs';

/** Instant band/strip layouts share mounted, full-size controls and one opaque cover. */
export function PrSlimBar(props: {
  page?: PrPageReadModel;
  scrolled: boolean;
  changesVisible: boolean;
  onScrollToTop: () => void;
}) {
  const { actions } = usePrPage();
  const flow = useFlow();
  const mergeVisible = () => props.scrolled || props.changesVisible;
  const run = (key: PrActionKey) => {
    if (
      !actions.changeState.run ||
      actions.pending() ||
      !actions.changeState.availableFor(key)
    )
      return;
    fireAndForget(
      flow.task('pr.change-state', async () => {
        await actions.changeState.run?.(key);
      }),
      'pr-change-state'
    );
  };
  return (
    <div class={cn('relative box-border h-12', props.scrolled && 'bg-panel')}>
      <Show when={props.scrolled}>
        <PrStatusFade strip top="var(--pr-header-inset, 0px)" />
      </Show>
      <div
        class={cn(
          'relative mx-auto h-full w-full px-6 @max-[719px]/pr-page:px-4 @min-[1441px]/pr-page:max-w-[1376px]',
          props.scrolled && '@max-[599px]/pr-page:px-2'
        )}
      >
        <div class="relative flex h-full items-center gap-2 @min-[720px]/pr-page:pl-[34px] @max-[599px]/pr-page:gap-1">
          <div class="flex min-w-0 flex-1 items-center gap-2 overflow-x-auto [scrollbar-width:none] @max-[599px]/pr-page:gap-1 [&::-webkit-scrollbar]:hidden">
            <div class="shrink-0">
              <PrTabs />
            </div>
            <Button
              size="icon-sm"
              variant="ghost"
              class={cn('shrink-0', !props.scrolled && 'hidden')}
              inert={!props.scrolled}
              aria-hidden={!props.scrolled}
              aria-label={t('prPage.scrollToTop')}
              tooltip={t('prPage.scrollToTop')}
              onClick={props.onScrollToTop}
            >
              <ArrowLineUp class="size-4" />
            </Button>
          </div>
          <div
            class={cn('shrink-0', !mergeVisible() && 'hidden')}
            inert={!mergeVisible()}
            aria-hidden={!mergeVisible()}
          >
            <Show when={props.page}>
              {(page) => (
                <Switch>
                  <Match
                    when={
                      prLifecycleStatus(page().pullRequest) === 'open' &&
                      actions.changeState.run
                    }
                  >
                    <PrMergeButton page={page()} />
                  </Match>
                  <Match
                    when={
                      prLifecycleStatus(page().pullRequest) === 'draft' &&
                      actions.changeState.run &&
                      actions.changeState.availableFor('ready-for-review')
                    }
                  >
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={actions.pending()}
                      onClick={() => run('ready-for-review')}
                    >
                      {t('prPage.readyForReview')}
                    </Button>
                  </Match>
                  <Match
                    when={
                      prLifecycleStatus(page().pullRequest) === 'closed' &&
                      actions.changeState.run &&
                      actions.changeState.availableFor('reopen')
                    }
                  >
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={actions.pending()}
                      onClick={() => run('reopen')}
                    >
                      {t('prPage.reopen')}
                    </Button>
                  </Match>
                </Switch>
              )}
            </Show>
          </div>
        </div>
      </div>
    </div>
  );
}
