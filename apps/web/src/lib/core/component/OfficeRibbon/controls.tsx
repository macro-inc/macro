/**
 * Building blocks of the ribbon: compact buttons, labelled groups, popover
 * panels, color pickers, and numeric fields. Presentational.
 */

import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import Eyedropper from '@icon/system/regular/eyedropper.svg';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import { Popover } from '@kobalte/core/popover';
import { cn, Dropdown, selectTriggerClasses } from '@ui';
import {
  Button,
  type ButtonProps,
  type ButtonTooltip,
} from '@ui/components/Button';
import {
  children,
  createContext,
  createEffect,
  createSignal,
  For,
  type JSX,
  Show,
  splitProps,
  useContext,
} from 'solid-js';
import { match } from 'ts-pattern';

/** A color a picker offers. */
export interface Swatch {
  /** The value picked: an editor's theme slot name or `RRGGBB`. */
  value: string;
  /** Display color. */
  css: string;
  label: string;
}

/**
 * Whether the controls are in a phone sheet (`RibbonSheet`) rather than the
 * desktop ribbon: there each control is a tile, its icon over its caption,
 * 44px tall, and groups are sections of a wrapping grid.
 */
const RibbonSheetContext = createContext(false);

/** Whether a control is drawn in a phone sheet rather than the ribbon. */
export const useInRibbonSheet = () => useContext(RibbonSheetContext);

/**
 * Lays a tab's contents out for a phone sheet: the same tab components the
 * ribbon shows, as sections (group names as headers) of tiles in a wrapping
 * grid. Never steps down or folds.
 */
export function RibbonSheet(props: { children: JSX.Element }) {
  return (
    <RibbonSheetContext.Provider value={true}>
      <div class="flex flex-col gap-3">{props.children}</div>
    </RibbonSheetContext.Provider>
  );
}

/** A control in a phone sheet: its icon over its caption, 44px tall. */
function SheetTile(
  props: Omit<ButtonProps, 'children'> & {
    icon?: JSX.Element;
    caption: JSX.Element;
  }
) {
  // Touch has no hover: a tile's caption is its whole hint, so it drops the
  // tooltip it was given.
  const [local, , rest] = splitProps(
    props,
    ['icon', 'caption', 'class'],
    ['tooltip']
  );
  return (
    <Button
      variant="ghost"
      size="sm"
      class={cn(
        'h-auto min-h-11 w-full flex-col justify-center gap-1 whitespace-normal rounded-lg px-1 py-1.5 text-center text-xs leading-tight [&_svg]:size-5',
        local.class
      )}
      {...rest}
    >
      <Show when={local.icon}>
        <span class="flex size-5 items-center justify-center">
          {local.icon}
        </span>
      </Show>
      <span class="line-clamp-2">{local.caption}</span>
    </Button>
  );
}

/** An icon button; `aria-pressed` shows a pressed state. */
export function RibbonButton(props: ButtonProps) {
  const [local, rest] = splitProps(props, ['aria-pressed', 'class']);
  const sheet = useContext(RibbonSheetContext);
  if (sheet) {
    const [own, others] = splitProps(rest, ['children']);
    return (
      <SheetTile
        aria-pressed={local['aria-pressed']}
        icon={own.children}
        caption={others['aria-label'] ?? ''}
        {...others}
      />
    );
  }
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      aria-pressed={local['aria-pressed']}
      class={cn('size-6 rounded-md p-1 [&_svg]:size-4', local.class)}
      {...rest}
    />
  );
}

/**
 * How the ribbon fits its open tab, as PowerPoint does: each group registers
 * itself, and while the tab doesn't fit the ribbon steps groups down,
 * rightmost first: large buttons become small ones, then captions go, then
 * the whole group folds into one button (`createRibbonFit`). Controls
 * outside a ribbon (panels, dialogs) have no layout and never step down.
 */
export interface RibbonLayout {
  /** Gives the keyboard back to the text being edited, or else the slide. */
  refocus: () => void;
  /**
   * Adds a group for as long as its owner lives; returns its id. `element`
   * places it: groups step down in their order on screen.
   */
  register: (label: string, element: () => HTMLElement | undefined) => string;
  /** How far a group has stepped down. */
  level: (id: string) => RibbonLevel;
}

