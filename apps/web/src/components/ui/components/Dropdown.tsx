import { createCloseOnNavigation } from '@components/app/mobile/close-on-navigation';
import { MenuScrollArea } from '@core/component/ScrollArea';
import { isModality } from '@core/mobile/inputModality';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import CheckIcon from '@icon/system/regular/check.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import {
  DropdownMenu as KobalteDropdownMenu,
  type DropdownMenuTriggerProps as KobalteDropdownTriggerProps,
} from '@kobalte/core/dropdown-menu';
import {
  type ComponentProps,
  createSignal,
  type JSX,
  onCleanup,
  Show,
  splitProps,
  type ValidComponent,
} from 'solid-js';
import { copyFromMenu } from '../utils/announce-copied';
import { cn } from '../utils/classname';
import { MENU_ITEM_DIM } from '../utils/menu-item-dim';
import {
  addCtrlJKMenuNavigation,
  highlightFirstMenuItemOnOpen,
} from '../utils/menuKeyboardNavigation';
import { createMenuStack, MenuStackProvider } from '../utils/menuStack';
import { createMultiSelectIntent } from '../utils/multiSelectSelection';
import {
  createSelectionDismissal,
  type SelectionDismissal,
} from '../utils/selectionDismissal';
import { Button, type ButtonProps } from './Button';
import { MultiSelectItemContent } from './MultiSelectItemContent';
import { MenuSurface, type SurfaceProps } from './Surface';
import { Tooltip } from './Tooltip';

/*
<Dropdown>
  <Dropdown.Trigger>Filter</Dropdown.Trigger>
  <Dropdown.Content>
    <Dropdown.Group>
      <Dropdown.Item></Dropdown.Item>
    </Dropdown.Group>
  </Dropdown.Content>
</Dropdown>
*/

/*
// Kobalte's "grace polygon" keeps an open sub alive when the
// pointer crosses toward its content. For sibling In/From triggers,
// that means moving between them leaves the prior sub stuck open
// and the prior trigger stuck with data-highlighted. Force focus
// + open so Kobalte's parent selection manager updates to this
// trigger and the shared signal closes the sibling.
*/

// const DROPDOWN_CONTENT_CLASS = 'z-action-menu bg-surface rounded-xl ring-1 ring-edge shadow-menu p-1.5';
// const DROPDOWN_ITEM_CLASS = 'rounded-md hover:bg-ink/3 focus:bg-ink/3 data-[highlighted]:bg-ink/3';

type PortalMount = ComponentProps<typeof KobalteDropdownMenu.Portal>['mount'];
type DropdownPortalScope = 'local';

export type DropdownSubContentProps = ComponentProps<
  typeof KobalteDropdownMenu.SubContent
> & {
  depth?: SurfaceProps['depth'];
  mount?: PortalMount;
  portalScope?: DropdownPortalScope;
};
export type DropdownContentProps = ComponentProps<
  typeof KobalteDropdownMenu.Content
> & {
  depth?: SurfaceProps['depth'];
  mount?: PortalMount;
  portalScope?: DropdownPortalScope;
  /** Block pointer interaction behind the menu with a transparent backdrop. */
  blockingBackdrop?: boolean;
  /** A header pinned above the scrolling list, such as a search field. */
  header?: JSX.Element;
  /**
   * A footer pinned under the scrolling list, on the menu's own surface with
   * a top divider. Its items are part of the menu.
   */
  footer?: JSX.Element;
};
export type DropdownTriggerProps<T extends ValidComponent = 'button'> =
  ButtonProps<T> & KobalteDropdownTriggerProps<T>;
export type DropdownItemIndicatorProps = ComponentProps<
  typeof KobalteDropdownMenu.ItemIndicator
>;
export type DropdownCheckboxItemProps = Omit<
  ComponentProps<typeof KobalteDropdownMenu.CheckboxItem>,
  'closeOnSelect' | 'onChange'
> & {
  indicator?: JSX.Element;
  closeOnSelect?: SelectionDismissal;
  onChange?: (checked: boolean) => void;
};
export type DropdownSubTriggerProps = ComponentProps<
  typeof KobalteDropdownMenu.SubTrigger
