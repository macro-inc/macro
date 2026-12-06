import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, DatePicker } from '@ui';
import { createSignal, onCleanup, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { RescheduleRefusedError, TimeTakenError } from '../core/booking-error';
import { formatGuestTime } from './booking-page-text';
import { Field, SelectInput, TimeZoneInput } from './fields';
import { keyboardAdrift, returnKeyboard } from './keyboard-adrift';

/**
 * Why new times can't be shown or the new time wasn't taken: refused, no
 * longer free, or no answer.
 */
type RescheduleError = 'times-failed' | 'refused' | 'taken' | 'failed';

function refusal(error: unknown): RescheduleError {
  if (error instanceof TimeTakenError) return 'taken';
  if (error instanceof RescheduleRefusedError) return 'refused';
  return 'failed';
}

function rescheduleErrorMessage(error: RescheduleError) {
  return match(error)
    .with('times-failed', () => t('bookingPage.replacementTimesFailed'))
    .with('refused', () => t('bookingPage.rescheduleRefused'))
    .with('taken', () => t('bookingPage.timeTaken'))
    .with('failed', () => t('bookingPage.rescheduleFailed'))
    .exhaustive();
}

export function RescheduleForm(props: {
  load: (
    date: string,
    timeZone: string
  ) => Promise<{ startsAt: string; endsAt: string }[]>;
  submit: (startsAt: string) => Promise<void>;
  onCancel: () => void;
}) {
  const [zone, setZone] = createSignal(
    Intl.DateTimeFormat().resolvedOptions().timeZone
  );
  const [date, setDate] = createSignal('');
  const [slots, setSlots] = createSignal<
    { startsAt: string; endsAt: string }[]
  >([]);
  const [selected, setSelected] = createSignal('');
  const [loading, setLoading] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal<RescheduleError>();
  let request = 0;
  // `again` reads a date's times after its chosen time was taken: the alert
  // stays and no time is chosen for the guest.
  const load = async (value: string, again = false) => {
    const current = ++request;
    setDate(value);
    setSlots([]);
    setSelected('');
    if (!again) setError(undefined);
    if (!value) {
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      const times = await props.load(value, zone());
      if (current === request) {
        setSlots(times);
        if (!again) setSelected(times[0]?.startsAt ?? '');
      }
    } catch {
      if (current === request) setError('times-failed');
    } finally {
      if (current === request) setLoading(false);
    }
  };
  let heading: HTMLHeadingElement | undefined;
  let errorAlert: HTMLParagraphElement | undefined;
  // A refusal the receipt reads back as a booking changed elsewhere closes
  // the form before its answer is handled.
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const save = async (e: SubmitEvent) => {
    e.preventDefault();
    if (!date() || !selected() || saving() || loading()) return;
    const sentFrom = document.activeElement;
    setError(undefined);
    setSaving(true);
    try {
      await props.submit(selected());
    } catch (error) {
      setError(refusal(error));
    } finally {
      setSaving(false);
    }
    if (disposed) return;
    // A time no longer free is read again, for the guest to choose another;
    // the keyboard goes to the alert that says so.
    if (error() === 'taken') {
      fireAndForget(load(date(), true), 'scheduling');
      if (keyboardAdrift()) errorAlert?.focus();
      return;
    }
    // A refused new time keeps the form, with its alert.
    if (error()) returnKeyboard(sentFrom, heading);
  };
  return (
    <form
      class="mt-6 flex flex-col gap-4 border-t border-edge-muted pt-5"
      onSubmit={(e) => fireAndForget(save(e), 'scheduling')}
    >
      <h2 ref={heading} tabIndex={-1} class="font-semibold outline-none">
        {t('bookingPage.chooseNewTime')}
      </h2>
      <Field label={t('bookingPage.yourTimeZone')}>
        <TimeZoneInput
          value={zone()}
          disabled={saving()}
          onChange={(value) => {
            request++;
            setZone(value);
            setDate('');
            setSlots([]);
            setSelected('');
            setLoading(false);
            setError(undefined);
          }}
        />
      </Field>
      <Field label={t('bookingPage.date')}>
        <DatePicker
          aria-label={t('bookingPage.date')}
          disabled={saving()}
          required
          value={date()}
          onChange={(value) => fireAndForget(load(value), 'scheduling')}
        />
      </Field>
      <Show
        when={!loading()}
        fallback={
          <p role="status" class="text-sm text-ink-muted">
            {t('bookingPage.checkingAvailability')}
          </p>
        }
      >
        <Show
          when={slots().length}
          fallback={
            <Show when={date()}>
              <p class="text-sm text-ink-muted">
                {t('bookingPage.noTimesOnDate')}
              </p>
            </Show>
          }
        >
          <Field label={t('bookingPage.time')}>
            <SelectInput
              label={t('bookingPage.time')}
              disabled={saving()}
              value={selected()}
              onChange={(value) => {
                setSelected(value);
                if (error() === 'taken') setError(undefined);
              }}
              options={slots().map((s) => ({
                value: s.startsAt,
                label: formatGuestTime(s.startsAt, zone()),
              }))}
            />
          </Field>
        </Show>
      </Show>
      <Show when={error()}>
        {(message) => (
          <p
            ref={errorAlert}
            role="alert"
            tabIndex={-1}
            class="text-sm text-failure outline-none"
          >
            {rescheduleErrorMessage(message())}
          </p>
        )}
      </Show>
      <div class="flex gap-2">
        <Button
          variant="primary"
          type="submit"
          disabled={!selected() || saving() || loading()}
        >
          {saving()
            ? t('bookingPage.rescheduling')
            : t('bookingPage.confirmNewTime')}
        </Button>
        <Button variant="ghost" disabled={saving()} onClick={props.onCancel}>
          {t('bookingPage.keepCurrentTime')}
        </Button>
      </div>
    </form>
  );
}