/**
 * 0: as designed; 1: large buttons drawn small; 2: icons only; 3: the group
 * is one button that opens it.
 */
export type RibbonLevel = 0 | 1 | 2 | 3;

export const RibbonLayoutContext = createContext<RibbonLayout>();

/** How far the group around a control has stepped down. */
const RibbonLevelContext = createContext<() => RibbonLevel>(
  (): RibbonLevel => 0
);

/**
 * A caption the ribbon hides once its group shows icons only; the control
 * keeps its icon, its accessible name, and gets its tooltip back
 * (`captionTooltip`).
 */
export function RibbonCaption(props: { children: JSX.Element }) {
  const level = useContext(RibbonLevelContext);
  return (
    <Show when={level() < 2}>
      <span>{props.children}</span>
    </Show>
  );
}

/**
 * A control's tooltip: none while its caption shows (it would only repeat
 * it), as in PowerPoint; icon-only controls and hidden captions keep it. A
 * disabled control keeps it too, since there it says why.
 */
function captionTooltip(
  tooltip: ButtonTooltip | undefined,
  captionShown: boolean,
  disabled: boolean | undefined
): ButtonTooltip | undefined {
  if (tooltip === undefined) return undefined;
  const options = typeof tooltip === 'string' ? { content: tooltip } : tooltip;
  return {
    ...options,
    disabled: (captionShown && !disabled) || options.disabled,
  };
}

/**
 * A small button with an icon and a short caption (a row of a stack). Its
 * box fits its caption (`sm`, not the square `icon-sm`). Text beside an icon
 * goes when the group shows icons only; a caption with no icon always shows.
 */
export function RibbonTextButton(props: ButtonProps & { large?: boolean }) {
  const [local, rest] = splitProps(props, [
    'class',
    'children',
    'tooltip',
    'large',
  ]);
  const level = useContext(RibbonLevelContext);
  const content = children(() => local.children);
  const parts = () => content.toArray();
  const hasIcon = () => parts().some((part) => typeof part !== 'string');
  const hasCaption = () => parts().some((part) => typeof part === 'string');
  const large = () => !!local.large && level() === 0 && hasIcon();
  if (useContext(RibbonSheetContext))
    return (
      <SheetTile
        icon={parts().filter((part) => typeof part !== 'string')}
        caption={
          parts()
            .filter((part) => typeof part === 'string')
            .join(' ') ||
          rest['aria-label'] ||
          ''
        }
        {...rest}
      />
    );
  return (
    <Show
      when={large()}
      fallback={
        <Button
          variant="ghost"
          size="sm"
          class={cn(
            'h-6 min-h-0 gap-1 rounded-md px-1.5 text-xs [&_svg]:size-4',
            local.class
          )}
          tooltip={captionTooltip(
            local.tooltip,
            hasCaption() && !(hasIcon() && level() >= 2),
            rest.disabled
          )}
          {...rest}
        >
          <For each={parts()}>
            {(part) =>
              typeof part === 'string' && hasIcon() ? (
                <RibbonCaption>{part}</RibbonCaption>
              ) : (
                part
              )
            }
          </For>
        </Button>
      }
    >
      <Button
        variant="ghost"
        size="sm"
        class={cn(
          'h-full min-h-0 w-auto min-w-12 max-w-28 flex-col justify-start gap-1 whitespace-normal rounded-md px-1.5 pt-1.5 pb-1 text-center text-xs leading-tight',
          local.class
        )}
        tooltip={captionTooltip(local.tooltip, hasCaption(), rest.disabled)}
        {...rest}
      >
        <span class="flex size-7 shrink-0 items-center justify-center [&_svg]:size-6">
          {parts().filter((part) => typeof part !== 'string')}
        </span>
        <span class="line-clamp-2">
          {parts().filter((part) => typeof part === 'string')}
        </span>
      </Button>
    </Show>
  );
}

/**
 * A large button: a 24px icon over its label, as PowerPoint draws Paste,
 * New Slide or Shapes. Drawn as a small one once the group steps down.
 */