>;
export type DropdownRadioItemProps = ComponentProps<
  typeof KobalteDropdownMenu.RadioItem
>;
export type DropdownGroupLabelProps = ComponentProps<
  typeof KobalteDropdownMenu.GroupLabel
>;
export type DropdownGroupProps = ComponentProps<
  typeof KobalteDropdownMenu.Group
>;
export type DropdownItemProps = Omit<
  ComponentProps<typeof KobalteDropdownMenu.Item>,
  'closeOnSelect'
> & {
  closeOnSelect?: SelectionDismissal;
  /**
   * Shows the item as unavailable and explains why: a tooltip beside the row
   * on hover or keyboard focus, a second line on touch. Unlike `disabled`, the
   * row stays reachable so the reason can be read; selecting it does nothing.
   */
  disabledReason?: string;
};
/** A persistent menu item that reports copy completion with inline success feedback. */
export type DropdownCopyItemProps = Omit<
  DropdownItemProps,
  'onSelect' | 'closeOnSelect' | 'disabledReason' | 'children'
> & {
  onCopy: () => void | boolean | Promise<void | boolean>;
  icon?: JSX.Element;
  children: JSX.Element;
};
export type DropdownMultiSelectItemProps = Omit<
  DropdownItemProps,
  'onSelect' | 'closeOnSelect'
> & {
  checked: boolean;
  label: string;
  onChange: (checked: boolean) => void;
  onOnly: () => void;
  onlyLabel?: string;
  onlyAriaLabel?: string;
};
export type DropdownSubProps = ComponentProps<typeof KobalteDropdownMenu.Sub>;

// Text size is inherited from `Dropdown.Content` (defaults to `text-sm`) so a
// menu can be resized by passing a `text-*` class to the content.
const ROW_CLASS = `group menu-row-icon ${MENU_ITEM_DIM} rounded-lg w-full flex items-center gap-2 p-1.5 px-2 text-left font-normal cursor-default outline-none data-highlighted:bg-ink/5 data-disabled:opacity-50 data-disabled:cursor-not-allowed`;

function resolvePortalMount(
  searchRef: HTMLElement | undefined,
  mount: PortalMount,
  portalScope: DropdownPortalScope | undefined
): PortalMount {
  if (mount || portalScope !== 'local') return mount;
  return searchRef?.closest<HTMLElement>('.portal-scope') ?? undefined;
}

/** Shared menu chrome for controls that retain listbox or combobox semantics. */
function DropdownContentFrame(props: SurfaceProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <MenuSurface
      hideBorder
      {...rest}
      class={cn(
        'menu-surface rounded-xl size-auto z-action-menu menu-open-animation text-sm',
        local.class
      )}
    />
  );
}

function DropdownItemFrame(props: JSX.HTMLAttributes<HTMLDivElement>) {
  const [local, rest] = splitProps(props, ['class']);
  return <div {...rest} class={cn(ROW_CLASS, local.class)} />;
}

function DropdownGroupFrame(props: JSX.HTMLAttributes<HTMLDivElement>) {
  const [local, rest] = splitProps(props, ['class']);
  return <div {...rest} class={cn('flex flex-col p-1.5', local.class)} />;
}

function installKeyboardNavigation(el: HTMLElement) {
  const cleanup = addCtrlJKMenuNavigation(el);
  onCleanup(cleanup);
}

// Kobalte's dismissable layer deliberately defers "outside interaction"
// dismissal on touch devices until a `click` event fires, so that a
// scroll/swipe passing over the trigger isn't mistaken for a tap (see
// createInteractOutside in @kobalte/core). A tap outside naturally produces
// that click, so it still closes the menu. But a swipe (e.g. scrolling a
// list behind the dropdown, or a swipe gesture that passes near it) never
// produces a click, so it's left open — anywhere a tap dismisses the menu,
// a swipe should too.
//
// We detect a swipe as touch movement past a small threshold that starts
// outside the menu content, then dispatch a synthetic Escape keydown — the
// same signal Kobalte's DismissableLayer already uses to close the
// top-most open layer — rather than synthesizing a `click`, which could
// wrongly activate whatever element the swipe happened to pass over.
const SWIPE_DISMISS_THRESHOLD_PX = 10;

