import { t } from '@app/lib/i18n';
import { Button, cn } from '@ui';
import { type JSX, Show } from 'solid-js';
import { PrStatusIcon } from '../component/PrStatus';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import { prLifecycleStatus } from '../primitives/pr-page-state';
import { PrChecksStatusIcon, PrStatusFade } from './shared/pr-header';
import { PrMergeButton } from './shared/pr-merge-box';
import { PrTabs } from './shared/pr-tabs';

/** Instant band/strip layouts share mounted, full-size controls and one opaque cover. */
export function PrSlimBar(props: {
  page?: PrPageReadModel;
  scrolled: boolean;
  compact: boolean;
  changesVisible: boolean;
  onChecks: (trigger: HTMLButtonElement) => void;
  onScrollToTop: () => void;
  stack?: JSX.Element;
}) {
  const mergeVisible = () => props.scrolled || props.changesVisible;
  return (
    <div
      class={cn(
        'relative box-border h-12 border-b border-edge-frame',
        props.scrolled && 'bg-panel'
      )}
    >
      <Show when={props.scrolled}>
        <PrStatusFade page={props.page} strip />
      </Show>
      <div
        class={cn(
          'relative mx-auto h-full w-full px-6 @max-[719px]/pr-page:px-4 @min-[1441px]/pr-page:max-w-[1376px]',
          props.scrolled && '@max-[599px]/pr-page:px-2'
        )}
      >
        <div class="relative flex h-full items-center gap-2 @max-[599px]/pr-page:gap-1">
          <div
            class={cn(
              'min-w-0 items-center',
              props.scrolled
                ? 'flex h-full flex-1 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden'
                : 'hidden'
            )}
            inert={!props.scrolled}
            aria-hidden={!props.scrolled}
          >
            <Show when={props.page}>
              {(page) => (
                <div class="flex shrink-0 items-center gap-2 @max-[599px]/pr-page:gap-1">
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={t('prPage.scrollToTop')}
                    tooltip={t('prPage.scrollToTop')}
                    onClick={props.onScrollToTop}
                  >
                    <span class="flex items-center gap-2.5">
                      <span class="flex w-6 shrink-0 justify-center">
                        <PrStatusIcon
                          status={prLifecycleStatus(page().pullRequest)}
                          class="size-5"
                        />
                      </span>
                      <span class="font-mono text-xs text-ink-subtle">
                        #{page().prRef.number}
                      </span>
                    </span>
                  </Button>
                  <PrChecksStatusIcon
                    page={page()}
                    size="strip"
                    onClick={props.onChecks}
                  />
                  {props.stack}
                </div>
              )}
            </Show>
          </div>
          <div
            class={cn(
              'flex shrink-0 items-center gap-2 @max-[599px]/pr-page:gap-1',
              props.scrolled
                ? 'justify-end'
                : 'w-full @min-[720px]/pr-page:pl-[34px]'
            )}
          >
            <div class="shrink-0">
              <PrTabs compact={props.scrolled && props.compact} />
            </div>
            <Show when={!props.scrolled}>
              <span class="flex-1" />
            </Show>
            <div
              class={cn('shrink-0', !mergeVisible() && 'hidden')}
              inert={!mergeVisible()}
              aria-hidden={!mergeVisible()}
            >
              <Show when={props.page}>
                {(page) => <PrMergeButton page={page()} />}
              </Show>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
