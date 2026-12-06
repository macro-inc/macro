import { cn } from '@ui';
import {
  createContext,
  createSignal,
  type JSX,
  onCleanup,
  type ParentProps,
  Show,
  useContext,
} from 'solid-js';

type ComposerRowIcon = {
  icon: () => JSX.Element | undefined;
  claim: () => void;
};

const ComposerRowIconContext = createContext<ComposerRowIcon>();

/**
 * The row's icon, for the row's own control (a summary, a placeholder, a
 * menu trigger) to draw inside itself, so its hit area and hover span the
 * icon and the text alike. The row then drops its icon column. Call it in
 * the control's body; `undefined` when the row has no icon.
 */
export function useComposerRowIcon() {
  const row = useContext(ComposerRowIconContext);
  if (!row?.icon()) return undefined;
  row.claim();
  return row.icon;
}

/**
 * The icon inside a row's control: on the control's first line, in the
 * row's icon column, its padding the row's gap to the text. The control
 * reaches `-ml-3` into the row's side so the icon stays in that column
 * while the control keeps its `px-3`.
 */
export function ComposerRowIconSlot(props: {
  icon: JSX.Element;
  /**
   * In a rich-text field, whose first line sits 8px in (its 1px edge, 1px
   * padding and the block's 6px): the slot spans the 32px inside its edge
   * and padding, centred on that line, instead of one line.
   */
  editor?: boolean;
}) {
  return (
    <span
      aria-hidden="true"
      class={cn(
        'box-content grid w-5 shrink-0 place-items-center pe-3 text-ink-muted',
        props.editor ? 'h-8' : 'h-5'
      )}
    >
      {props.icon}
    </span>
  );
}

/**
 * A composer row: the icon column, then the value. The icon sits centred on
 * the value's first line; a control that takes the icon draws it itself.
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
  const [claims, setClaims] = createSignal(0);
  const claim = () => {
    setClaims((count) => count + 1);
    onCleanup(() => setClaims((count) => count - 1));
  };
  return (
    <ComposerRowIconContext.Provider value={{ icon: () => props.icon, claim }}>
      <div class={cn('flex min-w-0 items-start gap-2 py-0.5', props.class)}>
        <Show when={claims() === 0}>
          <span
            aria-hidden={props.heading ? undefined : 'true'}
            // An empty column keeps the width but adds no height to the row.
            class={cn(
              'grid w-5 shrink-0 place-items-center text-ink-muted',
              props.icon && (props.heading ? 'h-8' : 'h-9')
            )}
          >
            {props.icon}
          </span>
        </Show>
        <div class={cn('min-w-0 flex-1', props.inset && 'px-3')}>
          {props.children}
        </div>
      </div>
    </ComposerRowIconContext.Provider>
  );
}