function installSwipeToDismiss(contentEl: HTMLElement) {
  if (!isTouchDevice()) return;

  let startX = 0;
  let startY = 0;
  let tracking = false;

  function onTouchStart(e: TouchEvent) {
    const touch = e.touches[0];
    const target = e.target as Node | null;
    if (!touch || !target || contentEl.contains(target)) {
      tracking = false;
      return;
    }
    startX = touch.clientX;
    startY = touch.clientY;
    tracking = true;
  }

  function onTouchMove(e: TouchEvent) {
    if (!tracking) return;
    const touch = e.touches[0];
    if (!touch) return;

    const dx = touch.clientX - startX;
    const dy = touch.clientY - startY;
    if (Math.hypot(dx, dy) < SWIPE_DISMISS_THRESHOLD_PX) return;

    tracking = false;
    document.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
      })
    );
  }

  function stopTracking() {
    tracking = false;
  }

  document.addEventListener('touchstart', onTouchStart, { passive: true });
  document.addEventListener('touchmove', onTouchMove, { passive: true });
  document.addEventListener('touchend', stopTracking, { passive: true });
  document.addEventListener('touchcancel', stopTracking, { passive: true });

  onCleanup(() => {
    document.removeEventListener('touchstart', onTouchStart);
    document.removeEventListener('touchmove', onTouchMove);
    document.removeEventListener('touchend', stopTracking);
    document.removeEventListener('touchcancel', stopTracking);
  });
}

function callRef<T>(ref: ((el: T) => void) | undefined, el: T) {
  ref?.(el);
}

function DropdownContent(props: DropdownContentProps) {
  const stack = createMenuStack();
  let searchRef: HTMLDivElement | undefined;
  let contentRef: HTMLElement | undefined;
  const [backdropZIndex, setBackdropZIndex] = createSignal<string>();
  const [local, rest] = splitProps(props, [
    'depth',
    'class',
    'mount',
    'portalScope',
    'children',
    'ref',
    'onOpenAutoFocus',
    'blockingBackdrop',
    'header',
    'footer',
  ]);
  const handleOpenAutoFocus = (event: Event) => {
    if (local.blockingBackdrop && contentRef) {
      // Match custom menu layers; the following menu paints above the backdrop.
      setBackdropZIndex(getComputedStyle(contentRef).zIndex);
    }
    local.onOpenAutoFocus?.(event);
    // A tap-opened menu shouldn't start with a hover-like highlight
    if (!event.defaultPrevented && contentRef && !isModality('touch')) {
      highlightFirstMenuItemOnOpen(contentRef);
    }
  };
  const setContentRef = (el: HTMLElement) => {
    installKeyboardNavigation(el);
    installSwipeToDismiss(el);
    contentRef = el;
    stack.setElement(el);
    callRef(local.ref, el);
  };

  return (
    <MenuStackProvider value={stack.context}>
      <div class="hidden" ref={searchRef} />
      <KobalteDropdownMenu.Portal
        mount={
          local.mount ??
          stack.parentMount() ??
          resolvePortalMount(searchRef, undefined, local.portalScope)
        }
      >
        <Show when={local.blockingBackdrop}>
          <div
            class="fixed inset-0 z-action-menu pointer-events-auto"
            style={{ 'z-index': stack.context.zIndex() || backdropZIndex() }}
            aria-hidden="true"
          />
        </Show>
        <KobalteDropdownMenu.Content
          // The menu is capped and the list between the pinned header and
          // footer scrolls. A caller's own max-h-* class replaces the cap.
          class={cn(
            'flex flex-col max-h-[min(20rem,var(--kb-popper-content-available-height,100dvh))]',
            local.class
          )}
          depth={local.depth}
          as={DropdownContentFrame}
          {...rest}
          onOpenAutoFocus={handleOpenAutoFocus}
          ref={setContentRef}
        >
          <Show when={local.header}>
            <div class="shrink-0">{local.header}</div>
          </Show>
          <MenuScrollArea class="flex flex-col divide-y divide-edge-divider">
            {local.children}
          </MenuScrollArea>
          <Show when={local.footer}>
            <div class="shrink-0 border-t border-edge-divider">
              {local.footer}
            </div>
          </Show>
        </KobalteDropdownMenu.Content>
      </KobalteDropdownMenu.Portal>
    </MenuStackProvider>
  );
}

