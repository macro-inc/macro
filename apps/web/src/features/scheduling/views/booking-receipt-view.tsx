import { fireAndForget } from '@core/util/fireAndForget';
import { Button, cn } from '@ui';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { RescheduleForm } from '../components/reschedule-form';
import type { ChangeStatus } from '../core/booking-change';
import type { ReceiptFailure } from '../core/booking-error';
import { bookingAbandoned } from '../core/booking-list';
import type { Booking, BookingReceipt } from '../core/types';

type ChangeKind = ChangeStatus['kind'];

function statusIcon(booking: Booking, changing: ChangeKind | undefined) {
  if (changing) return '◷';
  if (booking.status === 'confirmed') return '✓';
  if (booking.status === 'cancelled') return '−';
  if (bookingAbandoned(booking)) return '!';
  return '◷';
}

function heading(booking: Booking, changing: ChangeKind | undefined) {
  if (changing === 'cancel') return 'Cancelling your booking';
  if (changing === 'move') return 'Moving your booking';
  if (booking.status === 'cancelled') return 'Booking cancelled';
  if (booking.status === 'pending') return 'Booking requested';
  if (booking.status === 'confirmed') return 'You’re booked';
  if (bookingAbandoned(booking)) return 'Not added to your host’s calendar';
  if (booking.status === 'failed') return 'We’re updating your booking';
  // A booking is processing while it is made, moved or cancelled.
  return 'Updating your booking';
}

function statusNote(booking: Booking, changing: ChangeKind | undefined) {
  if (changing || booking.status === 'processing')
    return 'We’re updating your host’s calendar, and this page updates by itself.';
  if (booking.status === 'pending')
    return 'Your host will confirm this meeting. The time is held while they review it.';
  if (booking.status === 'confirmed')
    return 'A calendar invitation has been sent to your email.';
  if (bookingAbandoned(booking))
    return 'This booking isn’t confirmed. Cancel it to free the time.';
  if (booking.status === 'failed')
    return 'Your time is reserved. We’re retrying the calendar update automatically; keep this page to check its status and avoid making another booking.';
  return '';
}

const CANCEL_FAILED =
  'Cancellation failed. Your booking has not been marked cancelled. Please try again.';

function changeFailure(kind: ChangeKind) {
  return match(kind)
    .with('cancel', () => CANCEL_FAILED)
    .with(
      'move',
      () =>
        'Rescheduling failed. Your booking stays at its original time. Please try again.'
    )
    .exhaustive();
}

function ReceiptFallback(props: {
  failure?: ReceiptFailure;
  onRetry: () => void;
}) {
  return (
    <Switch fallback={<p>Loading booking…</p>}>
      <Match when={props.failure === 'invalid-link'}>
        <p>
          This booking link isn’t valid. Open it again from your calendar
          invitation.
        </p>
      </Match>
      <Match when={props.failure === 'unreachable'}>
        <p>
          We could not load this booking. Keep this private link and try again
          before making another booking.
        </p>
        <div class="mt-6 flex">
          <Button variant="secondary" onClick={() => props.onRetry()}>
            Try again
          </Button>
        </div>
      </Match>
    </Switch>
  );
}