export function RibbonLargeButton(
  props: Omit<ButtonProps, 'children'> & { icon: JSX.Element; label: string }
) {
  const [local, rest] = splitProps(props, [
    'icon',
    'label',
    'class',
    'tooltip',
  ]);
  const level = useContext(RibbonLevelContext);
  if (useContext(RibbonSheetContext))
    return (
      <SheetTile
        aria-label={local.label}
        icon={local.icon}
        caption={local.label}
        {...rest}
      />
    );
  return (
    <Show
      when={level() === 0}
      fallback={
        <RibbonTextButton
          aria-label={local.label}
          tooltip={local.tooltip}
          {...rest}
        >
          <span class="flex shrink-0">{local.icon}</span>
          {local.label}
        </RibbonTextButton>
      }
    >
      <Button
        variant="ghost"
        size="sm"
        aria-label={local.label}
        class={cn(
          'h-full min-h-0 w-auto min-w-12 max-w-28 flex-col justify-start gap-1 whitespace-normal rounded-md px-1.5 pt-1.5 pb-1 text-center text-xs leading-tight',
          local.class
        )}
        tooltip={captionTooltip(local.tooltip, true, rest.disabled)}
        {...rest}
      >
        <span class="flex size-7 shrink-0 items-center justify-center [&_svg]:size-6">
          {local.icon}
        </span>
        <span class="line-clamp-2">{local.label}</span>
      </Button>
    </Show>
  );
}

/**
 * A split button, as PowerPoint's New Slide: the top runs the command, the
 * bottom (its name and ▾) opens choices. Drawn as a small button and a ▾
 * once the group steps down.
 */
export function RibbonSplitButton(props: {
  label: string;
  icon: JSX.Element;
  tooltip?: ButtonTooltip;
  disabled?: boolean;
  /** A toggle's state (Show Comments): marks the command pressed. */
  pressed?: boolean;
  testId?: string;
  onClick: () => void;
  /** The ▾'s name ("New slide with layout"). */
  menuLabel: string;
  menuTestId?: string;
  children: (close: () => void) => JSX.Element;
}) {
  const level = useContext(RibbonLevelContext);
  const sheet = useContext(RibbonSheetContext);
  // In a phone sheet, one tile opens the choices, the command itself first,
  // as PowerPoint for iPhone and iPad does.
  if (sheet)
    return (
      <RibbonPopover
        label={props.label}
        icon={props.icon}
        text={props.label}
        disabled={props.disabled}
        testId={props.testId}
        menuTestId={props.menuTestId}
      >
        {(close) => (
          <>
            <PopoverItem
              label={props.label}
              icon={<span class="flex [&_svg]:size-4">{props.icon}</span>}
              testId={props.testId && `${props.testId}-default`}
              checkbox={props.pressed !== undefined}
              active={props.pressed}
              onClick={() => {
                close();
                props.onClick();
              }}
            />
            <PopoverSeparator />
            {props.children(close)}
          </>
        )}
      </RibbonPopover>
    );
  // One menu for every level: it must not close when the ribbon re-measures.
  const menu = (
    <RibbonPopover
      label={props.menuLabel}
      text={level() === 0 ? props.label : undefined}
      disabled={props.disabled}
      testId={props.menuTestId}
    >
      {props.children}
    </RibbonPopover>
  );
  return (
    <div
      class={
        level() === 0
          ? 'flex h-full flex-col items-stretch'
          : 'flex items-center'
      }
    >
      <Show
        when={level() === 0}
        fallback={
          <RibbonTextButton
            aria-label={props.label}
            tooltip={props.tooltip}
            disabled={props.disabled}
            aria-pressed={props.pressed}
            data-testid={props.testId}
            onClick={() => props.onClick()}
          >
            <span class="flex shrink-0">{props.icon}</span>
            {props.label}
          </RibbonTextButton>
        }
      >
        <Button
          variant="ghost"
          size="sm"
          aria-label={props.label}
          tooltip={props.tooltip}
          disabled={props.disabled}
          aria-pressed={props.pressed}
          data-testid={props.testId}
          class="min-h-0 w-full flex-1 rounded-md px-2 [&_svg]:size-6"
          onClick={() => props.onClick()}
        >
          {props.icon}
        </Button>
      </Show>
      {menu}
    </div>
  );
}