function DropdownSubContent(props: DropdownSubContentProps) {
  const stack = createMenuStack();
  let searchRef: HTMLDivElement | undefined;
  const [local, rest] = splitProps(props, [
    'depth',
    'class',
    'mount',
    'portalScope',
    'children',
    'ref',
  ]);
  const setContentRef = (el: HTMLElement) => {
    installKeyboardNavigation(el);
    installSwipeToDismiss(el);
    stack.setElement(el);
    callRef(local.ref, el);
  };

  return (
    <MenuStackProvider value={stack.context}>
      <div class="hidden" ref={searchRef} />
      <KobalteDropdownMenu.Portal
        mount={
          local.mount ??
          stack.parentMount() ??
          resolvePortalMount(searchRef, undefined, local.portalScope)
        }
      >
        <KobalteDropdownMenu.SubContent
          class={cn('flex flex-col', local.class)}
          depth={local.depth}
          as={DropdownContentFrame}
          {...rest}
          ref={setContentRef}
        >
          <MenuScrollArea class="flex flex-col divide-y divide-edge-divider">
            {local.children}
          </MenuScrollArea>
        </KobalteDropdownMenu.SubContent>
      </KobalteDropdownMenu.Portal>
    </MenuStackProvider>
  );
}

function DropdownGroup(props: DropdownGroupProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <KobalteDropdownMenu.Group
      as={DropdownGroupFrame}
      class={local.class}
      {...rest}
    />
  );
}

function DropdownGroupLabel(props: DropdownGroupLabelProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <KobalteDropdownMenu.GroupLabel
      class={cn(
        'px-2 h-7 flex items-center text-xs text-ink-extra-muted',
        local.class
      )}
      {...rest}
    />
  );
}

const CHECKBOX_ITEM_BOX_CLASS = cn(
  'inline-flex items-center justify-center size-3.5 shrink-0 rounded-sm',
  'border border-transparent text-surface',
  'group-data-highlighted:border-edge-muted',
  'group-data-checked:bg-accent group-data-checked:border-accent'
);

function DropdownCheckboxItem(props: DropdownCheckboxItemProps) {
  const selection = createSelectionDismissal();
  const [local, rest] = splitProps(props, [
    'class',
    'children',
    'indicator',
    'ref',
    'closeOnSelect',
  ]);
  // A plain function, not a JSX ternary: Solid compiles a ternary prop into a
  // getter that creates a memo, and Kobalte reads it in its select handler,
  // outside any owner.
  const closeOnSelect = () =>
    local.closeOnSelect === 'unless-shift'
      ? selection.shouldClose()
      : local.closeOnSelect;
  return (
    <KobalteDropdownMenu.CheckboxItem
      class={cn(ROW_CLASS, local.class)}
      {...rest}
      ref={(element) => {
        selection.track(element);
        callRef(local.ref, element);
      }}
      closeOnSelect={closeOnSelect()}
    >
      {local.indicator ?? (
        <div class={CHECKBOX_ITEM_BOX_CLASS}>
          <KobalteDropdownMenu.ItemIndicator>
            <CheckIcon class="size-2.5" />
          </KobalteDropdownMenu.ItemIndicator>
        </div>
      )}
      {local.children}
    </KobalteDropdownMenu.CheckboxItem>
  );
}

/**
 * Clicking a row or its checkbox, or Space, toggles without closing; Enter
 * adds and closes. Shift activation and Only replace the group selection
 * without closing.
 *
 * @do Use for options in a multiselect filter, not independent settings.
 * @do Replace only this item's group in `onOnly`, preserving other filters.
 */
