import { formatLocale } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import CheckIcon from '@icon/system/regular/check.svg';
import { Popover, type PopoverContentOptions } from '@kobalte/core/popover';
import { cn, Dropdown, Input, MenuLayer } from '@ui';
import type { JSX, ParentProps } from 'solid-js';
import {
  createEffect,
  createSignal,
  createUniqueId,
  For,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import type { ClockFormat } from './clock-format';
import { createTimeInput } from './create-time-input';
import { editableClockValue } from './mobile-clock-value';
import { revealTimeOption } from './reveal-time-option';
import { selectedTimeOptionId, type TimeOption } from './time-options';

export function DesktopCalendarTime(props: {
  label: string;
  value: string;
  format?: ClockFormat;
  options: TimeOption[];
  selectedId?: string;
  disabled?: boolean;
  open: boolean;
  compact?: boolean;
  /** Marks the field invalid, as on the end of a range that ends too early. */
  invalid?: boolean;
  /** Sizes and places the field's frame. */
  class?: string;
  onPointerDownOutside?: PopoverContentOptions['onPointerDownOutside'];
  onOpen: (reset: () => void) => void;
  onClose: () => void;
  onChange: (option: TimeOption) => void;
  renderOptions?: (props: {
    id: string;
    label: string;
    options: TimeOption[];
    selectedId: string;
    highlightedId?: string;
    onChoose: (option: TimeOption) => void;
    ref: (element: HTMLDivElement) => void;
    optionId: (option: TimeOption) => string;
  }) => JSX.Element;
}) {
  const id = createUniqueId();
  let anchor: HTMLDivElement | undefined, input: HTMLInputElement | undefined;
  let list: HTMLDivElement | undefined, frame: number | undefined;
  const options = () => props.options;
  const selectedId = () =>
    props.selectedId ?? selectedTimeOptionId(props.value);
  const model = createTimeInput({
    options,
    selectedId,
    disabled: () => props.disabled ?? false,
    timeFormat: () => props.format,
    onChange: (option) => props.onChange(option),
  });
  const open = () => props.open && model.isOpen();
  // The pointer highlights the row under it only while it is what's in use:
  // the keyboard takes the highlight back, so Enter commits the row shown.
  const [pointing, setPointing] = createSignal(false);
  const optionDomId = (option: TimeOption) =>
    `${id}-${option.id.replace('|', '-')}`;
  const activeDescendant = () => {
    const highlighted = model.highlighted();
    return open() && highlighted ? optionDomId(highlighted) : undefined;
  };
  const display = () =>
    editableClockValue(
      props.value,
      model.state.shown,
      model.resolved()?.value,
      props.format,
      formatLocale()
    );
  const reveal = () => {
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      frame = undefined;
      revealTimeOption(list, true, list);
    });
  };
  onCleanup(() => {
    if (frame !== undefined) cancelAnimationFrame(frame);
  });
  const activate = () => {
    props.onOpen(model.reset);
    model.beginTyping();
    reveal();
  };
  const closeTime = () => {
    setPointing(false);
    if (!props.open) return;
    model.reset();
    props.onClose();
  };
  const commit = () => {
    model.commit();
    closeTime();
  };
  const choose = (option: TimeOption) => {
    model.choose(option);
    closeTime();
    input?.focus({ preventScroll: true });
  };
  const keyDown = (event: KeyboardEvent) => {
    setPointing(false);
    if (event.key === 'Escape' && open()) {
      event.preventDefault();
      event.stopPropagation();
      closeTime();
      input?.focus({ preventScroll: true });
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      event.stopPropagation();
      if (!open()) activate();
      else model.moveHighlight(event.key === 'ArrowDown' ? 1 : -1);
      reveal();
    } else if (event.key === 'Enter' && open()) {
      event.preventDefault();
      event.stopPropagation();
      commit();
    } else if (
      event.key === 'Tab' &&
      !event.altKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.isComposing &&
      open()
    ) {
      // Commit before native Tab chooses its next focusable element: if
      // committing hides a sibling control (such as the end date button),
      // waiting until blur would unmount the element Tab just targeted.
      commit();
    }
  };
  createEffect(
    on(
      () => props.disabled,
      (locked) => {
        if (locked) {
          model.reset();
          if (props.open) props.onClose();
          input?.blur();
        }
      }
    )
  );
  const optionsView = () =>
    props.renderOptions?.({
      id,
      label: props.label,
      options: options(),
      selectedId: selectedId(),
      highlightedId: model.state.highlightedId,
      onChoose: choose,
      optionId: optionDomId,
      ref: (element) => {
        list = element;
        reveal();
      },
    }) ?? (
      <TimeOptionList
        ref={(element) => {
          list = element;
          reveal();
        }}
        id={id}
        label={props.label}
      >
        <For each={options()}>
          {(option) => (
            <TimeOptionItem
              id={optionDomId(option)}
              selected={option.id === selectedId()}
              highlighted={option.id === model.state.highlightedId}
              onChoose={() => choose(option)}
            >
              {option.label}
            </TimeOptionItem>
          )}
        </For>
      </TimeOptionList>
    );
  return (
    <Popover
      open={open()}
      onOpenChange={(next) => {
        if (!next) commit();
      }}
      anchorRef={() => anchor}
      placement="bottom-start"
      gutter={4}
      flip={false}
      slide
    >
      <div
        ref={anchor}
        class={cn(
          'relative shrink-0 bg-control keyboard:has-focus-visible:inset-ring-2 keyboard:has-focus-visible:inset-ring-edge-muted',
          'h-8 min-w-0 flex-1 rounded-lg text-sm',
          props.compact && 'w-24.5 flex-none',
          props.class
        )}
      >
        {/* Passes the frame's radius on, so a focus or failure edge follows it. */}
        <span class="relative block size-full rounded-[inherit]">
          <Input
            ref={input}
            variant="bare"
            size="field"
            class={cn(
              'h-full w-full rounded-[inherit] text-[length:inherit]',
              display().meridiem && 'pr-9'
            )}
            role="combobox"
            aria-label={props.label}
            aria-expanded={open()}
            aria-controls={id}
            aria-activedescendant={activeDescendant()}
            aria-autocomplete="both"
            aria-invalid={props.invalid || undefined}
            disabled={props.disabled}
            value={display().time}
            onFocus={() => {
              if (!open()) activate();
              input?.select();
            }}
            onMouseDown={() => {
              if (!open() && document.activeElement === input) activate();
            }}
            onInput={(event) => {
              if (props.disabled) return;
              if (!open()) props.onOpen(model.reset);
              model.input(event.currentTarget.value, false);
              reveal();
            }}
            onBlur={commit}
            on:keydown={keyDown}
          />
          <span class="pointer-events-none absolute inset-y-0 right-3 flex items-center text-ink-muted">
            {display().meridiem}
          </span>
        </span>
      </div>
      <Show when={open()}>
        <ScopedPortal scope="local">
          <MenuLayer>
            <Popover.Content
              as={Dropdown.ContentFrame}
              class="group/time-menu min-w-[max(12rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)] outline-none"
              data-pointing={pointing() ? '' : undefined}
              // A scroll under a resting pointer moves nothing: only a real
              // move hands the highlight back to the pointer.
              onPointerMove={(event) => {
                if (event.movementX || event.movementY) setPointing(true);
              }}
              onOpenAutoFocus={(event) => event.preventDefault()}
              onCloseAutoFocus={(event) => event.preventDefault()}
              onPointerDownOutside={props.onPointerDownOutside}
              // Focusing the field opens its list, and that focus reaches the
              // list as focus outside it: it must not close the list again.
              onFocusOutside={(event) => {
                const target = event.detail.originalEvent.target;
                if (target instanceof Node && anchor?.contains(target))
                  event.preventDefault();
              }}
              onEscapeKeyDown={(event) => {
                event.preventDefault();
                event.stopPropagation();
                closeTime();
              }}
            >
              {optionsView()}
            </Popover.Content>
          </MenuLayer>
        </ScopedPortal>
      </Show>
    </Popover>
  );
}

