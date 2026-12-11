/**
 * Building blocks of the ribbon: compact buttons, split buttons, labelled
 * groups, and re-exports of the shared popover and field primitives.
 */

import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import { Popover } from '@kobalte/core/popover';
import { cn, Dropdown } from '@ui';
import {
  Button,
  type ButtonProps,
  type ButtonTooltip,
} from '@ui/components/Button';
import {
  children,
  createSignal,
  For,
  type JSX,
  Show,
  splitProps,
  useContext,
} from 'solid-js';
import {
  captionTooltip,
  RibbonCaption,
  RibbonLayoutContext,
  type RibbonLevel,
  RibbonLevelContext,
  RibbonSheetContext,
} from './context';
import { NumberField } from './fields';
import { PopoverItem, PopoverSeparator, RibbonPopover } from './popover';

export {
  RibbonCaption,
  type RibbonLayout,
  RibbonLayoutContext,
  type RibbonLevel,
  useInRibbonSheet,
} from './context';
export { ColorBarIcon, NumberField } from './fields';
export {
  PopoverItem,
  PopoverLabel,
  PopoverRow,
  PopoverSeparator,
  RibbonPopover,
} from './popover';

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
 * A large button: a 24px icon over its label (for example Paste or Shapes).
 * Drawn as a small one once the group steps down.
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
 * A split button: the top runs the command, the bottom (its name and ▾) opens
 * choices. Drawn as a small button and a ▾ once the group steps down.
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
  /** The ▾'s accessible name. */
  menuLabel: string;
  menuTestId?: string;
  children: (close: () => void) => JSX.Element;
}) {
  const level = useContext(RibbonLevelContext);
  const sheet = useContext(RibbonSheetContext);
  // In a phone sheet, one tile opens the choices with the command itself first.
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

/** Height and width fields stacked in a Size group. */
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

/** Small controls stacked in two or three rows inside a ribbon group. */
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
 * A labelled group: its controls, its name under them, and a corner launcher
 * when there is a pane with all its options. When the tab doesn't fit it
 * steps down (`RibbonLevel`); at the last step it is one button, named and
 * drawn with `icon`, that opens the whole group.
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