function DropdownMultiSelectItem(props: DropdownMultiSelectItemProps) {
  const selectionIntent = createMultiSelectIntent();
  const [local, rest] = splitProps(props, [
    'checked',
    'label',
    'onChange',
    'onOnly',
    'onlyLabel',
    'onlyAriaLabel',
    'class',
    'children',
    'ref',
  ]);
  return (
    <KobalteDropdownMenu.Item
      {...rest}
      role="menuitemcheckbox"
      aria-label={local.label}
      aria-checked={local.checked}
      textValue={local.label}
      aria-keyshortcuts="Space Enter Shift+Enter"
      class={cn(ROW_CLASS, 'touch:min-h-11', local.class)}
      ref={(element) => {
        selectionIntent.track(element);
        callRef(local.ref, element);
      }}
      closeOnSelect={selectionIntent.shouldClose()}
      onSelect={() => {
        if (selectionIntent.intent() === 'only') local.onOnly();
        else
          local.onChange(selectionIntent.intent() === 'add' || !local.checked);
      }}
    >
      <MultiSelectItemContent
        checked={local.checked}
        label={local.label}
        disabled={rest.disabled}
        onOnly={local.onOnly}
        onlyLabel={local.onlyLabel}
        onlyAriaLabel={local.onlyAriaLabel}
      >
        {local.children}
      </MultiSelectItemContent>
    </KobalteDropdownMenu.Item>
  );
}

function DropdownItemIndicator(props: DropdownItemIndicatorProps) {
  return <KobalteDropdownMenu.ItemIndicator {...props} />;
}

function DropdownSubTrigger(props: DropdownSubTriggerProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <KobalteDropdownMenu.SubTrigger
      class={cn(ROW_CLASS, 'justify-between', local.class)}
      {...rest}
    />
  );
}

function DropdownRadioItem(props: DropdownRadioItemProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <KobalteDropdownMenu.RadioItem
      class={cn(ROW_CLASS, local.class)}
      {...rest}
    />
  );
}

function DropdownSub(props: DropdownSubProps) {
  return <KobalteDropdownMenu.Sub gutter={2} shift={-7} {...props} />;
}

function DropdownItem(props: DropdownItemProps) {
  const selection = createSelectionDismissal();
  const [local, rest] = splitProps(props, [
    'class',
    'ref',
    'closeOnSelect',
    'disabledReason',
  ]);
  // A plain function, not a JSX ternary: Solid compiles a ternary prop into a
  // getter that creates a memo, and Kobalte reads it in its select handler,
  // outside any owner.
  const closeOnSelect = () =>
    local.closeOnSelect === 'unless-shift'
      ? selection.shouldClose()
      : local.closeOnSelect;
  return (
    <Show
      when={local.disabledReason}
      fallback={
        <KobalteDropdownMenu.Item
          class={cn(ROW_CLASS, local.class)}
          {...rest}
          ref={(element) => {
            selection.track(element);
            callRef(local.ref, element);
          }}
          closeOnSelect={closeOnSelect()}
        />
      }
    >
      {(reason) => (
        <UnavailableItem {...rest} class={local.class} reason={reason()} />
      )}
    </Show>
  );
}

function DropdownCopyItem(props: DropdownCopyItemProps) {
  const [local, rest] = splitProps(props, [
    'onCopy',
    'children',
    'ref',
    'icon',
  ]);
  return (
    <DropdownItem
      {...rest}
      ref={local.ref}
      onSelect={() => copyFromMenu(local.onCopy)}
    >
      {local.icon ?? <CopyIcon class="size-4 shrink-0" />}
      {local.children}
    </DropdownItem>
  );
}

/**
 * Kobalte skips `disabled` items, so their reason could never be reached by
 * keyboard. This row keeps its place in the menu, announced as disabled.
 */
