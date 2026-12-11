/**
 * A collapsible section inside an office side pane, with an optional checkbox
 * in its header to switch an effect or option group on and off.
 */

import CaretDown from '@icon/system/regular/caret-down.svg';
import { Checkbox } from '@ui/components/Checkbox';
import { createSignal, type JSX, Show } from 'solid-js';

export function PaneGroup(props: {
  title: string;
  testId?: string;
  open?: boolean;
  /** An on/off switch for what the section controls. */
  toggle?: {
    checked: boolean;
    disabled?: boolean;
    onChange: (checked: boolean) => void;
  };
  children: JSX.Element;
}) {
  // Follows `open` (an option switched on unfolds its section) until the
  // header is clicked.
  const [toggled, setToggled] = createSignal<boolean>();
  const open = () => toggled() ?? props.open ?? true;
  return (
    <section
      class="border-edge-muted border-b px-4 py-2"
      data-testid={props.testId}
    >
      <div class="flex h-8 items-center gap-2">
        <button
          type="button"
          class="flex min-w-0 flex-1 items-center gap-1.5 text-left font-semibold text-ink text-xs"
          aria-expanded={open()}
          onClick={() => setToggled(!open())}
        >
          <CaretDown
            class="size-3 shrink-0 text-ink-muted transition-transform"
            classList={{ 'rotate-180': !open() }}
          />
          <span class="truncate">{props.title}</span>
        </button>
        <Show when={props.toggle}>
          {(toggle) => (
            <Checkbox
              size="sm"
              checked={toggle().checked}
              disabled={toggle().disabled}
              onChange={(checked: boolean) => toggle().onChange(checked)}
            >
              <Checkbox.Control />
              <Checkbox.Label class="sr-only">
                Show {props.title.toLowerCase()}
              </Checkbox.Label>
            </Checkbox>
          )}
        </Show>
      </div>
      <Show when={open()}>
        <div class="flex flex-col gap-2 pt-1 pb-2">{props.children}</div>
      </Show>
    </section>
  );
}