/** Height and width fields stacked, as in PowerPoint's Size group. */
export function SizeFields(props: {
  height: number | undefined;
  width: number | undefined;
  disabled?: boolean;
  heightLabel: string;
  widthLabel: string;
  heightTestId?: string;
  widthTestId?: string;
  onHeight: (pt: number) => void;
  onWidth: (pt: number) => void;
}) {
  return (
    <RibbonStack>
      <div class="flex items-center gap-1.5 text-ink-muted text-xs">
        <span class="w-11" aria-hidden="true">
          Height
        </span>
        <NumberField
          label={props.heightLabel}
          unit="pt"
          value={props.height}
          min={1}
          max={10000}
          width="3.5rem"
          disabled={props.disabled}
          testId={props.heightTestId}
          onCommit={props.onHeight}
        />
      </div>
      <div class="flex items-center gap-1.5 text-ink-muted text-xs">
        <span class="w-11" aria-hidden="true">
          Width
        </span>
        <NumberField
          label={props.widthLabel}
          unit="pt"
          value={props.width}
          min={1}
          max={10000}
          width="3.5rem"
          disabled={props.disabled}
          testId={props.widthTestId}
          onCommit={props.onWidth}
        />
      </div>
    </RibbonStack>
  );
}

/** Small controls stacked in two or three rows, as in PowerPoint's groups. */
export function RibbonStack(props: { children: JSX.Element }) {
  if (useContext(RibbonSheetContext))
    return <div class="contents">{props.children}</div>;
  return (
    <div class="flex h-full flex-col items-start justify-center gap-px">
      {props.children}
    </div>
  );
}

/** One row of small controls inside a stack. */
export function RibbonRow(props: { children: JSX.Element }) {
  if (useContext(RibbonSheetContext))
    return <div class="contents">{props.children}</div>;
  return <div class="flex items-center gap-0.5">{props.children}</div>;
}

/**
 * A labelled group: its controls, its name under them, and PowerPoint's
 * corner launcher when there is a pane with all its options. When the tab
 * doesn't fit it steps down (`RibbonLevel`); at the last step it is one
 * button, named and drawn with `icon`, that opens the whole group.
 */
export function RibbonGroup(props: {
  label: string;
  /** Drawn on the group's button when it folds; the first control's icon. */
  icon?: JSX.Element;
  /** The corner button that opens every option (a format pane section). */
  launcher?: () => void;
  testId?: string;
  children: JSX.Element;
}) {
  if (useContext(RibbonSheetContext))
    return (
      <section
        role="group"
        aria-label={props.label}
        data-testid={props.testId}
        class="flex flex-col gap-1"
      >
        <h3 class="px-1 font-medium text-ink-muted text-xs">{props.label}</h3>
        {/* Tiles share the grid; anything else (a font box, a number
            field, a labelled row) takes a row of its own. */}
        <div class="grid grid-cols-[repeat(auto-fill,minmax(4.5rem,1fr))] items-start gap-1 [&>*:not(button)]:col-span-full [&>.contents>*:not(button)]:col-span-full [&>.contents>.contents>*:not(button)]:col-span-full">
          {props.children}
        </div>
      </section>
    );
  const layout = useContext(RibbonLayoutContext);
  let element: HTMLDivElement | undefined;
  const id = layout?.register(props.label, () => element);
  const level = (): RibbonLevel =>
    id !== undefined && layout ? layout.level(id) : 0;
  const content = children(() => (
    <RibbonLevelContext.Provider value={level}>
      {props.children}
    </RibbonLevelContext.Provider>
  ));
  // The folded menu stays mounted at every level: each measure walks the
  // levels from 0, and a menu rebuilt on the way would close while in use.
  const [menuOpen, setMenuOpen] = createSignal(false);
  return (
    <div
      ref={element}
      role="group"
      data-level={level()}
      data-testid={props.testId}
      aria-label={props.label}
      class="flex shrink-0 flex-col border-edge-muted border-r px-1 last:border-r-0"
      // Outside the desktop ribbon (a test page, say) a group sizes itself.
      classList={{ 'h-full': !!layout, 'h-[5.75rem]': !layout }}
    >
      <RibbonGroupMenu
        label={props.label}
        icon={props.icon}
        hidden={level() < 3}
        open={menuOpen()}
        onOpenChange={setMenuOpen}
      >
        {/* Folded, the group's controls show in its menu at full size: a
            copy of them made as it opens, so the row's own never move. */}
        <RibbonLevelContext.Provider value={(): RibbonLevel => 0}>
          <div class="flex h-[4.75rem] items-center gap-1">
            {props.children}
          </div>
        </RibbonLevelContext.Provider>
      </RibbonGroupMenu>
      <Show when={level() < 3}>
        <div class="flex min-h-0 flex-1 items-center gap-1 [&>*]:max-h-full">
          {content()}
        </div>
        {/* The launcher sits in the label row's end: the name keeps clear of it. */}
        <div
          class="relative flex h-4 shrink-0 items-center justify-center text-[11px] text-ink-extra-muted leading-none"
          classList={{ 'px-3': !props.launcher, 'px-5': !!props.launcher }}
        >
          <span class="truncate">{props.label}</span>
          <Show when={props.launcher}>
            {(launch) => (
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label={`${props.label} options`}
                tooltip={`${props.label} options`}
                class="absolute right-0 size-4 rounded-sm"
                onClick={() => launch()()}
              >
                <ArrowUpRight class="size-2.5 rotate-90" />
              </Button>
            )}
          </Show>
        </div>
      </Show>
    </div>
  );
}

