import { BookingLanguageProvider } from '@app/features/scheduling/context/booking-language';
import { createBookingLanguage } from '@app/features/scheduling/primitives/booking-language';
import { t } from '@app/lib/i18n';
import { isTauri } from '@core/util/platform';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import { useNavigate } from '@solidjs/router';
import { Button } from '@ui';
import { type ParentProps, Show } from 'solid-js';

/**
 * Native webviews have no browser chrome, including on unavailable pages, and
 * these routes render outside the split layout that owns the app's history.
 * The booking pages share the language the visitor chose on one of them.
 */
export function PublicBookingShell(props: ParentProps) {
  const navigate = useNavigate();
  const framed = window.parent !== window;
  const showBack = () => isTauri() && !framed;
  const language = createBookingLanguage({ framed });

  return (
    <BookingLanguageProvider value={language}>
      <div class="min-h-0 flex-1 overflow-y-auto bg-page text-ink">
        <Show when={showBack()}>
          <header class="sticky top-0 z-10 flex bg-panel/95 px-2 pb-2 pt-[calc(var(--safe-top,0px)+0.5rem)] backdrop-blur-sm">
            <Button
              aria-label={t('bookingPage.backToMacro')}
              tooltip={t('bookingPage.backToMacro')}
              variant="ghost"
              size="icon-md"
              onClick={() => navigate('/', { replace: true })}
            >
              <ArrowLeftIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
            </Button>
          </header>
        </Show>
        {props.children}
      </div>
    </BookingLanguageProvider>
  );
}
