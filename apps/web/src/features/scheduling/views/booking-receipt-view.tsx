import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, cn } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import { formatGuestDateTime } from '../components/booking-page-text';
import { keyboardAdrift, returnKeyboard } from '../components/keyboard-adrift';
import { RescheduleForm } from '../components/reschedule-form';
import type { ChangeStatus } from '../core/booking-change';
import type { LinkFailure } from '../core/booking-error';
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
  if (changing === 'cancel') return t('bookingPage.cancelling');
  if (changing === 'move') return t('bookingPage.moving');
  if (booking.status === 'cancelled') return t('bookingPage.cancelled');
  if (booking.status === 'pending') return t('bookingPage.requested');
  if (booking.status === 'confirmed') return t('bookingPage.booked');
  if (bookingAbandoned(booking)) return t('bookingPage.notOnCalendar');
  if (booking.status === 'failed') return t('bookingPage.retryingUpdate');
  // A booking is processing while it is made, moved or cancelled.
  return t('bookingPage.updating');
}

function statusNote(booking: Booking, changing: ChangeKind | undefined) {
  if (changing || booking.status === 'processing')
    return t('bookingPage.updatingNote');
  if (booking.status === 'pending') return t('bookingPage.requestedNote');
  if (booking.status === 'confirmed') return t('bookingPage.bookedNote');
  if (bookingAbandoned(booking)) return t('bookingPage.notOnCalendarNote');
  if (booking.status === 'failed') return t('bookingPage.retryingUpdateNote');
  return '';
}

/**
 * A change the visitor made here that failed: the cancellation was refused,
 * it never reached the host's calendar, or a change whose answer was lost
 * turned out not to apply.
 */
type ChangeError = 'cancel-failed' | 'cancel-not-on-calendar' | 'move-failed';

function changeErrorMessage(error: ChangeError) {
  return match(error)
    .with('cancel-failed', () => t('bookingPage.cancelFailed'))
    .with('cancel-not-on-calendar', () => t('bookingPage.cancelNotOnCalendar'))
    .with('move-failed', () => t('bookingPage.moveFailed'))
    .exhaustive();
}

function changeFailure(kind: ChangeKind): ChangeError {
  return match(kind)
    .with('cancel', (): ChangeError => 'cancel-failed')
    .with('move', (): ChangeError => 'move-failed')
    .exhaustive();
}

function ReceiptFallback(props: {
  failure?: LinkFailure;
  onRetry: () => void;
}) {
  return (
    <Switch fallback={<p>{t('bookingPage.receiptLoading')}</p>}>
      <Match when={props.failure === 'invalid-link'}>
        <p>{t('bookingPage.receiptInvalid')}</p>
      </Match>
      <Match when={props.failure === 'unreachable'}>
        <p>{t('bookingPage.receiptUnreachable')}</p>
        <div class="mt-6 flex">
          <Button variant="secondary" onClick={() => props.onRetry()}>
            {t('common.tryAgain')}
          </Button>
        </div>
      </Match>
    </Switch>
  );
}

