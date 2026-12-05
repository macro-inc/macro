import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Match, Switch } from 'solid-js';
import type { LinkFailure } from '../core/booking-error';

/** A booking page while its link is read, or once reading it has given up. */
export function BookingPageFallback(props: {
  failure?: LinkFailure;
  onRetry: () => void;
}) {
  return (
    <div class="flex flex-col items-center gap-6 p-12 text-center text-ink-muted">
      <Switch fallback={<p>{t('bookingPage.pageLoading')}</p>}>
        <Match when={props.failure === 'invalid-link'}>
          <p>{t('bookingPage.pageUnavailable')}</p>
        </Match>
        <Match when={props.failure === 'unreachable'}>
          <p>{t('bookingPage.pageUnreachable')}</p>
          <Button variant="secondary" onClick={() => props.onRetry()}>
            {t('common.tryAgain')}
          </Button>
        </Match>
      </Switch>
    </div>
  );
}
