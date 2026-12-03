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
      <Switch fallback={<p>Loading booking page…</p>}>
        <Match when={props.failure === 'invalid-link'}>
          <p>This booking page is unavailable.</p>
        </Match>
        <Match when={props.failure === 'unreachable'}>
          <p>We could not load this booking page.</p>
          <Button variant="secondary" onClick={() => props.onRetry()}>
            Try again
          </Button>
        </Match>
      </Switch>
    </div>
  );
}
