import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { createFocusManager } from '@kobalte/utils';
import { type Accessor, createEffect, onCleanup, untrack } from 'solid-js';
import { isFocusable, tabbable } from 'tabbable';

type HoverCardKeyboardOptions = {
  /** The focusable element the card hangs off. */
  trigger: Accessor<HTMLElement | undefined>;
  /**
   * An element around the trigger that takes no focus itself, holding the
   * card's hotkey scope. A focused element with a scope of its own stands for
   * its pane, whose Tab and number keys then switch the pane's tabs
   * (`useViewTabHotkeys`) instead of moving on from the trigger.
   */
  scope: Accessor<HTMLElement | undefined>;
  /** The card's content element, once it has opened. */
  content: Accessor<HTMLElement | undefined>;
  open: Accessor<boolean>;
  close: () => void;
};

/** Where Tab goes after the trigger, leaving out the card itself. */
export function focusAfterTrigger(trigger: HTMLElement, content: HTMLElement) {
  const root =
    trigger.closest<HTMLElement>('[role="dialog"]') ??
    trigger.ownerDocument.body;
  return createFocusManager(() => root).focusNext({
    from: trigger,
    tabbable: true,
    accept: (node) => !content.contains(node) && !node.closest('[inert]'),
  });
}

/**
 * Lets the keyboard reach the controls of a hover card its trigger opens on
 * focus. The card is portaled, so the page's tab order passes it by: Tab on
 * the trigger moves into the open card, Shift+Tab from its first control
 * comes back, and Tab past its last goes on to what follows the trigger.
 * Escape, on the trigger or in the card, closes the card with the keyboard on
 * the trigger; on the trigger it is the card's before any hotkey around it.
 *
 * The card's owner calls `returnFocusOnClose` before it marks the card
 * closed, however it closes (the pointer leaving, a scroll, another card
 * opening): focused while the card still reads open, the trigger doesn't
 * open it again.
 */
export function createHoverCardKeyboard(options: HoverCardKeyboardOptions) {
  const [attachScope, scopeId] = useHotkeyDOMScope('hover-card-trigger');

  createEffect(() => {
    const scope = options.scope();
    if (scope) attachScope(scope);
  });

  const cardControls = () => {
    const content = options.content();
    return options.open() && content?.isConnected ? tabbable(content) : [];
  };

  registerHotkey({
    scopeId,
    hotkey: 'tab',
    description: 'Move into the open card',
    hide: true,
    condition: options.open,
    keyDownHandler: () => {
      const first = cardControls()[0];
      if (!first) return false;
      first.focus();
      return true;
    },
  });

  registerHotkey({
    scopeId,
    hotkey: 'escape',
    description: 'Close the card, keep the trigger',
    hide: true,
    condition: options.open,
    keyDownHandler: () => {
      options.close();
      return true;
    },
  });

  // Untracked: the card's own open effect calls it, and must not rerun as
  // the content mounts.
  const returnFocusOnClose = () =>
    untrack(() => {
      const content = options.content();
      if (!content?.contains(document.activeElement)) return;
      options.trigger()?.focus({ preventScroll: true });
    });

  const returnToTrigger = () => {
    options.trigger()?.focus();
    options.close();
  };

  const onContentKeyDown = (event: KeyboardEvent) => {
    if (event.defaultPrevented) return;
    if (event.key === 'Escape') {
      // Kobalte's own Escape would also dismiss a dialog the card sits in.
      event.preventDefault();
      returnToTrigger();
      return;
    }
    if (event.key !== 'Tab') return;
    const content = options.content();
    const trigger = options.trigger();
    if (!content || !trigger) return;
    const controls = tabbable(content);
    if (event.shiftKey && event.target === controls[0]) {
      event.preventDefault();
      trigger.focus();
      return;
    }
    if (!event.shiftKey && event.target === controls.at(-1)) {
      event.preventDefault();
      if (!focusAfterTrigger(trigger, content)) trigger.focus();
      options.close();
    }
  };

  // The control the keyboard is on in the card, and its place among them.
  let focusedControl: HTMLElement | undefined;
  let focusedIndex = 0;

  const onContentFocusIn = (event: FocusEvent) => {
    const content = options.content();
    if (!content || !(event.target instanceof HTMLElement)) return;
    focusedControl = event.target;
    focusedIndex = Math.max(0, tabbable(content).indexOf(event.target));
  };

  // A control can go away under the keyboard (Ask to join becomes
  // "Requested") or turn disabled while it works, which leaves the keyboard
  // nowhere: give it the control now in its place, or the trigger. A disabled
  // control can stay the active element until the next frame (Safari,
  // Firefox), and nothing calls this again when it then loses focus.
  const keepKeyboardInCard = () => {
    const content = options.content();
    if (!content || !focusedControl) return;
    const active = document.activeElement;
    if (active && active !== document.body && active !== focusedControl) return;
    if (focusedControl.isConnected && isFocusable(focusedControl)) return;
    const controls = tabbable(content);
    focusedControl = undefined;
    (
      controls[Math.min(focusedIndex, controls.length - 1)] ?? options.trigger()
    )?.focus();
  };

  createEffect(() => {
    const content = options.content();
    if (!content) return;
    const observer = new MutationObserver(keepKeyboardInCard);
    observer.observe(content, {
      subtree: true,
      childList: true,
      attributeFilter: ['disabled'],
    });
    content.addEventListener('keydown', onContentKeyDown);
    content.addEventListener('focusin', onContentFocusIn);
    onCleanup(() => {
      observer.disconnect();
      content.removeEventListener('keydown', onContentKeyDown);
      content.removeEventListener('focusin', onContentFocusIn);
      focusedControl = undefined;
    });
  });

  return { returnFocusOnClose };
}
