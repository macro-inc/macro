import { t } from '@app/lib/i18n';
import { createNaturalTime } from '@core/natural-time/create-natural-time';
import CaretLeftIcon from '@icon/system/regular/caret-left.svg';
import { Button } from '@ui/components/Button';
import { Input } from '@ui/components/Input';
import { addHours, format, startOfHour } from 'date-fns';
import { createSignal, For, type JSX, Show } from 'solid-js';
import {
  formatPlanSpan,
  planNoteText,
  planReasonText,
} from '../../components/plan-text';
import { formatLength } from '../../core/format-length';
import { parseLength } from '../../core/parse-length';
import {
  DEFAULT_PLAN_MINUTES,
  type PlanOption,
  pickedPlanSpan,
} from '../../core/plan-phrase';
import { createPlanOptions } from '../../primitives/create-plan-options';

const DAY = 'yyyy-MM-dd';
const CLOCK = 'HH:mm';

type PlanFields = { day: string; start: string; length: string };

const fieldsOf = (start: Date, minutes: number): PlanFields => ({
  day: format(start, DAY),
  start: format(start, CLOCK),
  length: formatLength(minutes),
});

/**
 * The phone's Plan time page, in place in the Time sheet: a typed line with
 * what it reads as, and the day, start and length it fills in, to pick from
 * instead.
 */
export function PlanTimePage(props: {
  onBack: () => void;
  onPlan: (span: { start: Date; end: Date }) => void;
}): JSX.Element {
  const [query, setQuery] = createSignal('');
  // The fields as last set: by hand, or by what earlier text read as.
  const [held, setHeld] = createSignal(
    fieldsOf(addHours(startOfHour(new Date()), 1), DEFAULT_PLAN_MINUTES)
  );
  const [followsText, setFollowsText] = createSignal(false);
  const choices = createPlanOptions(query, createNaturalTime());

  // The fields show what the typed time reads as, so they show what Plan
  // will plan, even when the reader loads after the time was typed; a field
  // changed by hand stops that until the next keystroke in the line.
  const fields = (): PlanFields => {
    const [first] = choices().options;
    return followsText() && first
      ? fieldsOf(first.start, first.minutes)
      : held();
  };
  const day = () => fields().day;
  const start = () => fields().start;
  const length = () => fields().length;
  const type = (value: string) => {
    setHeld(fields());
    setFollowsText(true);
    setQuery(value);
  };
  const edit = (change: Partial<PlanFields>) => {
    setHeld({ ...fields(), ...change });
    setFollowsText(false);
  };
  const picked = () => {
    // A line that reads as nothing leaves the fields at what it read as a
    // keystroke earlier: Plan waits until it reads again or a field changes.
    if (followsText() && choices().reason) return undefined;
    const parsed = parseLength(length());
    if (parsed.kind !== 'length' || !day() || !start()) return undefined;
    return pickedPlanSpan(day(), start(), parsed.minutes, new Date());
  };
  const plan = (span: { start: Date; end: Date }) => {
    props.onPlan(span);
    props.onBack();
  };
  const planOption = (option: PlanOption) =>
    plan({ start: option.start, end: option.end });
  const reason = () => {
    const current = choices().reason;
    return current ? planReasonText(current) : undefined;
  };
  const pickedReason = () => {
    const current = picked();
    return current?.kind === 'refused'
      ? planReasonText(current.reason)
      : undefined;
  };

  return (
    <div class="flex flex-col gap-3">
      <div class="flex items-center gap-1">
        <Button
          variant="ghost"
          size="icon-md"
          aria-label={t('common.back')}
          onClick={() => props.onBack()}
        >
          <CaretLeftIcon class="size-5" />
        </Button>
        <span class="text-base font-medium text-ink">
          {t('timeTracking.planTitle')}
        </span>
      </div>
      <div class="flex flex-col gap-1 px-2">
        <Input
          value={query()}
          onInput={(event) => type(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.key !== 'Enter' || event.isComposing) return;
            const [first] = choices().options;
            if (!first) return;
            event.preventDefault();
            planOption(first);
          }}
          placeholder={t('timeTracking.planPlaceholder')}
          aria-label={t('timeTracking.planInputLabel')}
          enterkeyhint="done"
        />
        <For each={choices().options}>
          {(option) => (
            <button
              type="button"
              onClick={() => planOption(option)}
              class="flex min-h-[44px] w-full items-center justify-between gap-3 rounded-md px-2 text-left text-sm text-ink"
            >
              <span class="truncate">
                {t('timeTracking.planRow', {
                  span: formatPlanSpan(option.start, option.end),
                })}
              </span>
              <span class="shrink-0 text-xs text-ink-muted">
                {[
                  formatLength(option.minutes),
                  ...option.notes.map(planNoteText),
                ].join(' · ')}
              </span>
            </button>
          )}
        </For>
        <Show when={reason()}>
          {(text) => (
            <span class="px-2 py-1 text-xs text-ink-muted">{text()}</span>
          )}
        </Show>
      </div>
      <div class="flex flex-col gap-3 px-2">
        <label class="flex flex-col gap-1 text-xs text-ink-muted">
          {t('timeTracking.day')}
          <Input
            type="date"
            value={day()}
            onInput={(event) => edit({ day: event.currentTarget.value })}
            size="sm"
          />
        </label>
        <div class="grid grid-cols-2 gap-2">
          <label class="flex flex-col gap-1 text-xs text-ink-muted">
            {t('timeTracking.planStart')}
            <Input
              type="time"
              value={start()}
              onInput={(event) => edit({ start: event.currentTarget.value })}
              size="sm"
            />
          </label>
          <label class="flex flex-col gap-1 text-xs text-ink-muted">
            {t('timeTracking.length')}
            <Input
              value={length()}
              onInput={(event) => edit({ length: event.currentTarget.value })}
              placeholder="1h 30m"
              size="sm"
            />
          </label>
        </div>
        <Show when={pickedReason()}>
          {(text) => <span class="text-xs text-ink-muted">{text()}</span>}
        </Show>
        <div class="flex justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={() => props.onBack()}>
            {t('timeTracking.cancel')}
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={picked()?.kind !== 'span'}
            onClick={() => {
              const current = picked();
              if (current?.kind === 'span') plan(current);
            }}
          >
            {t('timeTracking.planAction')}
          </Button>
        </div>
      </div>
    </div>
  );
}
