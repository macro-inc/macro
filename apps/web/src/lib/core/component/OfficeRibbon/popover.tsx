/**
 * Floating ribbon menus and dropdown rows (`RibbonPopover`, `PopoverRow`,
 * `PopoverItem`, `PopoverLabel`, `PopoverSeparator`).
 */

import CaretDown from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Popover } from '@kobalte/core/popover';
import { cn, Dropdown, selectTriggerClasses } from '@ui';
import { Button } from '@ui/components/Button';
import { createSignal, type JSX, Show, useContext } from 'solid-js';
import { match } from 'ts-pattern';
import {
  captionTooltip,
  RibbonCaption,
  RibbonLayoutContext,
  RibbonLevelContext,
  RibbonSheetContext,
} from './context';

/** Arrow keys, Home and End move between a dropdown's rows, as in a menu. */
function moveBetweenRows(event: KeyboardEvent) {
  const keys = ['ArrowDown', 'ArrowUp', 'Home', 'End'];
  if (!keys.includes(event.key)) return;
  const menu = event.currentTarget;
  const target = event.target;
  if (!(menu instanceof HTMLElement) || !(target instanceof HTMLElement))
    return;
  // Only rows (or the menu itself) move: fields, swatches and tiles keep
  // their own arrows.
  if (target !== menu && !target.matches('[role^="menuitem"]')) return;
  // A flyout's rows move among themselves; the outer rows among theirs.
  const flyout = target.closest<HTMLElement>('[data-flyout]');
  const rows = [
    ...(flyout ?? menu).querySelectorAll<HTMLElement>(
      ':scope [role^="menuitem"]:not(:disabled)'
    ),
  ].filter((row) => row.closest('[data-flyout]') === flyout);
  if (rows.length === 0) return;
  event.preventDefault();
  const at = rows.indexOf(target);
  const next = match(event.key)
    .with('Home', () => 0)
    .with('End', () => rows.length - 1)
    .with('ArrowUp', () => (at <= 0 ? rows.length - 1 : at - 1))
    .otherwise(() => (at + 1) % rows.length);
  rows[next]?.focus();
}

function popoverTriggerClass(opts: {
  field?: string;
  sheet: boolean;
  large: boolean;
}): string {
  if (opts.field && !opts.sheet) {
    return selectTriggerClasses(
      `h-7 ${opts.field} rounded-md px-2 text-ink text-xs disabled:opacity-50`
    );
  }
  if (opts.sheet) {
    return 'h-auto min-h-11 w-full flex-col justify-center gap-1 whitespace-normal rounded-lg px-1 py-1.5 text-center text-xs leading-tight';
  }
  if (opts.large) {
    return 'h-full min-h-0 w-auto min-w-12 max-w-28 flex-col justify-start gap-1 whitespace-normal rounded-md px-1.5 pt-1.5 pb-1 text-center text-xs leading-tight';
  }
  return 'h-6 min-h-0 gap-0.5 rounded-md px-1.5 text-xs [&_svg]:size-4';
}

/**
 * A button that opens a floating panel. The panel is portaled, so it is
 * never clipped by the scrolling ribbon.
 */