/** A folded group: one large button with the group's name. */
function RibbonGroupMenu(props: {
  label: string;
  icon?: JSX.Element;
  hidden: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  children: JSX.Element;
}) {
  const focus = useContext(RibbonLayoutContext);
  return (
    <Popover
      open={props.open}
      onOpenChange={props.onOpenChange}
      placement="bottom-start"
      gutter={4}
    >
      <Popover.Trigger
        aria-label={props.label}
        as={Button}
        variant="ghost"
        size="sm"
        hidden={props.hidden}
        class="h-full min-h-0 w-auto min-w-12 flex-col justify-start gap-1 rounded-md px-1.5 pt-1.5 pb-1 text-xs leading-tight"
      >
        <span class="flex size-7 shrink-0 items-center justify-center [&_svg]:size-6">
          {props.icon ?? <SquaresFour />}
        </span>
        <span class="flex items-center gap-0.5 whitespace-nowrap">
          {props.label}
          <CaretDown class="size-2.5 opacity-60" />
        </span>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          as={Dropdown.ContentFrame}
          data-ribbon-menu
          class="p-1.5 text-xs outline-none"
          onKeyDown={(event) => {
            // As a ribbon dropdown: Escape closes only this menu.
            if (event.key !== 'Escape') return;
            event.preventDefault();
            event.stopPropagation();
            props.onOpenChange(false);
          }}
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            queueMicrotask(() => {
              const active = document.activeElement;
              if (!active || active === document.body) focus?.refocus();
            });
          }}
        >
          {props.children}
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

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
        class={
          props.field && !sheet
            ? selectTriggerClasses(
                `h-7 ${props.field} rounded-md px-2 text-ink text-xs disabled:opacity-50`
              )
            : sheet
              ? 'h-auto min-h-11 w-full flex-col justify-center gap-1 whitespace-normal rounded-lg px-1 py-1.5 text-center text-xs leading-tight'
              : large()
                ? 'h-full min-h-0 w-auto min-w-12 max-w-28 flex-col justify-start gap-1 whitespace-normal rounded-md px-1.5 pt-1.5 pb-1 text-center text-xs leading-tight'
                : 'h-6 min-h-0 gap-0.5 rounded-md px-1.5 text-xs [&_svg]:size-4'
        }
        // The open menu says what the control is; a tooltip would cover it.
        tooltip={captionTooltip(
          props.label,
          captionShown() || open(),
          props.disabled
        )}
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
            <span
              aria-hidden="true"
              class={cn(
                'flex size-7 shrink-0 items-center justify-center',
                sheet ? '[&_svg]:size-5' : '[&_svg]:size-6'
              )}
            >
              {props.icon}
            </span>
            {/* The ▾ flows with the words, held to the last one, so a long
              caption wraps whole ("Insert / Placeholder ▾") instead of
              being cut or leaving the ▾ alone on a line. */}
            <span class="line-clamp-2 min-w-0 max-w-full">
              {props.text ?? props.label}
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
            // Escape closes only the menu: the slide must not also see it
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
            // Back to the text or slide, never the page (where keys would
            // act on the slide's shapes).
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

/** The browser's screen color picker (Chromium), where there is one. */
interface EyeDropperApi {
  open: () => Promise<{ sRGBHex: string }>;
}
const eyeDropper = (): (new () => EyeDropperApi) | undefined =>
  (window as unknown as { EyeDropper?: new () => EyeDropperApi }).EyeDropper;

