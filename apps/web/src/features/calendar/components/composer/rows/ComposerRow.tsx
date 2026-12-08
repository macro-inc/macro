import { cn } from '@ui';
import {
  createContext,
  createSignal,
  type JSX,
  onCleanup,
  type ParentProps,
  useContext,
} from 'solid-js';

const ComposerRowLinesContext =
  createContext<(twoLines: () => boolean) => void>();

/**
 * Tells the row its control shows two lines (a summary's value over its
 * detail), whose first line sits higher in the control than a one-line
 * value's, so the row centres its icon on that line. Call it in the
 * control's body; outside a row it does nothing.
 */
export function useComposerRowTwoLines(twoLines: () => boolean) {
  const set = useContext(ComposerRowLinesContext);
  if (!set) return;
  set(twoLines);
  // The control's replacement (an opened group) starts on a one-line value.
  onCleanup(() => set(() => false));
}

/**
 * A composer row: the icon in its own column, then the value. The icon sits
 * centred on the value's first line; the value's control, its fill and its
 * hover stay in the value column.
 */
export function ComposerRow(
  props: ParentProps<{
    icon?: JSX.Element;
    class?: string;
    /** The title's row: a 32px first line, and a mark people can reach. */
    heading?: boolean;
    /**
     * Starts plain content (the title, the kind choices) at the text edge of
     * the row values beside it, which are `select` buttons inset by `px-3`.
     */
    inset?: boolean;
  }>
) {
  const [twoLines, setTwoLines] = createSignal<() => boolean>(() => false);
  return (
    <ComposerRowLinesContext.Provider
      value={(lines) => setTwoLines(() => lines)}
    >
      <div class={cn('flex min-w-0 items-start gap-2 py-0.5', props.class)}>
        <span
          aria-hidden={props.heading ? undefined : 'true'}
          // An empty column keeps the width but adds no height to the row.
          // A one-line value's line is centred in its 36px control; a
          // two-line value's first line sits 4px into it.
          class={cn(
            'grid w-5 shrink-0 place-items-center text-ink-muted',
            props.icon && (props.heading ? 'h-8' : twoLines()() ? 'h-7' : 'h-9')
          )}
        >
          {props.icon}
        </span>
        <div class={cn('min-w-0 flex-1', props.inset && 'px-3')}>
          {props.children}
        </div>
      </div>
    </ComposerRowLinesContext.Provider>
  );
}