export function RibbonPopover(props: {
  label: string;
  /** Omitted for a text-only trigger, whose caption never collapses. */
  icon?: JSX.Element;
  text?: string;
  disabled?: boolean;
  testId?: string;
  /** The open menu's test id (the trigger's is `testId`). */
  menuTestId?: string;
  class?: string;
  placement?: 'bottom-start' | 'bottom-end' | 'bottom';
  /** A large trigger (icon over its caption) while the group is full size. */
  large?: boolean;
  /**
   * Drawn as a select box of this width class (`w-36`) showing `text`, as
   * a font or style box; it keeps its width at every level.
   */
  field?: string;
  children: (close: () => void) => JSX.Element;
}) {
  const [open, setOpen] = createSignal(false);
  const level = useContext(RibbonLevelContext);
  const focus = useContext(RibbonLayoutContext);
  const sheet = useContext(RibbonSheetContext);
  const large = () =>
    !!props.large && level() === 0 && props.icon !== undefined;
  // A field shows its value, not its name: it keeps its tooltip.
  const captionShown = () =>
    !(props.field && !sheet) &&
    (large() || (!!props.text && !(props.icon !== undefined && level() >= 2)));
  return (
    <Popover
      open={open()}
      onOpenChange={setOpen}
      placement={props.placement ?? 'bottom-start'}
      gutter={4}
    >
      <Popover.Trigger
        aria-label={props.label}
        as={Button}
        variant="ghost"
        size="sm"
        class={popoverTriggerClass({
          field: props.field,
          sheet,
          large: large(),
        })}
        // Touch sheets show captions directly and never hover; open menus say
        // what the control is so a tooltip would cover them.
        tooltip={
          sheet
            ? undefined
            : captionTooltip(
                props.label,
                captionShown() || open(),
                props.disabled
              )
        }
        disabled={props.disabled}
        data-testid={props.testId}
      >
        <Show
          when={!props.field || sheet}
          fallback={
            <>
              <span class="min-w-0 flex-1 truncate text-left">
                {props.text}
              </span>
              <CaretDown class="size-3 shrink-0 text-ink-extra-muted" />
            </>
          }
        >
          <Show
            when={large() || sheet}
            fallback={
              <>
                {/* The label names the button; a glyph icon (Aa, A⁺) is decoration. */}
                <span aria-hidden="true" class="contents">
                  {props.icon}
                </span>
                <Show when={props.text}>
                  {(text) => (
                    <Show when={props.icon !== undefined} fallback={text()}>
                      <RibbonCaption>{text()}</RibbonCaption>
                    </Show>
                  )}
                </Show>
                <CaretDown class="size-2.5 opacity-60" />
              </>
            }
          >
            <Show when={props.icon}>
              <span
                aria-hidden="true"
                class={cn(
                  'flex size-7 shrink-0 items-center justify-center',
                  sheet ? '[&_svg]:size-5' : '[&_svg]:size-6'
                )}
              >
                {props.icon}
              </span>
            </Show>
            {/* The ▾ flows with the words, held to the last one, so a long
              caption wraps whole ("Insert / Placeholder ▾") instead of
              being cut or leaving the ▾ alone on a line. */}
            <span class="line-clamp-2 min-w-0 max-w-full">
              {props.text || props.label}
              <span class="whitespace-nowrap">
                {'\u00a0'}
                <CaretDown class="inline size-2.5 align-middle opacity-60" />
              </span>
            </span>
          </Show>
        </Show>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          aria-label={props.label}
          as={Dropdown.ContentFrame}
          data-ribbon-menu
          data-testid={props.menuTestId}
          class={cn(
            'min-w-44 max-w-[min(26rem,90vw)] p-1.5 text-xs outline-none',
            props.class
          )}
          onKeyDown={(event) => {
            // Escape closes only the menu: the document must not also see it
            // (it would drop the selection).
            if (event.key === 'Escape') {
              event.preventDefault();
              event.stopPropagation();
              setOpen(false);
              return;
            }
            moveBetweenRows(event);
          }}
          onCloseAutoFocus={(e) => {
            // Back to the text or document, never the page body.
            e.preventDefault();
            // Unless a row moved it on (a dialog, an equation field).
            queueMicrotask(() => {
              const active = document.activeElement;
              if (!active || active === document.body) focus?.refocus();
            });
          }}
        >
          <div role="menu" aria-label={props.label} class="contents">
            {props.children(() => setOpen(false))}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

/**
 * A row of a ribbon dropdown with any content (a swatch strip, a font
 * sample), shaped like the app's menu rows: for a choice (`active` given), a
 * check on the current one rather than a fill.
 */
export function PopoverRow(props: {
  /** Marks a choice row; true checks it. */
  active?: boolean;
  /** An on/off row (a setting) rather than one of several choices. */
  checkbox?: boolean;
  disabled?: boolean;
  testId?: string;
  onClick: () => void;
  children: JSX.Element;
}) {
  const choice = () => props.active !== undefined;
  return (
    <button
      type="button"
      role={
        props.checkbox
          ? 'menuitemcheckbox'
          : choice()
            ? 'menuitemradio'
            : 'menuitem'
      }
      aria-checked={choice() ? !!props.active : undefined}
      data-testid={props.testId}
      disabled={props.disabled}
      class="flex w-full items-center gap-2 whitespace-nowrap rounded-lg px-2 py-1.5 text-left text-ink text-xs outline-none hover:bg-ink/5 focus-visible:bg-ink/5 disabled:opacity-50"
      onClick={() => props.onClick()}
    >
      {props.children}
      <Show when={choice()}>
        <span class="ml-auto flex size-3.5 shrink-0 items-center justify-center">
          <Show when={props.active}>
            <CheckIcon class="size-3.5 text-accent" />
          </Show>
        </span>
      </Show>
    </button>
  );
}

/** A row with a 16px icon column, a label and a hint (a shortcut). */
export function PopoverItem(props: {
  label: string;
  icon?: JSX.Element;
  hint?: string;
  /** Marks a choice row; true checks it. */
  active?: boolean;
  /** An on/off row (a setting) rather than one of several choices. */
  checkbox?: boolean;
  disabled?: boolean;
  testId?: string;
  onClick: () => void;
}) {
  return (
    <PopoverRow
      active={props.active}
      checkbox={props.checkbox}
      disabled={props.disabled}
      testId={props.testId}
      onClick={props.onClick}
    >
      <Show when={props.icon}>
        {(icon) => (
          <span class="flex size-4 shrink-0 items-center justify-center text-ink-muted">
            {icon()}
          </span>
        )}
      </Show>
      <span class="min-w-0 flex-1 truncate">{props.label}</span>
      <Show when={props.hint}>
        <span class="pl-4 text-ink-extra-muted">{props.hint}</span>
      </Show>
    </PopoverRow>
  );
}

/** A heading over a group of rows in a ribbon dropdown. */
export function PopoverLabel(props: { children: JSX.Element }) {
  return (
    <div class="flex h-7 items-center px-2 text-ink-extra-muted text-xs">
      {props.children}
    </div>
  );
}

/** A line between groups of rows in a ribbon dropdown. */
export function PopoverSeparator() {
  return <div role="separator" class="mx-1 my-1 h-px bg-edge-muted" />;
}
