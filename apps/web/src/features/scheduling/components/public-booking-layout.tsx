import { t } from '@app/lib/i18n';
import { cn } from '@ui';
import { type JSX, type ParentProps, Show } from 'solid-js';

export function PublicBookingLayout(
  props: ParentProps<{
    brandTarget?: '_blank';
    branding?: JSX.Element;
    /** Beside the brand, at the end of its row. */
    languageSwitch?: JSX.Element;
    embedded?: boolean;
  }>
) {
  return (
    <div class="@container/public-booking flex min-h-full flex-1 flex-col bg-panel text-ink">
      <div
        class={cn(
          'flex flex-1 flex-col px-4 @min-[640px]/public-booking:px-8',
          props.embedded ? 'py-4' : 'py-6 @min-[640px]/public-booking:py-10'
        )}
      >
        <div class="mx-auto flex w-full max-w-5xl flex-1 flex-col">
          <Show when={!props.embedded}>
            <div class="flex flex-wrap items-center justify-between gap-3">
              {props.branding ?? (
                <PublicBookingBrand target={props.brandTarget} />
              )}
              {/* A long language name moves it under the brand, still at the end. */}
              <div class="ml-auto">{props.languageSwitch}</div>
            </div>
          </Show>
          <div
            class={cn(
              !props.embedded && 'mt-8 @min-[640px]/public-booking:mt-12'
            )}
          >
            {props.children}
          </div>
          <Show when={!props.embedded}>
            <p class="mt-auto pt-8 text-center text-xs text-ink-muted">
              {t('bookingPage.schedulingByMacro')}
            </p>
          </Show>
        </div>
      </div>
    </div>
  );
}

export function PublicBookingBrand(props: { target?: '_blank' }) {
  return (
    <a
      href="https://macro.com"
      aria-label={t('bookingPage.brandLabel')}
      target={props.target}
      rel={props.target ? 'noopener noreferrer' : undefined}
      class="inline-flex items-center gap-2 text-sm font-semibold tracking-tight"
    >
      Macro{' '}
      <span class="font-normal text-ink-muted">
        / {t('bookingPage.brandProduct')}
      </span>
    </a>
  );
}
