import { formatLocale, t } from '@app/lib/i18n';
import { formatDuration } from '@core/util/duration';
import { fireAndForget } from '@core/util/fireAndForget';
import CorvuCalendar from '@corvu/calendar';
import { Button, cn, Spinner } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Index,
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
  guestWeekdays,
} from './booking-page-text';
import { Field, TextArea, TextInput, TimeZoneInput } from './fields';
import { keyboardAdrift, returnKeyboard } from './keyboard-adrift';

// The app's phone touch target; desktop keeps the compact sizes.
const phoneTapSize = 'touch:min-h-11';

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
    .with('taken', () => t('bookingPage.timeTaken'))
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

/** A UTC day as the local midnight the month grid counts in. */
function localDay(day: Date) {
  return new Date(day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate());
}

export type BookingGuestDetails = {
  name: string;
  email: string;
  answers: Record<string, string>;
  formResponseRowId?: string;
};

/** The UTC day of one of the month grid's local midnights. */
function utcDay(day: Date) {
  return new Date(Date.UTC(day.getFullYear(), day.getMonth(), day.getDate()));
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
  /** Details already collected before this picker opened. */
  guest?: BookingGuestDetails;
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
  const dayInZone = createMemo(
    () =>
      new Intl.DateTimeFormat('en', {
        timeZone: zone(),
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
      })
  );
  const today = () => {
    const parts = dayInZone().formatToParts(new Date());
    return ['year', 'month', 'day']
      .map((k) => parts.find((p) => p.type === k)?.value)
      .join('-');
  };
  const currentMonth = () => new Date(`${today().slice(0, 7)}-01T00:00:00Z`);
  const [month, setMonth] = createSignal(currentMonth());
  const todayInGrid = () => localDay(new Date(`${today()}T00:00:00Z`));
  // The month grid's Tab stop, held here so it outlives the grid, which
  // remounts on the way back from the details step.
  const [focusedDay, setFocusedDay] = createSignal(todayInGrid());
  // Left to corvu, a new month keeps the focused date even past its end
  // (Jan 31 becomes March 3 while February shows), leaving no Tab stop: move
  // it into the month first, capped at its last day and never before today.
  const showMonth = (next: Date) => {
    setMonth(utcDay(next));
    const day = focusedDay();
    if (
      day.getFullYear() === next.getFullYear() &&
      day.getMonth() === next.getMonth()
    )
      return;
    const last = new Date(next.getFullYear(), next.getMonth() + 1, 0);
    const kept = new Date(
      next.getFullYear(),
      next.getMonth(),
      Math.min(day.getDate(), last.getDate())
    );
    setFocusedDay(kept < todayInGrid() ? todayInGrid() : kept);
  };
  let refreshButton: HTMLButtonElement | undefined;
  let detailsHeading: HTMLHeadingElement | undefined;
  let timesList: HTMLDivElement | undefined;
  let flowAlert: HTMLParagraphElement | undefined;
  let finishStatus: HTMLDivElement | undefined;
  let confirmButton: HTMLButtonElement | undefined;
  // Sending disables the focused field or button, which drops the keyboard to
  // the page: the finishing status holds it, then Try again.
  createEffect(
    on(
      flow.finishState,
      (state) => {
        if (!state || !keyboardAdrift(finishStatus)) return;
        if (state === 'paused') confirmButton?.focus();
        else finishStatus?.focus();
      },
      { defer: true }
    )
  );
  // Each step replaces the other, so the keyboard follows: to the details
  // step's heading, and back to the time that was chosen.
  const chooseTime = (startsAt: string) => {
    flow.select(startsAt);
    detailsHeading?.focus();
  };
  const backToTimes = () => {
    const chosen = flow.selected();
    flow.back();
    if (flow.selected()) return;
    timesList
      ?.querySelector<HTMLButtonElement>(`[data-starts-at="${chosen}"]`)
      ?.focus();
  };
  const choose = (value: string) => {
    setDate(value);
    fireAndForget(flow.chooseDate(event().id, value, zone()), 'scheduling');
  };
  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (props.preview) return;
    const sentFrom = document.activeElement;
    const booking = event();
    setHeld(booking);
    await flow.submit(booking.id, {
      name: props.guest?.name ?? name(),
      email: props.guest?.email ?? email(),
      formResponseRowId: props.guest?.formResponseRowId,
      answers: {
        ...Object.fromEntries(
          booking.questions.flatMap(({ id }) => {
            const answer = props.guest?.answers[id];
            return answer ? [[id, answer]] : [];
          })
        ),
        ...answers(),
      },
      timeZone: zone(),
    });
    const receipt = flow.receipt();
    if (receipt) props.onReceipt(receipt);
    if (!flow.finishing()) setHeld(undefined);
    if (receipt || flow.finishing()) return;
    // A time no longer free goes back to the day's times, and the keyboard to
    // the alert above them, which a phone would otherwise scroll out of view;
    // another refusal keeps the details, under its alert.
    if (flow.error() === 'taken') {
      if (keyboardAdrift()) flowAlert?.focus();
    } else returnKeyboard(sentFrom, detailsHeading, finishStatus);
  };
  return (
    <section class="@container overflow-hidden rounded-2xl border border-edge-muted bg-surface-1 text-ink">
      <div class="grid @3xl:grid-cols-[260px_minmax(0,1fr)]">
        <aside class="border-b border-edge-muted bg-surface-0 p-5 touch:@max-md:px-3 @md:p-7 @3xl:border-r @3xl:border-b-0">
          <Show when={props.profile.name}>
            <p class="mb-2 text-sm text-ink-muted">{props.profile.name}</p>
          </Show>
          <h2 class="text-2xl font-semibold tracking-tight">{event().title}</h2>
          <div class="mt-5 flex flex-wrap gap-x-4 gap-y-2 text-xs text-ink-muted @3xl:flex-col">
            <p>{formatDuration(event().durationMinutes, formatLocale())}</p>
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
                class={phoneTapSize}
                value={zone()}
                disabled={locked()}
                onChange={(value) => {
                  setZone(value);
                  setMonth(currentMonth());
                  setFocusedDay(todayInGrid());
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
            class="flex items-center gap-5 border-b border-edge-muted px-5 py-4 text-xs touch:@max-md:px-3 @md:px-7"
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
          <div class="@container/booking-content p-5 touch:@max-md:px-3 @md:p-7">
            <Show when={flow.error()}>
              {(error) => (
                <p
                  ref={flowAlert}
                  role="alert"
                  tabIndex={-1}
                  class="mb-5 rounded-lg bg-surface-0 p-3 text-sm text-failure outline-none"
                >
                  {flowErrorMessage(error())}
                </p>
              )}
            </Show>
            <Show when={flow.finishState()}>
              {(state) => (
                <div
                  ref={finishStatus}
                  role="status"
                  tabIndex={-1}
                  class="mb-5 flex items-start gap-3 rounded-lg bg-surface-0 p-3 text-sm outline-none"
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
                    class={cn('self-start', phoneTapSize)}
                    onClick={backToTimes}
                    disabled={locked()}
                  >
                    ← {t('bookingPage.chooseAnotherTime')}
                  </Button>
                  <div>
                    <h3
                      ref={detailsHeading}
                      tabIndex={-1}
                      class="text-lg font-semibold outline-none"
                    >
                      {t('bookingPage.yourDetails')}
                    </h3>
                    <Show
                      when={props.guest}
                      fallback={
                        <p class="mt-1 text-sm text-ink-muted">
                          {t('bookingPage.detailsHint')}
                        </p>
                      }
                    >
                      {(guest) => (
                        <p class="mt-1 break-words text-sm text-ink-muted">
                          {guest().name} · {guest().email}
                        </p>
                      )}
                    </Show>
                  </div>
                  <Show when={!props.guest}>
                    <Field label={t('bookingPage.name')}>
                      <TextInput
                        class={phoneTapSize}
                        required
                        disabled={locked()}
                        autocomplete="name"
                        value={name()}
                        onInput={(e) => setName(e.currentTarget.value)}
                      />
                    </Field>
                    <Field label={t('bookingPage.email')}>
                      <TextInput
                        class={phoneTapSize}
                        type="email"
                        disabled={locked()}
                        required
                        autocomplete="email"
                        value={email()}
                        onInput={(e) => setEmail(e.currentTarget.value)}
                      />
                    </Field>
                  </Show>
                  <For
                    each={event().questions.filter(
                      ({ id }) => !props.guest?.answers[id]
                    )}
                  >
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
                    ref={confirmButton}
                    type="submit"
                    variant="primary"
                    class={phoneTapSize}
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
                <CorvuCalendar
                  mode="single"
                  startOfWeek={0}
                  value={
                    date() ? localDay(new Date(`${date()}T00:00:00Z`)) : null
                  }
                  month={localDay(month())}
                  onMonthChange={showMonth}
                  focusedDay={focusedDay()}
                  onFocusedDayChange={setFocusedDay}
                  disabled={(day) => dateKey(utcDay(day)) < today()}
                >
                  {(calendar) => (
                    <div class="min-w-0">
                      <div class="flex items-center justify-between gap-2">
                        <CorvuCalendar.Label
                          as="span"
                          class="text-sm font-medium"
                        >
                          {formatGuestMonth(month())}
                        </CorvuCalendar.Label>
                        <div class="flex gap-1">
                          <CorvuCalendar.Nav
                            as={Button}
                            action="prev-month"
                            aria-label={t('bookingPage.previousMonth')}
                            tooltip={t('bookingPage.previousMonth')}
                            type="button"
                            variant="ghost"
                            class={cn(phoneTapSize, 'touch:min-w-11')}
                            disabled={month() <= currentMonth()}
                          >
                            ‹
                          </CorvuCalendar.Nav>
                          <CorvuCalendar.Nav
                            as={Button}
                            action="next-month"
                            aria-label={t('bookingPage.nextMonth')}
                            tooltip={t('bookingPage.nextMonth')}
                            type="button"
                            variant="ghost"
                            class={cn(phoneTapSize, 'touch:min-w-11')}
                          >
                            ›
                          </CorvuCalendar.Nav>
                        </div>
                      </div>
                      <CorvuCalendar.Table class="mt-3 w-full table-fixed border-collapse touch:@max-md:-mx-1 touch:@max-md:w-[calc(100%+0.5rem)]">
                        <thead>
                          <tr>
                            <Index each={guestWeekdays()}>
                              {(weekday) => (
                                <CorvuCalendar.HeadCell
                                  abbr={weekday().name}
                                  class="py-2 text-center text-xs font-normal text-ink-muted"
                                >
                                  {weekday().initial}
                                </CorvuCalendar.HeadCell>
                              )}
                            </Index>
                          </tr>
                        </thead>
                        <tbody>
                          <Index each={calendar.weeks}>
                            {(week) => (
                              <tr>
                                <Index each={week()}>
                                  {(day) => (
                                    <CorvuCalendar.Cell class="p-0.5 touch:@max-md:p-0">
                                      <Show
                                        when={
                                          day().getMonth() ===
                                          calendar.month.getMonth()
                                        }
                                      >
                                        <CorvuCalendar.CellTrigger
                                          // A plain day, as in the date pickers: a ghost
                                          // Button shows no keyboard focus.
                                          day={day()}
                                          month={calendar.month}
                                          type="button"
                                          class="flex aspect-square w-full items-center justify-center rounded-full border border-transparent text-sm font-medium text-ink-muted transition-colors not-touch:not-data-selected:hover:bg-button-tertiary-hover not-touch:not-data-selected:hover:text-ink focus-visible:ring-2 focus-visible:ring-accent disabled:pointer-events-none disabled:opacity-45 data-selected:border-border-secondary data-selected:bg-button-secondary-pressed data-selected:text-ink dark-mode:data-selected:border-transparent motion-reduce:transition-none"
                                          aria-label={formatGuestDay(
                                            utcDay(day())
                                          )}
                                          onClick={() =>
                                            choose(dateKey(utcDay(day())))
                                          }
                                        >
                                          {day().getDate()}
                                        </CorvuCalendar.CellTrigger>
                                      </Show>
                                    </CorvuCalendar.Cell>
                                  )}
                                </Index>
                              </tr>
                            )}
                          </Index>
                        </tbody>
                      </CorvuCalendar.Table>
                    </div>
                  )}
                </CorvuCalendar>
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
                        class={phoneTapSize}
                        onClick={() => choose(date())}
                      >
                        {t('bookingPage.refresh')}
                      </Button>
                    </div>
                    <Switch
                      fallback={
                        <div
                          ref={timesList}
                          class="grid grid-cols-2 gap-2 @lg/booking-content:grid-cols-1"
                        >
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
                                // A secondary Button shows keyboard focus only
                                // as darker text, so the times take the days' ring.
                                class={cn(
                                  phoneTapSize,
                                  'focus-visible:ring-2 focus-visible:ring-accent'
                                )}
                                data-starts-at={slot.startsAt}
                                onClick={() => chooseTime(slot.startsAt)}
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
                            class={phoneTapSize}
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
