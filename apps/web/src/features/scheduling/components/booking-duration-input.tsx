import { ButtonGroup, NumberUnitInput } from '@ui';
import { batch, createSignal, For } from 'solid-js';
import { EVENT_DURATION_MINUTES } from '../core/types';

type DurationPart = 'hours' | 'minutes';

const STEP_KEYS: Partial<Record<string, number>> = {
  ArrowUp: 1,
  ArrowDown: -1,
  PageUp: 10,
  PageDown: -10,
};

function keyTarget(
  total: number,
  part: DurationPart,
  key: string
): number | undefined {
  const minutes = total % 60;
  const { max } = EVENT_DURATION_MINUTES;
  if (key === 'Home') return part === 'hours' ? minutes : total - minutes;
  if (key === 'End')
    return Math.min(part === 'hours' ? max : total - minutes + 59, max);
  const step = STEP_KEYS[key];
  if (step === undefined) return undefined;
  return total + step * (part === 'hours' ? 60 : 1);
}

/** The duration a key moves to from one of its boxes; undefined for other keys. */
function steppedDuration(
  total: number,
  part: DurationPart,
  key: string
): number | undefined {
  const target = keyTarget(total, part, key);
  if (target === undefined) return undefined;
  // The hours box keeps the minutes, short of the duration's limits; the
  // minutes box borrows from and carries into the hours. A typed duration
  // already outside the limits only steps back toward them.
  const { min, max } = EVENT_DURATION_MINUTES;
  const lowest = Math.min(
    total,
    Math.max(part === 'hours' ? total % 60 : 0, min)
  );
  const highest = Math.max(total, max);
  return Math.min(Math.max(target, lowest), highest);
}

/** Numeric hours and minutes share a frame; their unit labels are never editable. */
export function BookingDurationInput(props: {
  value: number;
  disabled: boolean;
  error?: string;
  errorId: string;
  onChange: (minutes: number) => void;
}) {
  const [editing, setEditing] = createSignal<{
    part: DurationPart;
    text: string;
    other: number;
  }>();
  const hours = () => Math.floor(props.value / 60);
  const minutes = () => props.value % 60;
  const value = (part: DurationPart) => {
    const current = editing();
    if (current?.part === part) return current.text;
    if (current) return current.other;
    return part === 'hours' ? hours() : minutes();
  };
  const change = (part: DurationPart, text: string) => {
    if (props.disabled) return;
    const current = editing();
    const other =
      current?.part === part
        ? current.other
        : part === 'hours'
          ? minutes()
          : hours();
    const amount = text.trim() ? Number(text) : Number.NaN;
    batch(() => {
      setEditing({ part, text, other });
      if (!Number.isSafeInteger(amount) || amount < 0) return;
      const total =
        part === 'hours' ? amount * 60 + other : other * 60 + amount;
      if (Number.isSafeInteger(total) && total !== props.value)
        props.onChange(total);
    });
  };
  return (
    <ButtonGroup
      finish="raised"
      variant="secondary"
      size="lg"
      class="h-9 w-auto rounded-lg data-[orientation=horizontal]:rounded-lg has-[[data-slot=input-group-control]]:rounded-lg has-[[data-slot=input-group-control][aria-invalid=true]]:border-failure"
    >
      <For each={['hours', 'minutes'] as const}>
        {(part) => (
          <NumberUnitInput
            format={false}
            value={value(part)}
            minValue={0}
            maxValue={
              part === 'hours'
                ? Math.floor(EVENT_DURATION_MINUTES.max / 60)
                : 59
            }
            step={1}
            required
            disabled={props.disabled}
            validationState={props.error ? 'invalid' : 'valid'}
            onChange={(text) => change(part, text)}
          >
            <NumberUnitInput.Frame>
              <NumberUnitInput.Input
                aria-label={`Duration ${part}`}
                aria-invalid={props.error ? true : undefined}
                aria-describedby={props.error ? props.errorId : undefined}
                class="box-content flex-none px-1.5 text-right text-base tabular-nums sm:text-sm"
                // `ch` measures a plain zero; tabular digits are wider in some fonts (Inter).
                style={{
                  width: `calc(${Math.max(3, String(value(part)).length)} * (1ch + 0.1em))`,
                }}
                onFocus={(event) =>
                  setEditing({
                    part,
                    text: event.currentTarget.value,
                    other: part === 'hours' ? minutes() : hours(),
                  })
                }
                // Replaces Kobalte's keys, which step each box alone within
                // its own bounds and so can't carry minutes into hours.
                onKeyDown={(event) => {
                  if (event.key === 'Enter') {
                    event.preventDefault();
                    event.stopPropagation();
                    return;
                  }
                  if (
                    props.disabled ||
                    event.altKey ||
                    event.ctrlKey ||
                    event.metaKey ||
                    event.shiftKey
                  )
                    return;
                  // An emptied box counts as 0, as Kobalte's own keys do.
                  const current = editing();
                  const from =
                    current?.part === part && !current.text.trim()
                      ? current.other * (part === 'hours' ? 1 : 60)
                      : props.value;
                  const next = steppedDuration(from, part, event.key);
                  if (next === undefined) return;
                  event.preventDefault();
                  batch(() => {
                    setEditing(undefined);
                    if (next !== props.value) props.onChange(next);
                  });
                }}
                onBlur={() => setEditing(undefined)}
              />
              <NumberUnitInput.Unit>
                {part === 'hours' ? 'hours' : 'mins'}
              </NumberUnitInput.Unit>
            </NumberUnitInput.Frame>
          </NumberUnitInput>
        )}
      </For>
    </ButtonGroup>
  );
}
