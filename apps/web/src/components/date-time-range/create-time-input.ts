import type { Accessor } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { ClockDisplayFormat } from './clock-format';
import {
  completedTypedTime,
  matchTypedTime,
  type TimeOption,
  typedTimeOption,
} from './time-options';

interface TimeInputState {
  mode: 'closed' | 'list' | 'typing';
  typed: string | undefined;
  shown: string | undefined;
  highlightedId: string | undefined;
  navigated: boolean;
}

function selectedTimeValue(selectedId: string): string | undefined {
  const separator = selectedId.indexOf('|');
  const value = separator === -1 ? selectedId : selectedId.slice(separator + 1);
  return value || undefined;
}

/** Shared clock selection and typing; each presentation owns focus and scrolling. */
export function createTimeInput(options: {
  options: Accessor<TimeOption[]>;
  selectedId: Accessor<string>;
  disabled: Accessor<boolean>;
  onChange: (option: TimeOption) => void;
  timeFormat?: Accessor<ClockDisplayFormat | undefined>;
}) {
  const [state, setState] = createStore<TimeInputState>({
    mode: 'closed',
    typed: undefined,
    shown: undefined,
    highlightedId: undefined,
    navigated: false,
  });
  const highlighted = () =>
    options.options().find((option) => option.id === state.highlightedId);
  const isOpen = () => state.mode !== 'closed' && !options.disabled();
  const openList = () => {
    if (options.disabled() || isOpen()) return;
    setState({ mode: 'list', highlightedId: options.selectedId() });
  };
  const beginTyping = () => {
    if (options.disabled()) return;
    if (!isOpen()) openList();
    setState('mode', 'typing');
  };
  const reset = () =>
    setState({
      mode: 'closed',
      typed: undefined,
      shown: undefined,
      navigated: false,
    });
  const choose = (option: TimeOption | undefined) => {
    if (!options.disabled() && option && option.id !== options.selectedId())
      options.onChange(option);
    reset();
  };
  const reference = () => selectedTimeValue(options.selectedId());
  const resolved = () => {
    if (state.typed !== undefined) {
      return (
        highlighted() ??
        typedTimeOption(
          options.options(),
          state.typed,
          options.timeFormat?.(),
          reference()
        )
      );
    }
    return state.navigated ? highlighted() : undefined;
  };
  const commit = () => choose(resolved());
  const input = (text: string, complete: boolean) => {
    if (options.disabled()) return;
    const match = matchTypedTime(options.options(), text, reference());
    const filled = complete ? completedTypedTime(text, match) : undefined;
    setState({
      mode: 'typing',
      typed: text,
      shown: filled ?? text,
      highlightedId: match?.id,
      navigated: false,
    });
    return filled;
  };
  const moveHighlight = (step: 1 | -1) => {
    if (options.disabled()) return;
    const all = options.options();
    const index = all.findIndex((option) => option.id === state.highlightedId);
    let next: number;
    if (index === -1) next = step === 1 ? 0 : all.length - 1;
    else next = (index + step + all.length) % all.length;
    const option = all[next];
    if (!option) return;
    setState({
      highlightedId: option.id,
      navigated: true,
      typed: undefined,
      shown: undefined,
    });
  };
  return {
    state,
    isOpen,
    highlighted,
    resolved,
    openList,
    beginTyping,
    choose,
    commit,
    input,
    moveHighlight,
    reset,
  };
}