/** `#rrggbb` or `rgb(r, g, b)` as `RRGGBB`. */
function toHex(css: string): string | undefined {
  const hex = /^#?([0-9a-f]{6})$/i.exec(css.trim());
  if (hex) return hex[1].toUpperCase();
  const rgb = /^rgba?\((\d+),\s*(\d+),\s*(\d+)/i.exec(css.trim());
  if (!rgb) return undefined;
  return rgb
    .slice(1, 4)
    .map((v) => Math.min(255, Number(v)).toString(16).padStart(2, '0'))
    .join('')
    .toUpperCase();
}

// Named before the picker was shared; renaming it would drop people's colors.
const RECENT_KEY = 'pptx-recent-colors';
const isHex = (v: unknown): v is string =>
  typeof v === 'string' && /^[0-9A-F]{6}$/.test(v);
function loadRecent(): string[] {
  try {
    const stored: unknown = JSON.parse(
      localStorage.getItem(RECENT_KEY) ?? '[]'
    );
    return Array.isArray(stored) ? stored.filter(isHex).slice(0, 10) : [];
  } catch {
    return [];
  }
}
/** Custom colors picked lately (More colors, Eyedropper), newest first. */
const [recentColors, setRecentColors] = createSignal<string[]>(loadRecent());
function rememberColor(hex: string) {
  const next = [hex, ...recentColors().filter((c) => c !== hex)].slice(0, 10);
  setRecentColors(next);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    // Storage may be unavailable (private windows); the session keeps them.
  }
}

/**
 * PowerPoint's color picker: theme grid, standard colors, recent colors,
 * none, custom, and the Eyedropper.
 */
export function ColorPicker(props: {
  themeGrid: Swatch[][];
  standard: Swatch[];
  onPick: (value: string | null) => void;
  /** Label of the "no color" choice; omitted when there is none. */
  noneLabel?: string;
  testId?: string;
}) {
  let custom!: HTMLInputElement;
  /** A color from More colors or the Eyedropper (`#rrggbb` or `rgb(…)`). */
  const pickCustom = (css: string) => {
    const hex = toHex(css);
    if (!hex) return;
    rememberColor(hex);
    props.onPick(hex);
  };
  const swatch = (s: Swatch) => (
    <button
      type="button"
      title={s.label}
      aria-label={s.label}
      class="size-4 border border-edge-muted hover:outline hover:outline-2 hover:outline-accent"
      style={{ background: s.css }}
      onClick={() => props.onPick(s.value)}
    />
  );
  return (
    <div class="flex min-w-52 flex-col gap-1.5" data-testid={props.testId}>
      <Show when={props.noneLabel}>
        <PopoverItem
          label={props.noneLabel!}
          icon={
            <span class="block size-3.5 border border-edge bg-[linear-gradient(to_top_right,transparent_45%,red_45%,red_55%,transparent_55%)]" />
          }
          onClick={() => props.onPick(null)}
        />
      </Show>
      <Show when={props.themeGrid.length > 0}>
        <PopoverLabel>Theme colors</PopoverLabel>
        <div class="flex justify-between px-1">
          <For each={props.themeGrid}>
            {(column) => (
              <div class="flex flex-col gap-0.5">
                {swatch(column[0])}
                <div class="mt-1 flex flex-col">
                  <For each={column.slice(1)}>{swatch}</For>
                </div>
              </div>
            )}
          </For>
        </div>
      </Show>
      <PopoverLabel>Standard colors</PopoverLabel>
      <div class="flex justify-between px-1">
        <For each={props.standard}>{swatch}</For>
      </div>
      <Show when={recentColors().length > 0}>
        <PopoverLabel>Recent colors</PopoverLabel>
        <div class="flex gap-[5px] px-1" data-testid="color-picker-recent">
          <For each={recentColors()}>
            {(hex) => swatch({ value: hex, css: `#${hex}`, label: `#${hex}` })}
          </For>
        </div>
      </Show>
      <PopoverItem
        label="More colors…"
        icon={
          <span class="block size-3.5 rounded-full bg-[conic-gradient(red,yellow,lime,cyan,blue,magenta,red)]" />
        }
        onClick={() => custom.click()}
      />
      <Show when={eyeDropper()}>
        {(EyeDropper) => (
          <PopoverItem
            label="Eyedropper"
            icon={<Eyedropper class="size-4" />}
            testId="color-picker-eyedropper"
            onClick={() => {
              const Ctor = EyeDropper();
              new Ctor()
                .open()
                .then(({ sRGBHex }) => pickCustom(sRGBHex))
                // Escape cancels the pick.
                .catch(() => {});
            }}
          />
        )}
      </Show>
      <input
        ref={custom}
        type="color"
        class="sr-only"
        tabIndex={-1}
        data-testid="color-picker-more"
        onChange={(e) => pickCustom(e.currentTarget.value)}
      />
    </div>
  );
}

