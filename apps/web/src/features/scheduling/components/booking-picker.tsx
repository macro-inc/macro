import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Spinner } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import type { BookingReceipt, PublicEvent, PublicProfile } from '../core/types';
import {
  type BookingFlowError,
  type BookingSource,
  createBookingFlow,
  type FinishState,
} from '../primitives/booking-flow';
import {
  formatGuestDateTime,
  formatGuestDay,
  formatGuestMonth,
  formatGuestTime,
  guestMeetingPlace,
  guestWeekdayInitials,
} from './booking-page-text';
import { Field, TextArea, TextInput, TimeZoneInput } from './fields';

function finishTitle(state: FinishState) {
  return match(state)
    .with('resending', () => t('bookingPage.finishingTitle'))
    .with('slow', () => t('bookingPage.slowTitle'))
    .with('paused', () => t('bookingPage.pausedTitle'))
    .exhaustive();
}

function finishHint(state: FinishState) {
  return match(state)
    .with('resending', () => t('bookingPage.finishingHint'))
    .with('slow', () => t('bookingPage.slowHint'))
    .with('paused', () => t('bookingPage.pausedHint'))
    .exhaustive();
}

function flowErrorMessage(error: BookingFlowError) {
  return match(error)
    .with('rejected', () => t('bookingPage.requestRejected'))
    .exhaustive();
}

function submitLabel(state: {
  preview?: boolean;
  finishState?: FinishState;
  finishing: boolean;
  submitting: boolean;
  requiresConfirmation: boolean;
}) {
  if (state.preview) return t('bookingPage.previewOnly');
  if (state.finishState === 'paused') return t('common.tryAgain');
  if (state.finishing) return t('bookingPage.finishingBooking');
  if (state.submitting) return t('bookingPage.booking');
  return state.requiresConfirmation
    ? t('bookingPage.requestBooking')
    : t('bookingPage.confirmBooking');
}

function dateKey(date: Date) {
  return date.toISOString().slice(0, 10);
}

/**
 * Books one event: date and time selection, attendee details, and submission.
 * Sized by its own container, so it fits a page card or a form column.
 */
