import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { createFocusManager } from '@kobalte/utils';
import { type Accessor, createEffect, onCleanup } from 'solid-js';
import { tabbable } from 'tabbable';

type HoverCardKeyboardOptions = {
  /** The focusable element the card hangs off. */
  trigger: Accessor<HTMLElement | undefined>;
  /** The card's content element, once it has opened. */
  content: Accessor<HTMLElement | undefined>;
  open: Accessor<boolean>;
  close: () => void;
};

/** Where Tab goes after the trigger, leaving out the card itself. */
function focusAfterTrigger(trigger: HTMLElement, content: HTMLElement) {
  const root =
    trigger.closest<HTMLElement>('[role="dialog"]') ??
    trigger.ownerDocument.body;
  return createFocusManager(() => root).focusNext({
    from: trigger,
    tabbable: true,
    accept: (node) => !content.contains(node),
  });
}

/**
 * Lets the keyboard reach the controls of a hover card its trigger opens on
 * focus. The card is portaled, so the page's tab order passes it by: Tab on
 * the trigger moves into the open card, Shift+Tab from its first control
 * comes back, and Tab past its last goes on to what follows the trigger.
 * Escape, on the trigger or in the card, closes the card with the keyboard on
 * the trigger; on the trigger it is the card's before any hotkey around it.
 */
export function createHoverCardKeyboard(options: HoverCardKeyboardOptions) {
  const [attachScope, scopeId] = useHotkeyDOMScope('hover-card-trigger');

  createEffect(() => {
    const trigger = options.trigger();
    if (trigger) attachScope(trigger);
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

  const returnToTrigger = () => {
    // Focused while the card is still open, the trigger doesn't open it again.
    options.trigger()?.focus();
    options.close();
  };

  const onContentKeyDown = (event: KeyboardEvent) => {
    if (event.defaultPrevented) return;
    if (event.key === 'Escape') {
      // Kobalte's own Escape would close the card with nothing focused.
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

  createEffect(() => {
    const content = options.content();
    if (!content) return;
    content.addEventListener('keydown', onContentKeyDown);
    onCleanup(() => content.removeEventListener('keydown', onContentKeyDown));
  });
}