/**
 * A small number field that commits on Enter or blur. Arrow keys step it.
 */
export function NumberField(props: {
  label: string;
  value: number | undefined;
  onCommit: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  /** Shown after the number ("pt", "°"). */
  unit?: string;
  width?: string;
  disabled?: boolean;
  testId?: string;
  precision?: number;
  /**
   * Commits a typed number even when it equals the value shown (zoom: typing
   * the Fit percentage sets that zoom, leaving Fit).
   */
  commitUnchanged?: boolean;
}) {
  const format = (value: number | undefined) =>
    value === undefined
      ? ''
      : String(
          Math.round(value * 10 ** (props.precision ?? 1)) /
            10 ** (props.precision ?? 1)
        );
  const shown = () => format(props.value);
  let input!: HTMLInputElement;
  /** Typed text not committed yet. */
  let dirty = false;
  // Mirrors the value into the field unless something typed is pending: an
  // edit landing meanwhile must not wipe it.
  createEffect(() => {
    const value = shown();
    if (!dirty) input.value = value;
  });
  /** Commits typed text (blur, Enter, or arrow steps); shows what was set. */
  const commit = (el: HTMLInputElement) => {
    if (!dirty) return;
    dirty = false;
    const n = Number.parseFloat(el.value);
    if (!Number.isFinite(n)) {
      el.value = shown();
      return;
    }
    const clamped = Math.min(
      props.max ?? Number.POSITIVE_INFINITY,
      Math.max(props.min ?? Number.NEGATIVE_INFINITY, n)
    );
    el.value = format(clamped);
    if (props.commitUnchanged || clamped !== props.value)
      props.onCommit(clamped);
  };
  return (
    <label
      class="flex h-7 items-center gap-1 rounded-md border border-edge-muted bg-input px-1.5 text-xs focus-within:border-accent"
      classList={{ 'opacity-50': props.disabled }}
      title={props.label}
    >
      <span class="sr-only">{props.label}</span>
      <input
        ref={input}
        type="text"
        inputmode="decimal"
        data-testid={props.testId}
        disabled={props.disabled}
        class="min-w-0 bg-transparent text-right text-ink tabular-nums outline-none"
        style={{ width: props.width ?? '2.5rem' }}
        onInput={() => {
          dirty = true;
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            dirty = false;
            e.currentTarget.value = shown();
            // In a ribbon menu, Escape goes on to close the menu, which
            // hands the keyboard back; elsewhere the field lets go of it.
            if (!e.currentTarget.closest('[data-ribbon-menu]'))
              e.currentTarget.blur();
            return;
          }
          e.stopPropagation();
          if (e.key === 'Enter') {
            e.preventDefault();
            commit(e.currentTarget);
          } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
            e.preventDefault();
            const step = (props.step ?? 1) * (e.shiftKey ? 10 : 1);
            const base = dirty
              ? Number.parseFloat(e.currentTarget.value) || 0
              : (props.value ?? 0);
            e.currentTarget.value = String(
              base + (e.key === 'ArrowUp' ? step : -step)
            );
            dirty = true;
            commit(e.currentTarget);
          }
        }}
        onBlur={(e) => commit(e.currentTarget)}
      />
      <Show when={props.unit}>
        <span class="text-ink-muted">{props.unit}</span>
      </Show>
    </label>
  );
}

/** A colored bar under an icon showing the current color. */
export function ColorBarIcon(props: { icon: JSX.Element; color?: string }) {
  return (
    <span class="flex flex-col items-center">
      {props.icon}
      <span
        class="-mt-0.5 h-[3px] w-3.5 rounded-sm"
        style={{ background: props.color ?? 'currentColor' }}
      />
    </span>
  );
}