/** A time list in the app's menu frame; it scrolls inside the menu's padding. */
export function TimeOptionList(
  props: ParentProps<{
    id: string;
    label: string;
    ref: (element: HTMLDivElement) => void;
  }>
) {
  return (
    <Dropdown.GroupFrame
      ref={props.ref}
      id={props.id}
      role="listbox"
      aria-label={props.label}
      class="max-h-56 overflow-y-auto"
    >
      {props.children}
    </Dropdown.GroupFrame>
  );
}

/**
 * A menu row for one time, the chosen one checked. While the pointer is in
 * use it highlights the row under it and the keyboard's highlight steps
 * aside, so one row reads as highlighted, as in the app's menus; hovering
 * never changes what the field commits.
 */
export function TimeOptionItem(
  props: ParentProps<{
    id: string;
    selected: boolean;
    highlighted: boolean;
    onChoose: () => void;
  }>
) {
  return (
    <Dropdown.ItemFrame
      id={props.id}
      role="option"
      aria-selected={props.selected}
      data-highlighted={props.highlighted ? '' : undefined}
      class="not-touch:group-data-pointing/time-menu:hover:bg-ink/5 not-touch:group-data-pointing/time-menu:group-hover/time-menu:not-hover:data-highlighted:bg-transparent"
      onPointerDown={(event) => event.preventDefault()}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => props.onChoose()}
    >
      {props.children}
      <span class="ml-auto flex w-3.5 shrink-0">
        <Show when={props.selected}>
          <CheckIcon class="size-3.5 text-accent" />
        </Show>
      </span>
    </Dropdown.ItemFrame>
  );
}
