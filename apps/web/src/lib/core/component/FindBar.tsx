import CaretDown from '@icon/system/regular/caret-down.svg';
import CaretUp from '@icon/system/regular/caret-up.svg';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import X from '@icon/system/regular/x.svg';
import { Button } from '@ui/components/Button';
import { cn } from '@ui/utils/classname';
import {
  type Accessor,
  children,
  createContext,
  type JSX,
  onCleanup,
  onMount,
  Show,
  useContext,
} from 'solid-js';
import type { FindBarController } from './createFindBarController';

/**
 * Which physical key advances the cursor. `'asc'` — ArrowDown/Enter advance,
 * ArrowUp/Shift+Enter retreat. `'desc'` — flipped, for surfaces where the
 * natural reading direction is bottom-to-top (e.g. a chat channel).
 */
type FindBarDirection = 'asc' | 'desc';

type FindBarContextValue = {
  controller: FindBarController;
  direction: Accessor<FindBarDirection>;
};

const FindBarContext = createContext<FindBarContextValue>();

function useFindBarContext(): FindBarContextValue {
  const ctx = useContext(FindBarContext);
  if (!ctx)
    throw new Error('FindBar sub-components must render inside <FindBar>');
  return ctx;
}

type FindBarProps = {
  controller: FindBarController;
  direction?: FindBarDirection;
  placeholder?: string;
  autofocus?: boolean;
  class?: string;
  /**
   * Override the default layout. Sub-components (`FindBar.SubmitButton`,
   * `FindBar.Input`, etc.) read state from the FindBar context.
   */
  children?: JSX.Element;
};

export function FindBar(props: FindBarProps) {
  const direction: Accessor<FindBarDirection> = () => props.direction ?? 'asc';

  return (
    <FindBarContext.Provider
      value={{ controller: props.controller, direction }}
    >
      <div
        data-find-bar
        class={cn('menu-surface flex items-center gap-1 p-1', props.class)}
      >
        <FindBarLayout
          placeholder={props.placeholder}
          autofocus={props.autofocus}
        >
          {props.children}
        </FindBarLayout>
      </div>
    </FindBarContext.Provider>
  );
}

/**
 * A custom layout, resolved once and beneath the provider its parts read, or
 * the default one.
 */
function FindBarLayout(props: {
  placeholder?: string;
  autofocus?: boolean;
  children?: JSX.Element;
}) {
  const layout = children(() => props.children);
  return (
    <Show
      when={layout()}
      fallback={
        <FindBarDefaultLayout
          placeholder={props.placeholder}
          autofocus={props.autofocus}
        />
      }
    >
      {layout()}
    </Show>
  );
}

function FindBarDefaultLayout(props: {
  placeholder?: string;
  autofocus?: boolean;
}) {
  return (
    <>
      <FindBarSubmitButton />
      <FindBarInput
        placeholder={props.placeholder}
        autofocus={props.autofocus}
      />
      <FindBarCount />
      <FindBarPreviousButton />
      <FindBarNextButton />
      <FindBarCloseButton />
    </>
  );
}

function FindBarSubmitButton() {
  const { controller } = useFindBarContext();
  return (
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label="Search"
      onClick={() => controller.submit()}
      classList={{
        '!text-accent':
          !controller.hasUnsubmittedChanges() && !!controller.query().trim(),
      }}
    >
      <MagnifyingGlass class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
    </Button>
  );
}

/**
 * What the find bar's keys do in its field: Enter submits a changed query and
 * then steps to the next match, Shift+Enter to the previous one, the arrows
 * step in the bar's direction, and Escape closes it.
 */
type FindBarKeys = {
  enter: (event: KeyboardEvent) => void;
  escape: () => void;
  arrow: (direction: 'up' | 'down', event?: KeyboardEvent) => void;
};

/**
 * The find bar's controller and key actions, for a field of a surface's own
 * rendered inside `<FindBar>` in place of `FindBar.Input`.
 */
export function useFindBarField(): {
  controller: FindBarController;
  keys: FindBarKeys;
} {
  const { controller, direction } = useFindBarContext();
  return {
    controller,
    keys: {
      enter: (event) => {
        if (controller.hasUnsubmittedChanges() && !event.shiftKey) {
          controller.submit();
        } else if (event.shiftKey) {
          controller.previous({ repeat: event.repeat });
        } else {
          controller.next({ repeat: event.repeat });
        }
      },
      escape: () => controller.close(),
      arrow: (key, event) => {
        const forward = (key === 'down') === (direction() === 'asc');
        const step = { repeat: event?.repeat };
        if (forward) controller.next(step);
        else controller.previous(step);
      },
    },
  };
}

function FindBarInput(props: { placeholder?: string; autofocus?: boolean }) {
  const { controller, keys } = useFindBarField();
  let inputEl: HTMLInputElement | undefined;

  onMount(() => {
    if (!inputEl) return;
    controller.setInputEl(inputEl);
    if (props.autofocus !== false) inputEl.focus();
  });

  onCleanup(() => controller.setInputEl(undefined));

  const handleKeyDown: JSX.EventHandler<HTMLInputElement, KeyboardEvent> = (
    e
  ) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      keys.escape();
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      keys.enter(e);
      return;
    }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      e.stopPropagation();
      keys.arrow(e.key === 'ArrowDown' ? 'down' : 'up', e);
    }
  };

  return (
    <input
      ref={inputEl}
      type="text"
      class="min-w-0 flex-1 bg-transparent border-0 px-1 text-sm text-ink placeholder:text-ink-placeholder focus:outline-none focus:ring-0"
      placeholder={props.placeholder ?? 'Find'}
      value={controller.query()}
      onInput={(e) => controller.setQuery(e.currentTarget.value)}
      onKeyDown={handleKeyDown}
    />
  );
}

function FindBarCount() {
  const { controller } = useFindBarContext();
  const showCount = () =>
    !!controller.submittedQuery() &&
    !controller.hasUnsubmittedChanges() &&
    !controller.isPending();

  return (
    <span
      class="px-1 text-xs text-ink-muted tabular-nums whitespace-nowrap"
      classList={{ invisible: !showCount() }}
    >
      {controller.activeIndex()}/{controller.resultsCount()}
    </span>
  );
}

function FindBarPreviousButton() {
  const { controller, direction } = useFindBarContext();
  return (
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label={direction() === 'desc' ? 'Next match' : 'Previous match'}
      disabled={
        direction() === 'desc'
          ? !controller.canNext()
          : !controller.canPrevious()
      }
      onClick={() =>
        direction() === 'desc' ? controller.next() : controller.previous()
      }
    >
      <CaretUp class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
    </Button>
  );
}

function FindBarNextButton() {
  const { controller, direction } = useFindBarContext();
  return (
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label={direction() === 'desc' ? 'Previous match' : 'Next match'}
      disabled={
        direction() === 'desc'
          ? !controller.canPrevious()
          : !controller.canNext()
      }
      onClick={() =>
        direction() === 'desc' ? controller.previous() : controller.next()
      }
    >
      <CaretDown class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
    </Button>
  );
}

function FindBarCloseButton() {
  const { controller } = useFindBarContext();
  return (
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label="Close find bar"
      onClick={() => controller.close()}
    >
      <X class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
    </Button>
  );
}

FindBar.SubmitButton = FindBarSubmitButton;
FindBar.Input = FindBarInput;
FindBar.Count = FindBarCount;
FindBar.PreviousButton = FindBarPreviousButton;
FindBar.NextButton = FindBarNextButton;
FindBar.CloseButton = FindBarCloseButton;
