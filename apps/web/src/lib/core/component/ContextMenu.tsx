import type { HotkeyToken } from '@core/hotkey/tokens';
import { isMobile } from '@core/mobile/isMobile';
import CaretRight from '@icon/system/regular/caret-right.svg?component-solid';
import CheckIcon from '@icon/system/regular/check.svg?component-solid';
import CopyIcon from '@icon/system/regular/copy.svg?component-solid';
import { ContextMenu } from '@kobalte/core/context-menu';
import {
  addCtrlJKMenuNavigation,
  cn,
  highlightFirstMenuItemOnOpen,
  MenuLayer,
} from '@ui';
import { Hotkey } from '@ui/components/Hotkey';
import { copyFromMenu } from '@ui/utils/announce-copied';
import { MENU_ITEM_DIM } from '@ui/utils/menu-item-dim';
import { createMenuStack, MenuStackProvider } from '@ui/utils/menuStack';
import {
  type Component,
  type ComponentProps,
  createEffect,
  type JSX,
  Match,
  onCleanup,
  type ParentProps,
  Show,
  Switch,
  splitProps,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { MenuScrollArea } from './ScrollArea';

/*
 * ContextMenu-only abstractions. The DropdownMenu equivalents that used to
 * live alongside these (in the old `Menu.tsx`) have been retired in favor of
 * `@ui` `Dropdown`. Right-click menus still use this file because they need
 * separate behavior + positioning from the click-triggered Dropdown. The
 * content wrapper also accepts a click-menu content component when a surface
 * (such as sidebar Search) should match the context menus.
 */

type BaseMenuItemWrapperProps = {
  children: JSX.Element;
  disabled?: boolean;
  onClick?: () => void;
  closeOnSelect?: boolean;
  selectorType?: 'checkbox' | 'radio';
  class?: string;
};

type CheckboxMenuItemWrapperProps = BaseMenuItemWrapperProps & {
  selectorType: 'checkbox';
  checked?: boolean;
  onChange?: (value: boolean) => void;
};

type RadioMenuItemWrapperProps = BaseMenuItemWrapperProps & {
  selectorType: 'radio';
  value: string;
};

type MenuItemWrapperProps =
  | BaseMenuItemWrapperProps
  | CheckboxMenuItemWrapperProps
  | RadioMenuItemWrapperProps;

function MenuItemWrapper(props: MenuItemWrapperProps) {
  return (
    <Switch>
      <Match when={props.selectorType === 'checkbox'}>
        <ContextMenu.CheckboxItem
          class={props.class}
          checked={(props as CheckboxMenuItemWrapperProps).checked}
          onChange={(props as CheckboxMenuItemWrapperProps).onChange}
          disabled={props.disabled}
          onSelect={props.onClick}
          closeOnSelect={props.closeOnSelect}
        >
          {props.children}
        </ContextMenu.CheckboxItem>
      </Match>
      <Match when={props.selectorType === 'radio'}>
        <ContextMenu.RadioItem
          class={props.class}
          value={(props as RadioMenuItemWrapperProps).value}
          disabled={props.disabled}
          onSelect={props.onClick}
          closeOnSelect={props.closeOnSelect}
        >
          {props.children}
        </ContextMenu.RadioItem>
      </Match>
      <Match when={!props.selectorType}>
        <ContextMenu.Item
          class={props.class}
          disabled={props.disabled}
          onSelect={props.onClick}
          closeOnSelect={props.closeOnSelect}
        >
          {props.children}
        </ContextMenu.Item>
      </Match>
    </Switch>
  );
}

type BaseMenuItemProps = {
  text?: string | JSX.Element;
  icon?: Component<JSX.SvgSVGAttributes<SVGSVGElement>> | JSX.Element;
  iconClass?: string;
  onClick?: () => void;
  disabled?: boolean;
  closeOnSelect?: boolean;
  class?: string;
  hotkeyToken?: HotkeyToken;
  shortcut?: string;
};

type CheckboxMenuItemProps = BaseMenuItemProps & {
  selectorType: 'checkbox';
  checked: boolean;
  onChange?: (value: boolean) => void;
  value?: undefined;
};

type RadioMenuItemProps = BaseMenuItemProps & {
  selectorType: 'radio';
  value: string;
  groupValue: string;
  checked?: undefined;
  onChange?: undefined;
};

type GenericMenuItemProps = BaseMenuItemProps & {
  selectorType?: undefined;
  onChange?: undefined;
  checked?: undefined;
  value?: undefined;
};

type MenuItemProps =
  | GenericMenuItemProps
  | CheckboxMenuItemProps
  | RadioMenuItemProps;

export const MENU_ITEM_CLASS = `group menu-row-icon ${MENU_ITEM_DIM} rounded-lg w-full flex items-center gap-2 text-left font-normal cursor-default outline-none data-[highlighted]:bg-ink/5 data-disabled:opacity-50 data-disabled:cursor-not-allowed ${isMobile() ? 'py-2 px-1.5 text-base' : 'p-1.5 px-2 text-sm'}`;

function MenuItemIcon(props: Pick<BaseMenuItemProps, 'icon' | 'iconClass'>) {
  return (
    <Show when={props.icon}>
      {typeof props.icon === 'function' ? (
        <Dynamic
          component={props.icon}
          class={cn(
            'shrink-0',
            isMobile() ? 'size-5' : 'size-4',
            props.iconClass
          )}
        />
      ) : (
        props.icon
      )}
    </Show>
  );
}

/**
 * A context-menu item with consistent styling.
 *
 * Supports three variants:
 * - Regular menu item (with optional icon and chevron)
 * - Checkbox menu item (with checkbox selection)
 * - Radio menu item (with radio button selection)
 */
export function MenuItem(props: MenuItemProps) {
  return (
    <MenuItemWrapper
      class={cn(
        MENU_ITEM_CLASS,
        props.disabled && 'opacity-50 cursor-not-allowed',
        props.class
      )}
      onClick={props.onClick}
      disabled={props.disabled}
      closeOnSelect={props.closeOnSelect}
      selectorType={props.selectorType}
      value={props.value}
      checked={props.checked}
      onChange={props.onChange}
    >
      <Show when={props.selectorType === 'checkbox'}>
        <div
          class={cn(
            'shrink-0 flex items-center justify-center',
            isMobile() ? 'size-5' : 'size-4'
          )}
        >
          <CheckIcon
            class={cn(
              'size-3.5 shrink-0 rounded-sm p-0.5',
              (props as CheckboxMenuItemProps).checked
                ? 'bg-accent text-[white]'
                : 'bg-transparent text-transparent border border-edge'
            )}
          />
        </div>
      </Show>
      <Show when={props.selectorType === 'radio'}>
        <div
          class={cn(
            'flex items-center justify-center shrink-0',
            isMobile() ? 'size-5' : 'size-4'
          )}
        >
          <div
            class={cn(
              'size-3.5 shrink-0 rounded-full',
              (props as RadioMenuItemProps).value ===
                (props as RadioMenuItemProps).groupValue
                ? 'bg-accent text-[white]'
                : 'bg-transparent text-transparent border border-edge'
            )}
          />
        </div>
      </Show>
      <MenuItemIcon icon={props.icon} iconClass={props.iconClass} />
      <Show when={props.text}>
        <div class="flex-1 truncate pr-[2em]">{props.text}</div>
      </Show>
      <Show when={props.hotkeyToken || props.shortcut}>
        <Hotkey
          token={props.hotkeyToken}
          shortcut={props.shortcut}
          class="ml-auto"
          theme="subtle"
          showPlus
        />
      </Show>
    </MenuItemWrapper>
  );
}

/** Context-menu copy action: copies, closes the menu, and shows no check. */
export type CopyMenuItemProps = Omit<GenericMenuItemProps, 'onClick'> & {
  onCopy: () => void | boolean | Promise<void | boolean>;
};

export function CopyMenuItem(props: CopyMenuItemProps) {
  return (
    <MenuItem
      {...props}
      icon={props.icon ?? CopyIcon}
      onClick={() => copyFromMenu(props.onCopy)}
    />
  );
}

export function SubTrigger(props: {
  text: string | JSX.Element;
  icon?: Component<JSX.SvgSVGAttributes<SVGSVGElement>> | JSX.Element;
  iconClass?: string;
  disabled?: boolean;
  ref?: (element: HTMLDivElement) => void;
}) {
  return (
    <ContextMenu.SubTrigger
      class={cn(
        MENU_ITEM_CLASS,
        props.disabled && 'opacity-50 cursor-not-allowed'
      )}
      disabled={props.disabled}
      ref={props.ref}
    >
      <Show when={props.icon}>
        <Show when={typeof props.icon === 'function'}>
          <Dynamic
            component={
              props.icon as Component<JSX.SvgSVGAttributes<SVGSVGElement>>
            }
            class={cn(
              'shrink-0',
              isMobile() ? 'size-5' : 'size-4',
              props.iconClass
            )}
          />
        </Show>
        <Show when={typeof props.icon === 'object'}>
          {props.icon as JSX.Element}
        </Show>
      </Show>
      <div class="flex-1 truncate">{props.text}</div>
      <CaretRight class="size-4 shrink-0" />
    </ContextMenu.SubTrigger>
  );
}

export function MenuGroup(props: { children: JSX.Element; class?: string }) {
  return (
    <ContextMenu.Group class={cn('w-full', props.class)}>
      {props.children}
    </ContextMenu.Group>
  );
}

/**
 * Solid delegates a portal's events to where it sits in the component tree,
 * so an editor portaled out of a trigger would open the trigger's menu and
 * lose its native one.
 */
const ignorePortaledEvents = (
  event: Event & { currentTarget: HTMLElement }
) => {
  if (
    !(event.target instanceof Node) ||
    !event.currentTarget.contains(event.target)
  )
    event.stopPropagation();
};

/** Kobalte's context-menu trigger, ignoring events from portaled content. */
export function ContextMenuTrigger(
  props: ComponentProps<typeof ContextMenu.Trigger>
) {
  const [local, others] = splitProps(props, ['children']);
  // Touch opens the menu with a long press, so the trigger is a long-press
  // element: a row inside it draws no WebKit tap highlight (index.css).
  return (
    <ContextMenu.Trigger data-long-press {...others}>
      <div
        class="contents"
        onContextMenu={ignorePortaledEvents}
        onPointerDown={ignorePortaledEvents}
      >
        {local.children}
      </div>
    </ContextMenu.Trigger>
  );
}

export function MenuSeparator() {
  return (
    <ContextMenu.Separator class="my-1.5 -mx-1.5 w-[calc(100%+0.75rem)] border-t border-edge-divider" />
  );
}

/** Kobalte context-menu roots are uncontrolled; use their native Escape dismissal. */
export function dismissContextMenu() {
  document.dispatchEvent(
    new KeyboardEvent('keydown', {
      key: 'Escape',
      bubbles: true,
      cancelable: true,
    })
  );
}

function MobileConditionalOverlay(
  props: ParentProps<{ mobileFullScreen?: boolean }>
) {
  return (
    <Show when={props.mobileFullScreen && isMobile()} fallback={props.children}>
      <div class="z-modal fixed inset-0 flex justify-center items-center bg-modal-overlay backdrop-blur-sm">
        {props.children}
      </div>
    </Show>
  );
}

/**
 * The rows of a styled menu, which scroll with a bar shown when they overflow.
 * The padding sits inside the scroller so a separator's bleed into it is
 * neither clipped nor scrollable.
 */
function MenuContentList(props: ParentProps<{ flush?: boolean }>) {
  return (
    <MenuScrollArea
      class={cn('flex flex-col items-start', !props.flush && 'p-1.5')}
    >
      {props.children}
    </MenuScrollArea>
  );
}

/**
 * The menu's surface: a flex column whose list scrolls once the menu reaches
 * its height cap, 20rem or the room the popper has when that is less. A
 * caller's `max-h-*` in `class` replaces the cap.
 */
export const MENU_CONTENT_CLASS = `menu-surface flex flex-col justify-start items-start cursor-default select-none max-w-full max-h-[min(20rem,var(--kb-popper-content-available-height,100dvh))] overflow-clip z-modal menu-open-animation`;

type MenuContentProps = ParentProps<{
  /** Merged over the surface's classes: a `max-h-*` here replaces the 20rem cap. */
  class?: string;
  /** Reuse the surface with click-menu dismissal and focus behavior. */
  contentComponent?: typeof ContextMenu.Content;
  submenu?: boolean;
  depth?: ComponentProps<typeof MenuLayer>['depth'];
  onOpenAutoFocus?: (event: Event) => void;
  onCloseAutoFocus?: (event: Event) => void;
  overrideStyling?: boolean;
  /** Drop the padding around the rows, for content that sets its own. */
  flush?: boolean;

  // The following props can be used to create a mobile-friendly full-screen context menu. See Message.tsx for an example.
  mobileFullScreen?: boolean;

  navId?: string;
}>;

export function ContextMenuContent(props: ParentProps<MenuContentProps>) {
  const stack = createMenuStack();
  const setContentRef = (element: HTMLDivElement) => {
    contentRef = element;
    stack.setElement(element);
  };
  let contentRef: HTMLDivElement | undefined;

  const BOTTOM_OFFSET = 48;
  const updatePosition = (
    positioner: HTMLElement | null | undefined,
    navItem: Element | HTMLElement | null | undefined
  ) => {
    if (!positioner) return;

    const positionerHeight = positioner.getBoundingClientRect().height;

    if (positioner.style.minWidth !== 'none') {
      positioner.style.minWidth = '100vw';
      positioner.style.transform = 'none';
      positioner.style.left = '8px';
    }

    if (navItem instanceof HTMLElement) {
      const box = navItem.getBoundingClientRect();

      if (
        box.top + box.height + positionerHeight >
        window.innerHeight - BOTTOM_OFFSET
      ) {
        positioner.style.top = `${box.top - positionerHeight}px`;
      } else {
        positioner.style.top = `${box.top + box.height}px`;
      }
    } else {
      positioner.style.left = '8px';
      positioner.style.display = 'flex';
      positioner.style.flexDirection = 'column';
      positioner.style.justifyContent = 'center';
      positioner.style.minHeight = '100%';
      positioner.style.minWidth = '100vw';
    }
  };

  // This createEffect is a heinous hack to prevent kobalte's default context menu positioning on mobile. Forking / patching Kobalte would be cleaner, but this works for now.
  createEffect(() => {
    const positioner = contentRef?.closest('[data-popper-positioner]');
    if (!positioner || !(positioner instanceof HTMLElement)) return;

    if (!isMobile()) {
      return;
    }

    let observer: MutationObserver | undefined;

    const timeoutId = setTimeout(() => {
      const positioner = contentRef?.closest('[data-popper-positioner]');
      const navItem = document.querySelector(`[data-nav-id="${props.navId}"]`);

      if (positioner instanceof HTMLElement) {
        observer = new MutationObserver(() => {
          updatePosition(positioner, navItem);
        });

        observer.observe(positioner, {
          attributes: true,
          attributeFilter: ['style'],
        });

        updatePosition(positioner, navItem);
      }
    }, 0);

    onCleanup(() => {
      clearTimeout(timeoutId);
      observer?.disconnect();
    });
  });

  createEffect(() => {
    if (!contentRef) return;
    const cleanup = addCtrlJKMenuNavigation(contentRef);
    onCleanup(cleanup);
  });

  const handleOpenAutoFocus = (event: Event) => {
    props.onOpenAutoFocus?.(event);
    if (!event.defaultPrevented && contentRef) {
      highlightFirstMenuItemOnOpen(contentRef);
    }
  };

  return (
    <MenuStackProvider value={stack.context}>
      <MobileConditionalOverlay mobileFullScreen={props.mobileFullScreen}>
        <Show
          when={props.submenu}
          fallback={
            <MenuLayer depth={props.depth}>
              <Dynamic
                component={props.contentComponent ?? ContextMenu.Content}
                class={cn(
                  !props.overrideStyling && MENU_CONTENT_CLASS,
                  'menu-open-animation',
                  props.class,
                  props.mobileFullScreen &&
                    isMobile() &&
                    'flex flex-col justify-center px-4 max-h-[80vh] shrink w-[calc(100vw-1rem)]'
                )}
                onOpenAutoFocus={handleOpenAutoFocus}
                ref={setContentRef}
                onCloseAutoFocus={props.onCloseAutoFocus}
              >
                <Show when={!props.overrideStyling} fallback={props.children}>
                  <MenuContentList flush={props.flush}>
                    {props.children}
                  </MenuContentList>
                </Show>
              </Dynamic>
            </MenuLayer>
          }
        >
          <ContextMenu.Portal mount={stack.parentMount()}>
            <MenuLayer depth={props.depth}>
              <ContextMenu.SubContent
                class={cn(MENU_CONTENT_CLASS, props.class)}
                ref={setContentRef}
              >
                <MenuContentList flush={props.flush}>
                  {props.children}
                </MenuContentList>
              </ContextMenu.SubContent>
            </MenuLayer>
          </ContextMenu.Portal>
        </Show>
      </MobileConditionalOverlay>
    </MenuStackProvider>
  );
}