export function BookingPicker(props: {
  profile: PublicProfile;
  event: PublicEvent;
  source: BookingSource;
  onReceipt: (receipt: BookingReceipt) => void;
  /** Shows real availability but never books: an author's preview. */
  preview?: boolean;
}) {
  const flow = createBookingFlow(props.source, props.profile.id);
  // An in-flight or finishing request stays on its own event until resolved,
  // so a retry never books an event other than the one on screen.
  const [held, setHeld] = createSignal<PublicEvent>();
  const event = () => held() ?? props.event;
  // Memoized so a refetched copy of the same event keeps the selection.
  const eventId = createMemo(() => event().id);
  const locked = () => flow.submitting() || flow.finishing();
  const [date, setDate] = createSignal('');
  const [zone, setZone] = createSignal(
    Intl.DateTimeFormat().resolvedOptions().timeZone
  );
  const [name, setName] = createSignal('');
  const [email, setEmail] = createSignal('');
  const [answers, setAnswers] = createSignal<Record<string, string>>({});
  createEffect(
    on(
      eventId,
      () => {
        setDate('');
        setAnswers({});
        flow.reset();
      },
      { defer: true }
    )
  );
  const today = () => {
    const parts = new Intl.DateTimeFormat('en', {
      timeZone: zone(),
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    }).formatToParts(new Date());
    return ['year', 'month', 'day']
      .map((k) => parts.find((p) => p.type === k)?.value)
      .join('-');
  };
  const currentMonth = () => new Date(`${today().slice(0, 7)}-01T00:00:00Z`);
  const [month, setMonth] = createSignal(currentMonth());
  const shiftMonth = (by: number) =>
    setMonth(
      new Date(
        Date.UTC(month().getUTCFullYear(), month().getUTCMonth() + by, 1)
      )
    );
  const days = () =>
    Array.from(
      {
        length: new Date(
          Date.UTC(month().getUTCFullYear(), month().getUTCMonth() + 1, 0)
        ).getUTCDate(),
      },
      (_, i) =>
        new Date(
          Date.UTC(month().getUTCFullYear(), month().getUTCMonth(), i + 1)
        )
    );
  let refreshButton: HTMLButtonElement | undefined;
  const choose = (value: string) => {
    setDate(value);
    fireAndForget(flow.chooseDate(event().id, value, zone()), 'scheduling');
  };
  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (props.preview) return;
    const booking = event();
    setHeld(booking);
    await flow.submit(booking.id, {
      name: name(),
      email: email(),
      answers: answers(),
      timeZone: zone(),
    });
    const receipt = flow.receipt();
    if (receipt) props.onReceipt(receipt);
    if (!flow.finishing()) setHeld(undefined);
  };
  return (
    <section class="@container overflow-hidden rounded-2xl border border-edge-muted bg-surface-1 text-ink">
      <div class="grid @3xl:grid-cols-[260px_minmax(0,1fr)]">
        <aside class="border-b border-edge-muted bg-surface-0 p-5 @md:p-7 @3xl:border-r @3xl:border-b-0">
          <Show when={props.profile.name}>
            <p class="mb-2 text-sm text-ink-muted">{props.profile.name}</p>
          </Show>
          <h2 class="text-2xl font-semibold tracking-tight">{event().title}</h2>
          <div class="mt-5 flex flex-wrap gap-x-4 gap-y-2 text-xs text-ink-muted @3xl:flex-col">
            <p>
              {t('bookingPage.minutes', { count: event().durationMinutes })}
            </p>
            <p>{guestMeetingPlace(event())}</p>
          </div>
          <Show when={event().description}>
            <p class="mt-5 whitespace-pre-wrap text-sm leading-relaxed text-ink-muted">
              {event().description}
            </p>
          </Show>
          <Show when={flow.selected()}>
            {(selected) => (
              <div class="mt-6 rounded-lg bg-accent-bg p-3 text-sm">
                <p class="text-xs font-medium text-ink-muted">
                  {t('bookingPage.selectedTime')}
                </p>
                <p class="mt-2 font-medium">
                  {formatGuestDateTime(selected(), zone())}
                </p>
              </div>
            )}
          </Show>
          <div class="mt-6">
            <Field label={t('bookingPage.yourTimeZone')}>
              <TimeZoneInput
                value={zone()}
                disabled={locked()}
                onChange={(value) => {
                  setZone(value);
                  setMonth(currentMonth());
                  setDate('');
                  flow.reset();
                }}
              />
            </Field>
          </div>
        </aside>
        <div class="min-w-0">
          <ol
            aria-label={t('bookingPage.progress')}
            class="flex items-center gap-5 border-b border-edge-muted px-5 py-4 text-xs @md:px-7"
          >
            <li
              aria-current={!flow.selected() ? 'step' : undefined}
              class={
                flow.selected() ? 'text-ink-muted' : 'font-medium text-ink'
              }
            >
              <span aria-hidden="true" class="mr-2">
                1.
              </span>
              {t('bookingPage.stepDateTime')}
            </li>
            <li
              aria-current={flow.selected() ? 'step' : undefined}
              class={
                flow.selected() ? 'font-medium text-ink' : 'text-ink-muted'
              }
            >
              <span aria-hidden="true" class="mr-2">
                2.
              </span>
              {t('bookingPage.yourDetails')}
            </li>
          </ol>
          <div class="@container/booking-content p-5 @md:p-7">
            <Show when={flow.error()}>
              {(error) => (
                <p
                  role="alert"
                  class="mb-5 rounded-lg bg-surface-0 p-3 text-sm text-failure"
                >
                  {flowErrorMessage(error())}
                </p>
              )}
            </Show>
            <Show when={flow.finishState()}>
              {(state) => (
                <div
                  role="status"
                  class="mb-5 flex items-start gap-3 rounded-lg bg-surface-0 p-3 text-sm"
                >
                  <Show when={state() !== 'paused'}>
                    <Spinner decorative size="sm" class="mt-0.5" />
                  </Show>
                  <div>
                    <p class="font-medium">{finishTitle(state())}</p>
                    <p class="mt-1 text-ink-muted">{finishHint(state())}</p>
                  </div>
                </div>
              )}
            </Show>
            <Show
              when={!flow.selected()}
              fallback={
                <form
                  class="mx-auto flex max-w-lg flex-col gap-5"
                  onSubmit={(e) => fireAndForget(submit(e), 'scheduling')}
                >
                  <Button
                    type="button"
                    variant="ghost"
                    class="self-start"
                    onClick={flow.back}
                    disabled={locked()}
                  >
                    ← {t('bookingPage.chooseAnotherTime')}
                  </Button>
                  <div>
                    <h3 class="text-lg font-semibold">
                      {t('bookingPage.yourDetails')}
                    </h3>
                    <p class="mt-1 text-sm text-ink-muted">
                      {t('bookingPage.detailsHint')}
                    </p>
                  </div>
                  <Field label={t('bookingPage.name')}>
                    <TextInput
                      required
                      disabled={locked()}
                      autocomplete="name"
                      value={name()}
                      onInput={(e) => setName(e.currentTarget.value)}
                    />
                  </Field>
                  <Field label={t('bookingPage.email')}>
                    <TextInput
                      type="email"
                      disabled={locked()}
                      required
                      autocomplete="email"
                      value={email()}
                      onInput={(e) => setEmail(e.currentTarget.value)}
                    />
                  </Field>
                  <For each={event().questions}>
                    {(q) => (
                      <Field label={`${q.label}${q.required ? ' *' : ''}`}>
                        <TextArea
                          disabled={locked()}
                          required={q.required}
                          value={answers()[q.id] ?? ''}
                          onInput={(e) =>
                            setAnswers({
                              ...answers(),
                              [q.id]: e.currentTarget.value,
                            })
                          }
                        />
                      </Field>
                    )}
                  </For>
                  <Button
                    type="submit"
                    variant="primary"
                    disabled={
                      (locked() && flow.finishState() !== 'paused') ||
                      props.preview
                    }
                  >
                    {submitLabel({
                      preview: props.preview,
                      finishState: flow.finishState(),
                      finishing: flow.finishing(),
                      submitting: flow.submitting(),
                      requiresConfirmation: event().requiresConfirmation,
                    })}
                  </Button>
                  <p class="text-xs leading-relaxed text-ink-muted">
                    {t('bookingPage.detailsShared')}
                  </p>
                </form>
              }
            >
              <h3 class="text-lg font-semibold">
                {t('bookingPage.selectDateTime')}
              </h3>
              <p class="mt-1 text-sm text-ink-muted">
                {t('bookingPage.timesInYourZone')}
              </p>
              <div class="mt-6 grid gap-6 @lg/booking-content:grid-cols-[minmax(220px,1fr)_160px]">
                <div class="min-w-0">
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-sm font-medium">
                      {formatGuestMonth(month())}
                    </span>
                    <div class="flex gap-1">
                      <Button
                        aria-label={t('bookingPage.previousMonth')}
                        tooltip={t('bookingPage.previousMonth')}
                        type="button"
                        variant="ghost"
                        disabled={month() <= currentMonth()}
                        onClick={() => shiftMonth(-1)}
                      >
                        ‹
                      </Button>
                      <Button
                        aria-label={t('bookingPage.nextMonth')}
                        tooltip={t('bookingPage.nextMonth')}
                        type="button"
                        variant="ghost"
                        onClick={() => shiftMonth(1)}
                      >
                        ›
                      </Button>
                    </div>
                  </div>
                  <div class="mt-3 grid grid-cols-7 gap-1">
                    <For each={guestWeekdayInitials()}>
                      {(day) => (
                        <span class="py-2 text-center text-xs text-ink-muted">
                          {day}
                        </span>
                      )}
                    </For>
                    <For each={Array.from({ length: month().getUTCDay() })}>
                      {() => <span />}
                    </For>
                    <For each={days()}>
                      {(d) => (
                        <Button
                          type="button"
                          variant={
                            date() === dateKey(d) ? 'secondary' : 'ghost'
                          }
                          class="h-auto w-full aspect-square"
                          aria-pressed={date() === dateKey(d)}
                          disabled={dateKey(d) < today()}
                          aria-label={formatGuestDay(d)}
                          onClick={() => choose(dateKey(d))}
                        >
                          {d.getUTCDate()}
                        </Button>
                      )}
                    </For>
                  </div>
                </div>
                <div class="border-t border-edge-muted pt-5 @lg/booking-content:border-t-0 @lg/booking-content:border-l @lg/booking-content:pl-5 @lg/booking-content:pt-0">
                  <Show
                    when={date()}
                    fallback={
                      <p class="text-sm leading-relaxed text-ink-muted">
                        {t('bookingPage.chooseDateForTimes')}
                      </p>
                    }
                  >
                    <div class="mb-3 flex items-center justify-between gap-1">
                      <h4 class="text-sm font-medium">
                        {t('bookingPage.availableTimes')}
                      </h4>
                      <Button
                        ref={refreshButton}
                        type="button"
                        size="sm"
                        variant="ghost"
                        onClick={() => choose(date())}
                      >
                        {t('bookingPage.refresh')}
                      </Button>
                    </div>
                    <Switch
                      fallback={
                        <div class="grid grid-cols-2 gap-2 @lg/booking-content:grid-cols-1">
                          <For
                            each={flow.slots()}
                            fallback={
                              <p class="col-span-full text-sm leading-relaxed text-ink-muted">
                                {t('bookingPage.noTimes')}
                              </p>
                            }
                          >
                            {(slot) => (
                              <Button
                                type="button"
                                variant="secondary"
                                onClick={() => flow.select(slot.startsAt)}
                              >
                                {formatGuestTime(slot.startsAt, zone())}
                              </Button>
                            )}
                          </For>
                        </div>
                      }
                    >
                      <Match when={flow.loading()}>
                        <p role="status" class="text-sm text-ink-muted">
                          {t('bookingPage.checkingCalendars')}
                        </p>
                      </Match>
                      <Match when={flow.timesFailed()}>
                        <div class="flex flex-col items-start gap-3">
                          <p
                            role="alert"
                            class="text-sm leading-relaxed text-ink-muted"
                          >
                            {t('bookingPage.timesFailed')}
                          </p>
                          <Button
                            type="button"
                            variant="secondary"
                            onClick={() => {
                              // Try again unmounts while the day is read again,
                              // so the keyboard waits on Refresh.
                              refreshButton?.focus();
                              choose(date());
                            }}
                          >
                            {t('common.tryAgain')}
                          </Button>
                        </div>
                      </Match>
                    </Switch>
                  </Show>
                </div>
              </div>
            </Show>
          </div>
        </div>
      </div>
    </section>
  );
}