export function BookingReceiptView(props: {
  receipt?: BookingReceipt;
  /** Why the receipt could not be read, once its reads have given up. */
  failure?: LinkFailure;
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
  let receiptHeading: HTMLHeadingElement | undefined;
  let rescheduleButton: HTMLButtonElement | undefined;
  let cancelButton: HTMLButtonElement | undefined;
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<ChangeError>();
  const changing = () =>
    props.change?.progress === 'in-flight' ? props.change.kind : undefined;
  // What the heading says. A booking just made arrives with the keyboard on
  // the page, since sending disabled the button that sent it, and a cancel or
  // a new time removes the buttons that made it: the heading takes the
  // keyboard. A read that changes none of it moves nothing.
  const shown = createMemo(() =>
    props.receipt
      ? `${props.receipt.booking.status}|${props.receipt.booking.startsAt}|${changing() ?? ''}`
      : undefined
  );
  createEffect(
    on(shown, (state) => {
      if (state && keyboardAdrift()) receiptHeading?.focus();
    })
  );
  const alert = (): ChangeError | undefined =>
    error() ??
    (props.change?.progress === 'not-applied'
      ? changeFailure(props.change.kind)
      : undefined);
  const cancel = async () => {
    if (busy()) return;
    const sentFrom = document.activeElement;
    setError(undefined);
    setBusy(true);
    try {
      const booking = await props.cancel();
      setRescheduling(false);
      setConfirm(false);
      if (booking && bookingAbandoned(booking))
        setError('cancel-not-on-calendar');
    } catch {
      setError('cancel-failed');
    } finally {
      setBusy(false);
    }
    // A refused cancel keeps its buttons, under the alert.
    returnKeyboard(sentFrom, receiptHeading);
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
              <h1
                ref={receiptHeading}
                tabIndex={-1}
                class="text-2xl font-semibold tracking-tight outline-none"
              >
                {heading(r().booking, changing())}
              </h1>
              <div class="mt-6 rounded-xl bg-surface-0 p-5">
                <h2 class="font-semibold">{r().booking.title}</h2>
                <dl class="mt-4 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-3 text-sm">
                  <dt class="text-ink-muted">{t('bookingPage.when')}</dt>
                  <dd>
                    {formatGuestDateTime(
                      r().booking.startsAt,
                      r().booking.timeZone
                    )}
                  </dd>
                  <dt class="text-ink-muted">{t('bookingPage.timeZone')}</dt>
                  <dd class="break-words">
                    {r().booking.timeZone.replaceAll('_', ' ')}
                  </dd>
                  <Show when={r().booking.location}>
                    <dt class="text-ink-muted">{t('bookingPage.where')}</dt>
                    <dd class="break-words">{r().booking.location}</dd>
                  </Show>
                  <dt class="text-ink-muted">{t('bookingPage.guest')}</dt>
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
                      ? t('bookingPage.keepLinkToCancel')
                      : t('bookingPage.keepLinkToChange')}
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
                      ref={rescheduleButton}
                      variant="secondary"
                      disabled={busy()}
                      onClick={() => {
                        setConfirm(false);
                        setRescheduling(true);
                      }}
                    >
                      {t('bookingPage.reschedule')}
                    </Button>
                  </Show>
                  <Button
                    ref={cancelButton}
                    variant="secondary"
                    disabled={busy()}
                    onClick={() => {
                      setRescheduling(false);
                      setConfirm(true);
                    }}
                  >
                    {t('bookingPage.cancelBooking')}
                  </Button>
                  <Show when={confirm()}>
                    <Button
                      variant="secondary"
                      disabled={busy()}
                      onClick={() => fireAndForget(cancel(), 'scheduling')}
                    >
                      {busy()
                        ? t('bookingPage.cancellingShort')
                        : t('bookingPage.confirmCancellation')}
                    </Button>
                    <Button
                      variant="ghost"
                      disabled={busy()}
                      onClick={() => {
                        setConfirm(false);
                        cancelButton?.focus();
                      }}
                    >
                      {t('bookingPage.keepBooking')}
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
                    setError(undefined);
                    setBusy(true);
                    try {
                      await props.reschedule(start);
                      setRescheduling(false);
                    } finally {
                      setBusy(false);
                    }
                    if (!rescheduling() && keyboardAdrift())
                      receiptHeading?.focus();
                  }}
                  onCancel={() => {
                    setRescheduling(false);
                    rescheduleButton?.focus();
                  }}
                />
              </Show>
              <Show when={r().booking.status !== 'cancelled' && alert()}>
                {(message) => (
                  <p role="alert" class="mt-4 text-sm text-failure">
                    {changeErrorMessage(message())}
                  </p>
                )}
              </Show>
            </>
          )}
        </Show>
      </div>
      <p class="mt-7 text-center text-xs text-ink-muted">
        {t('bookingPage.schedulingByMacro')}
      </p>
    </main>
  );
}