export function BookingReceiptView(props: {
  receipt?: BookingReceipt;
  /** Why the receipt could not be read, once its reads have given up. */
  failure?: ReceiptFailure;
  onRetry: () => void;
  /** The visitor's own change whose answer was lost, while the receipt follows it. */
  change?: ChangeStatus;
  /**
   * Resolves to the booking the cancellation returned, or nothing when its
   * answer was lost and `change` follows it instead.
   */
  cancel: () => Promise<Booking | undefined>;
  loadSlots: (
    date: string,
    timeZone: string
  ) => Promise<{ startsAt: string; endsAt: string }[]>;
  reschedule: (start: string) => Promise<void>;
  /** Shown inside another Macro page, which already frames the receipt. */
  embedded?: boolean;
}) {
  const [confirm, setConfirm] = createSignal(false);
  const [rescheduling, setRescheduling] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal('');
  const changing = () =>
    props.change?.progress === 'in-flight' ? props.change.kind : undefined;
  const alert = () =>
    error() ||
    (props.change?.progress === 'not-applied'
      ? changeFailure(props.change.kind)
      : '');
  const cancel = async () => {
    if (busy()) return;
    setError('');
    setBusy(true);
    try {
      const booking = await props.cancel();
      setRescheduling(false);
      setConfirm(false);
      if (booking && bookingAbandoned(booking))
        setError(
          'The cancellation didn’t reach your host’s calendar. Please try again later.'
        );
    } catch {
      setError(CANCEL_FAILED);
    } finally {
      setBusy(false);
    }
  };
  return (
    <main
      class={cn(
        'min-h-screen bg-panel px-4 text-ink',
        props.embedded ? 'py-4' : 'py-10 sm:py-16'
      )}
    >
      <div class="mx-auto max-w-xl rounded-2xl border border-edge-muted bg-surface-1 p-6 sm:p-9">
        <Show
          when={props.receipt}
          fallback={
            <ReceiptFallback failure={props.failure} onRetry={props.onRetry} />
          }
        >
          {(r) => (
            <>
              <div
                aria-hidden="true"
                class="mb-5 flex size-12 items-center justify-center rounded-full bg-accent-bg text-xl text-accent"
              >
                {statusIcon(r().booking, changing())}
              </div>
              <h1 class="text-2xl font-semibold tracking-tight">
                {heading(r().booking, changing())}
              </h1>
              <div class="mt-6 rounded-xl bg-surface-0 p-5">
                <h2 class="font-semibold">{r().booking.title}</h2>
                <dl class="mt-4 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-3 text-sm">
                  <dt class="text-ink-muted">When</dt>
                  <dd>
                    {new Date(r().booking.startsAt).toLocaleString([], {
                      dateStyle: 'full',
                      timeStyle: 'short',
                      timeZone: r().booking.timeZone,
                    })}
                  </dd>
                  <dt class="text-ink-muted">Time zone</dt>
                  <dd class="break-words">
                    {r().booking.timeZone.replaceAll('_', ' ')}
                  </dd>
                  <Show when={r().booking.location}>
                    <dt class="text-ink-muted">Where</dt>
                    <dd class="break-words">{r().booking.location}</dd>
                  </Show>
                  <dt class="text-ink-muted">Guest</dt>
                  <dd class="min-w-0 break-words">
                    {r().booking.name}
                    <span class="mt-1 block text-xs text-ink-muted">
                      {r().booking.email}
                    </span>
                  </dd>
                </dl>
              </div>
              <Show when={r().booking.status !== 'cancelled'}>
                <p class="mt-5 text-sm text-ink-muted">
                  {statusNote(r().booking, changing())}
                </p>
                <Show when={changing() !== 'cancel'}>
                  <p class="mt-4 text-xs leading-relaxed text-ink-muted">
                    {bookingAbandoned(r().booking)
                      ? 'Keep this private link to cancel your booking.'
                      : 'Keep this private link to reschedule or cancel your booking.'}
                  </p>
                </Show>
              </Show>
              <Show
                when={
                  !changing() &&
                  (r().booking.status === 'confirmed' ||
                    r().booking.status === 'pending' ||
                    bookingAbandoned(r().booking))
                }
              >
                <div class="mt-6 flex flex-wrap gap-2 border-t border-edge-muted pt-6">
                  <Show when={r().booking.status !== 'failed'}>
                    <Button
                      variant="secondary"
                      disabled={busy()}
                      onClick={() => {
                        setConfirm(false);
                        setRescheduling(true);
                      }}
                    >
                      Reschedule
                    </Button>
                  </Show>
                  <Button
                    variant="secondary"
                    disabled={busy()}
                    onClick={() => {
                      setRescheduling(false);
                      setConfirm(true);
                    }}
                  >
                    Cancel booking
                  </Button>
                  <Show when={confirm()}>
                    <Button
                      variant="secondary"
                      disabled={busy()}
                      onClick={() => fireAndForget(cancel(), 'scheduling')}
                    >
                      {busy() ? 'Cancelling…' : 'Confirm cancellation'}
                    </Button>
                    <Button
                      variant="ghost"
                      disabled={busy()}
                      onClick={() => setConfirm(false)}
                    >
                      Keep booking
                    </Button>
                  </Show>
                </div>
              </Show>
              <Show
                when={
                  rescheduling() &&
                  (r().booking.status === 'pending' ||
                    r().booking.status === 'confirmed')
                }
              >
                <RescheduleForm
                  load={props.loadSlots}
                  submit={async (start) => {
                    setError('');
                    setBusy(true);
                    try {
                      await props.reschedule(start);
                      setRescheduling(false);
                    } finally {
                      setBusy(false);
                    }
                  }}
                  onCancel={() => setRescheduling(false)}
                />
              </Show>
              <Show when={alert() && r().booking.status !== 'cancelled'}>
                <p role="alert" class="mt-4 text-sm text-failure">
                  {alert()}
                </p>
              </Show>
            </>
          )}
        </Show>
      </div>
      <p class="mt-7 text-center text-xs text-ink-muted">Scheduling by Macro</p>
    </main>
  );
}