function UnavailableItem(
  props: Omit<DropdownItemProps, 'closeOnSelect' | 'disabledReason'> & {
    reason: string;
  }
) {
  const [local, rest] = splitProps(props, [
    'class',
    'ref',
    'reason',
    'children',
    'onSelect',
    'disabled',
  ]);
  // Kobalte focuses the row on hover as well as on arrow keys.
  const [focused, setFocused] = createSignal(false);
  return (
    <Tooltip
      label={local.reason}
      placement="right"
      open={focused()}
      class="w-full"
    >
      <KobalteDropdownMenu.Item
        {...rest}
        class={cn(ROW_CLASS, 'touch:flex-wrap touch:gap-y-0.5', local.class)}
        closeOnSelect={false}
        aria-disabled="true"
        data-disabled=""
        ref={(element) => {
          const show = () => setFocused(true);
          const hide = () => setFocused(false);
          // The menu marks Escape handled before layers see it, so the
          // reason's tooltip, still on top, would keep the menu open.
          const hideOnEscape = (event: KeyboardEvent) => {
            if (event.key === 'Escape') hide();
          };
          element.addEventListener('focus', show);
          element.addEventListener('blur', hide);
          element.addEventListener('keydown', hideOnEscape);
          onCleanup(() => {
            element.removeEventListener('focus', show);
            element.removeEventListener('blur', hide);
            element.removeEventListener('keydown', hideOnEscape);
          });
          callRef(local.ref, element);
        }}
      >
        {local.children}
        <KobalteDropdownMenu.ItemDescription class="sr-only touch:not-sr-only touch:basis-full touch:text-xs touch:text-ink-muted">
          {local.reason}
        </KobalteDropdownMenu.ItemDescription>
      </KobalteDropdownMenu.Item>
    </Tooltip>
  );
}

function DropdownTrigger<T extends ValidComponent = 'button'>(
  props: DropdownTriggerProps<T>
) {
  return (
    <KobalteDropdownMenu.Trigger<ValidComponent>
      variant="secondary"
      as={Button}
      size="sm"
      {...props}
    />
  );
}

/**
 * The menu root. On touch it closes when the app navigates to another page,
 * as sheets do (`createCloseOnNavigation`): its content is portaled to the
 * body, so a menu whose owner outlives the navigation would stay over the new
 * page. It holds uncontrolled open state itself so navigation can close it.
 */
function DropdownRoot(props: ComponentProps<typeof KobalteDropdownMenu>) {
  const [local, rest] = splitProps(props, [
    'open',
    'defaultOpen',
    'onOpenChange',
  ]);
  const [uncontrolledOpen, setUncontrolledOpen] = createSignal(
    local.defaultOpen ?? false
  );
  const open = () => local.open ?? uncontrolledOpen();
  const changeOpen = (next: boolean) => {
    if (local.open === undefined) setUncontrolledOpen(next);
    local.onOpenChange?.(next);
  };
  createCloseOnNavigation({
    open: () => isTouchDevice() && open(),
    close: () => changeOpen(false),
  });
  return (
    <KobalteDropdownMenu
      gutter={4}
      {...rest}
      open={open()}
      onOpenChange={changeOpen}
    />
  );
}

export const Dropdown = Object.assign(DropdownRoot, {
  RadioGroup:
    KobalteDropdownMenu.RadioGroup /* passthrough — pure logical wrapper */,
  Separator:
    KobalteDropdownMenu.Separator /* passthrough — styled via class at use sites */,
  ItemIndicator: DropdownItemIndicator,
  ItemLabel:
    KobalteDropdownMenu.ItemLabel /* passthrough — names the item for assistive tech */,
  ItemDescription:
    KobalteDropdownMenu.ItemDescription /* passthrough — describes the item for assistive tech */,
  CheckboxItem: DropdownCheckboxItem,
  MultiSelectItem: DropdownMultiSelectItem,
  SubContent: DropdownSubContent,
  SubTrigger: DropdownSubTrigger,
  GroupLabel: DropdownGroupLabel,
  RadioItem: DropdownRadioItem,
  Content: DropdownContent,
  ContentFrame: DropdownContentFrame,
  GroupFrame: DropdownGroupFrame,
  ItemFrame: DropdownItemFrame,
  Trigger: DropdownTrigger,
  Group: DropdownGroup,
  Item: DropdownItem,
  CopyItem: DropdownCopyItem,
  Sub: DropdownSub,
});
