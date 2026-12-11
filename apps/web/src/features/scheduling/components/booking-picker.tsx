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
import type {
  BookingReceipt,
  BookingRequest,
  PublicEvent,
  PublicProfile,
} from '../core/types';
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

/** The UTC day of one of the month grid's local midnights. */
function utcDay(day: Date) {
  return new Date(Date.UTC(day.getFullYear(), day.getMonth(), day.getDate()));
}

export type BookingGuestDetails = Pick<
  BookingRequest,
  'name' | 'email' | 'answers'
>;

/**
 * Books one event: date and time selection, attendee details, and submission.
 * Sized by its own container, so it fits a page card or a form column.
 */
export function BookingPicker(props: {
  profile: PublicProfile;
  event: PublicEvent;
  source: BookingSource;
  onReceipt: (receipt: BookingReceipt) => void;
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
  const shownMonth = () => flow.month() ?? today().slice(0, 7);
  const month = () => new Date(`${shownMonth()}-01T00:00:00Z`);
  const todayInGrid = () => localDay(new Date(`${today()}T00:00:00Z`));
  // The month grid's Tab stop, held here so it outlives the grid, which
  // remounts on the way back from the details step.
  const [focusedDay, setFocusedDay] = createSignal(todayInGrid());
  // Whether the arrow keys or Page Up/Down left the month, which corvu reports
  // before it redraws the grid, so the keyboard is still on the old month.
  let keyboardLeftMonth = false;
  const loadMonth = (next: Date) => {
    keyboardLeftMonth = !!monthGrid?.contains(document.activeElement);
    const shown = flow.showMonth(
      eventId(),
      dateKey(utcDay(next)).slice(0, 7),
      zone()
    );
    keepFocusedDayIn(next);
    return shown;
  };
  const showMonth = (next: Date) => {
    fireAndForget(loadMonth(next), 'scheduling');
  };
  // Left to corvu, a new month keeps the focused date even past its end
  // (Jan 31 becomes March 3 while February shows), leaving no Tab stop: move
  // it into the month first, capped at its last day and never before today.
  const keepFocusedDayIn = (next: Date) => {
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
  // A day with no start time is disabled: before today, or, in the month
  // shown, not among its days with times (all of them while it loads). A
  // month whose days couldn't be read offers every day from today, each
  // reading its own times. Days of other months stay open to the arrow keys,
  // which show their month.
  const unavailable = (day: Date) => {
    const key = dateKey(utcDay(day));
    if (key < today()) return true;
    if (key.slice(0, 7) !== shownMonth()) return false;
    return match(flow.monthDays())
      .with({ status: 'loading' }, () => true)
      .with({ status: 'unknown' }, () => false)
      .with({ status: 'ready' }, (state) => !state.days.includes(key))
      .exhaustive();
  };
  // The shown month once read with no days, and the later month with times.
  const emptyMonth = createMemo(() => {
    const state = flow.monthDays();
    if (state.status !== 'ready' || state.days.length > 0) return undefined;
    return state.later;
  });
  const monthLoading = () => flow.monthDays().status === 'loading';
  // The month's days arrive after it shows: its Tab stop moves onto a day
  // with times, keeping the visitor's own when it has times. Set anew each
  // time, so a day reached by the arrow keys or Page Down takes the keyboard.
  // A month the keyboard reached that has no day to take it leaves it on Next
  // month; one whose days couldn't be read gives it back to the day it reached.
  createEffect(
    on(flow.monthDays, (state) => {
      if (state.status === 'loading') return;
      const byKeyboard = keyboardLeftMonth && keyboardAdrift();
      keyboardLeftMonth = false;
      if (state.status === 'unknown') {
        setFocusedDay(new Date(focusedDay()));
        return;
      }
      const kept = [dateKey(utcDay(focusedDay())), date()].find((day) =>
        state.days.includes(day)
      );
      const target = kept ?? state.days[0];
      if (target) setFocusedDay(localDay(new Date(`${target}T00:00:00Z`)));
      else if (byKeyboard) nextMonthButton?.focus();
    })
  );
  let refreshButton: HTMLButtonElement | undefined;
  let nextMonthButton: HTMLButtonElement | undefined;
  let monthGrid: HTMLTableElement | undefined;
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
  // A page opens on its first day with times, in a later month when this
  // one has none, unless the visitor picked a day first.
  const openFirstDay = async (from: string) => {
    const first = await flow.open(eventId(), from, zone());
    if (!first || date()) return;
    setFocusedDay(localDay(new Date(`${first}T00:00:00Z`)));
    choose(first);
  };
  const start = () => {
    setDate('');
    flow.reset();
    setFocusedDay(todayInGrid());
    fireAndForget(openFirstDay(today().slice(0, 7)), 'scheduling');
  };
  createEffect(
    on(eventId, () => {
      setAnswers({});
      start();
    })
  );
  // Go to a later month replaces itself with that month's days, so the
  // keyboard moves to the month's Tab stop, its first day with times.
  const goToMonth = async (later: string) => {
    const days = await loadMonth(localDay(new Date(`${later}-01T00:00:00Z`)));
    if (!days?.length || !keyboardAdrift()) return;
    monthGrid?.querySelector<HTMLButtonElement>('[tabindex="0"]')?.focus();
  };
  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (props.preview) return;
    const sentFrom = document.activeElement;
    const booking = event();
    setHeld(booking);
    const guest = props.guest;
    const prefilled = booking.questions.flatMap(({ id }) => {
      const answer = guest?.answers[id];
      return answer ? [[id, answer]] : [];
    });
    await flow.submit(booking.id, {
      name: guest?.name ?? name(),
      email: guest?.email ?? email(),
      answers: { ...Object.fromEntries(prefilled), ...answers() },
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
                  start();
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
                          <span class="block">{guest().name}</span>
                          <span class="block">{guest().email}</span>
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
                  disabled={unavailable}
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
                            ref={nextMonthButton}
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
                      <CorvuCalendar.Table
                        ref={monthGrid}
                        aria-busy={monthLoading() ? 'true' : undefined}
                        class="mt-3 w-full table-fixed border-collapse touch:@max-md:-mx-1 touch:@max-md:w-[calc(100%+0.5rem)]"
                      >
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
                      <Show when={emptyMonth()}>
                        {(later) => (
                          <div class="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2">
                            <p role="status" class="text-sm text-ink-muted">
                              {t('bookingPage.noTimesInMonth', {
                                month: formatGuestMonth(month()),
                              })}
                            </p>
                            <Show
                              when={(() => {
                                const next = later();
                                return next.status === 'found'
                                  ? next.month
                                  : undefined;
                              })()}
                            >
                              {(next) => (
                                <Button
                                  type="button"
                                  variant="secondary"
                                  size="sm"
                                  class={phoneTapSize}
                                  onClick={() =>
                                    fireAndForget(
                                      goToMonth(next()),
                                      'scheduling'
                                    )
                                  }
                                >
                                  {t('bookingPage.goToMonth', {
                                    month: formatGuestMonth(
                                      new Date(`${next()}-01T00:00:00Z`)
                                    ),
                                  })}
                                </Button>
                              )}
                            </Show>
                          </div>
                        )}
                      </Show>
                    </div>
                  )}
                </CorvuCalendar>
                <Show when={!emptyMonth()}>
                  <div class="border-t border-edge-muted pt-5 @lg/booking-content:border-t-0 @lg/booking-content:border-l @lg/booking-content:pl-5 @lg/booking-content:pt-0">
                    <Show
                      when={date()}
                      fallback={
                        <Show
                          when={monthLoading()}
                          fallback={
                            <p class="text-sm leading-relaxed text-ink-muted">
                              {t('bookingPage.chooseDateForTimes')}
                            </p>
                          }
                        >
                          <p
                            role="status"
                            class="text-sm leading-relaxed text-ink-muted"
                          >
                            {t('bookingPage.checkingCalendars')}
                          </p>
                        </Show>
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
                </Show>
              </div>
            </Show>
          </div>
        </div>
      </div>
    </section>
  );
}
