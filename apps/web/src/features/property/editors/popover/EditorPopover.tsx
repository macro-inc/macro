import { useIsInsideHoverCard } from '@core/component/HoverCard';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { isEditableInput } from '@core/util/isEditableInput';
import { cn, Dropdown } from '@ui';
import type { DropdownContentProps } from '@ui/components/Dropdown';
import { type JSX, onCleanup, onMount, useContext } from 'solid-js';
import { PropertyRootContext } from '../../core/context';

type EditorPopoverProps = {
  children: JSX.Element;
  class?: string;
  depth?: DropdownContentProps['depth'];
  /** Mount inside the nearest portal scope when hosted in a modal. */
  portalScope?: 'local';
  /** Where the popover mounts in place of the page body. */
  mount?: HTMLElement;
  /** Receives the positioned menu element for sibling surfaces anchored to it. */
  contentRef?: (element: HTMLElement) => void;
  /** A portaled child surface that also belongs to this editor. */
  additionalContentRef?: () => HTMLElement | undefined;
  /**
   * Called before closing on Escape. Return `true` when a nested popup handled
   * Escape so this popover stays open.
   */
  onEscape?: () => boolean;
  /**
   * Optional `tabIndex` override for the menu wrapper element (e.g. `-1` when
   * inner controls own the Tab cycle). Omitted by default to keep Kobalte's
   * standard menu wrapper tabIndex.
   */
  contentTabIndex?: number;
  /**
   * Called on ESC or outside-interaction. Default: <Property.Root>'s closeEditor.
   * Override to save-on-close, or to host the popover outside a Property.Root.
   */
  onClose?: () => void;
  /**
   * Kobalte dropdowns do not swallow the click event that closes the drop down.
   * Which is an incorrect behavior in soup for us. If true, make the drop down
   * behave more like a modal. IE. first click outside is fully inert. Default
   * is true.
   */
  withClickBlock?: boolean;
};

/**
 * Floating shell for popover-style editors (date / select / entity). The
 * surrounding <Property.Root> (or any <Dropdown>) hosts a Kobalte DropdownMenu — this component
 * just renders the Content. Kobalte handles ESC, click-outside, focus
 * trap, and focus return; on touch it leaves focus where it was. `onClose` is
 * invoked on dismissal so consumers can save-on-close.
 */
export function EditorPopover(props: EditorPopoverProps) {
  const ctx = useContext(PropertyRootContext);
  const isInsideHoverCard = useIsInsideHoverCard();

  const close = () => {
    if (props.onClose) props.onClose();
    else ctx?.closeEditor();
  };

  const handleEscapeKeyDown = (event: KeyboardEvent) => {
    event.preventDefault();
    event.stopPropagation();
    if (props.onEscape?.()) return;
    close();
  };

  const handleEscapeCapture = (event: KeyboardEvent) => {
    if (event.key !== 'Escape') return;
    // Escape belongs to the IME, not this or an enclosing menu.
    if (event.isComposing || event.keyCode === 229) {
      event.stopImmediatePropagation();
      return;
    }

    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
    if (props.onEscape?.()) return;
    close();
  };

  onMount(() => {
    window.addEventListener('keydown', handleEscapeCapture, { capture: true });
  });

  onCleanup(() => {
    window.removeEventListener('keydown', handleEscapeCapture, {
      capture: true,
    });
  });

  const handleInteractOutside = (
    event: CustomEvent<{ originalEvent: Event }>
  ) => {
    const target = event.detail.originalEvent.target;
    if (
      target instanceof Node &&
      props.additionalContentRef?.()?.contains(target)
    ) {
      event.preventDefault();
      return;
    }
    if (props.withClickBlock === false) {
      close();
      return;
    }
    // Swallow the next global click. Or reset on next pointer down.
    const swallow = (clickEvent: PointerEvent) => {
      clickEvent.stopPropagation();
      clickEvent.preventDefault();
    };
    window.addEventListener('click', swallow, {
      capture: true,
      once: true,
    });
    window.addEventListener(
      'pointerdown',
      () => {
        window.removeEventListener('click', swallow, {
          capture: true,
        });
      },
      { capture: true, once: true }
    );
    close();
  };

  // On touch the popover leaves focus where it was, so a phone keyboard
  // raised by the field behind it (a composer's title) stays up: opening
  // doesn't focus the menu, and taps outside its own fields don't move focus.
  const keepFocusOnOpen = (event: Event) => {
    if (isTouchDevice()) event.preventDefault();
  };
  // Kobalte's menu list also focuses the menu itself once it mounts, with no
  // option to opt out.
  const keepFocusOnMount = (content: HTMLElement) => {
    if (!isTouchDevice()) return;
    const focus = content.focus.bind(content);
    content.focus = (options) => {
      if (!isEditableInput(document.activeElement)) focus(options);
    };
  };
  const keepFocusOnTap = (event: PointerEvent | MouseEvent) => {
    if (isTouchDevice() && !isEditableInput(event.target as Element))
      event.preventDefault();
  };

  const contentTabIndexProps = () =>
    props.contentTabIndex !== undefined
      ? { tabIndex: props.contentTabIndex }
      : {};

  return (
    // Virtual anchors normally use the body portal. Modal hosts opt into
    // their own portal scope to keep focus and outside interactions local.
    <Dropdown.Content
      portalScope={props.portalScope}
      mount={props.mount}
      {...contentTabIndexProps()}
      class={cn(
        'max-h-[min(24rem,var(--kb-popper-content-available-height,24rem))] overflow-hidden flex flex-col w-full max-w-70 p-0 text-sm',
        isInsideHoverCard && 'z-nested-action-menu!',
        props.class
      )}
      onInteractOutside={handleInteractOutside}
      onEscapeKeyDown={handleEscapeKeyDown}
      ref={(element: HTMLElement) => {
        keepFocusOnMount(element);
        props.contentRef?.(element);
      }}
      onOpenAutoFocus={keepFocusOnOpen}
      onPointerDown={keepFocusOnTap}
      onMouseDown={keepFocusOnTap}
      depth={props.depth}
    >
      <Dropdown.Group
        class="p-0 gap-0 flex-1 min-h-0"
        onClick={(e: PointerEvent) => e.stopPropagation()}
      >
        {props.children}
      </Dropdown.Group>
    </Dropdown.Content>
  );
}
