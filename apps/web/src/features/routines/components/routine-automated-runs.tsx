import { NumberUnitInput, Tabs } from '@ui';
import { createSignal, Show } from 'solid-js';
import {
  type AutomatedRuns,
  type AutomatedRunsChoice,
  automatedRunsChoice,
  automatedRunsFor,
  DEFAULT_AUTOMATED_RUNS,
  MAX_AUTOMATED_RUNS,
} from '../core/cascade';

const CHOICES: { value: AutomatedRunsChoice; label: string }[] = [
  { value: 'default', label: `${DEFAULT_AUTOMATED_RUNS} an hour` },
  { value: 'custom', label: 'Custom' },
  { value: 'never', label: 'Never' },
];

/**
 * How many runs agents and other routines may start of a routine: the
 * default, a number an hour of its owner's, or never. People's changes
 * always start it.
 */
export function AutomatedRunsControl(props: {
  /** Absent: the default. */
  value: AutomatedRuns | undefined;
  disabled?: boolean;
  onChange: (value: AutomatedRuns) => void;
}) {
  // "Custom" stays picked while its number is the default's, until the
  // owner picks another choice.
  const [picked, setPicked] = createSignal<AutomatedRunsChoice>();
  const choice = () => picked() ?? automatedRunsChoice(props.value);
  const runs = () =>
    props.value?.kind === 'per_hour'
      ? props.value.runs
      : DEFAULT_AUTOMATED_RUNS;
  const pick = (next: AutomatedRunsChoice) => {
    setPicked(next);
    props.onChange(automatedRunsFor(next, runs()));
  };
  return (
    <div class="flex flex-col items-start gap-2">
      <Tabs
        aria-label="Hourly limit for agents and other routines"
        size="sm"
        touch="grouped"
        options={CHOICES}
        value={choice()}
        disabled={props.disabled}
        onChange={pick}
      />
      <Show when={choice() === 'custom'}>
        <NumberUnitInput
          format={false}
          rawValue={runs()}
          minValue={1}
          maxValue={MAX_AUTOMATED_RUNS}
          step={1}
          disabled={props.disabled}
          onRawValueChange={(value) => {
            if (Number.isNaN(value)) return;
            props.onChange(automatedRunsFor('custom', value));
          }}
        >
          <NumberUnitInput.Frame>
            <NumberUnitInput.Input aria-label="Runs an hour" />
            <NumberUnitInput.Unit>an hour</NumberUnitInput.Unit>
          </NumberUnitInput.Frame>
        </NumberUnitInput>
      </Show>
    </div>
  );
}
