import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { isPlatform } from '@core/util/platform';
import { isIOS } from '@solid-primitives/platform';
import { type Accessor, onCleanup } from 'solid-js';

const STAND_IN_ATTRIBUTE = 'data-focus-stand-in';

/**
 * Whether focus is on `triggerFocusInput`'s stand-in, holding the phone
 * keyboard for an input still mounting. Overlays opening meanwhile leave focus
 * there rather than taking it and dropping the keyboard.
 */
export function focusStandInActive() {
  return document.activeElement?.hasAttribute(STAND_IN_ATTRIBUTE) ?? false;
}

type FocusInputOptions = {
  getTarget: () => HTMLElement | null | undefined;
  positionNear?: HTMLElement;
};

/**
 * Hands letters typed into the stand-in on to an empty text field, which
 * would otherwise lose them when the stand-in goes.
 */
function carryTypedText(standIn: HTMLInputElement, field: HTMLElement) {
  const text = standIn.value;
  if (!text) return;
  const textField =
    field instanceof HTMLTextAreaElement ||
    (field instanceof HTMLInputElement &&
      (field.type === 'text' || field.type === 'search'));
  if (!textField || field.value) return;
  field.value = text;
  field.setSelectionRange(text.length, text.length);
  field.dispatchEvent(new Event('input', { bubbles: true }));
}

declare module 'solid-js' {
  namespace JSX {
    interface Directives {
      focusInput: FocusInputOptions;
    }
  }
}

/**
 * Focuses a target input immediately or waits for it to appear via
 * MutationObserver. Call this synchronously within a click handler so the iOS
 * virtual keyboard opens within the user gesture.
 *
 * The `getTarget` callback need not return an element at call time — if the
 * element is absent or hidden a MutationObserver will focus it once it appears.
 */
export function triggerFocusInput(
  getTarget: () => HTMLElement | null | undefined,
  anchor?: HTMLElement,
  options: {
    /** Give the target what was typed while it mounted. */
    carryTypedText?: boolean;
  } = {}
) {
  const target = getTarget();
  if (target && isVisible(target)) {
    target.focus();
    return;
  }

  let observer: MutationObserver | undefined;
  let timeoutId: ReturnType<typeof setTimeout> | undefined;
  let focusTimeoutId: ReturnType<typeof setTimeout> | undefined;
  let tempEl: HTMLInputElement | undefined;

  function cleanup() {
    if (timeoutId !== undefined) clearTimeout(timeoutId);
    if (focusTimeoutId !== undefined) clearTimeout(focusTimeoutId);
    if (tempEl && document.body.contains(tempEl))
      document.body.removeChild(tempEl);
    observer?.disconnect();
    window.removeEventListener('beforeunload', cleanup);
  }

  function handleAppearance(el: HTMLElement) {
    // Stop watching before the timer: list mounting can deliver more mutations
    // before focus transfers, and each focus forces synchronous WebKit layout.
    observer?.disconnect();
    // A stand-in that lost focus (to a later opening's) has stale text.
    const carryFrom =
      options.carryTypedText && document.activeElement === tempEl
        ? tempEl
        : undefined;
    focusTimeoutId = setTimeout(() => {
      el.focus();
      if (carryFrom) carryTypedText(carryFrom, el);
      cleanup();
    }, 0);
  }

  if ((isTouchDevice() && isIOS) || isPlatform('ios')) {
    // iOS only: focus a hidden temporary input synchronously within the
    // click gesture so the virtual keyboard opens, then transfer focus to
    // the real target once it appears in the DOM.
    tempEl = document.createElement('input');
    tempEl.setAttribute(STAND_IN_ATTRIBUTE, '');
    // Kobalte's focus trap leaves top-layer elements alone. Without this, a
    // menu still open during the tap (a sidebar folder's long-press menu)
    // pulls focus straight back, and the keyboard never opens.
    tempEl.setAttribute('data-kb-top-layer', '');
    // Use fixed positioning (viewport-relative) so focusing the temp element
    // doesn't cause the page to scroll.
    const anchorRect = anchor?.getBoundingClientRect();
    tempEl.style.position = 'fixed';
    tempEl.style.top = `${(anchorRect?.top ?? 0) + 7}px`;
    tempEl.style.left = `${anchorRect?.left ?? 0}px`;
    tempEl.style.height = '0';
    tempEl.style.opacity = '0';
    tempEl.style.fontSize = '16px';
    document.body.appendChild(tempEl);
    tempEl.focus();
  }

  observer = new MutationObserver(() => {
    const current = getTarget();
    if (current && isVisible(current)) handleAppearance(current);
  });
  observer.observe(document.body, { childList: true, subtree: true });

  timeoutId = setTimeout(cleanup, 5000);
  window.addEventListener('beforeunload', cleanup, { once: true });
}

/**
 * Focuses the next element matching `selector` to mount, through
 * `triggerFocusInput`, so call it synchronously in the tap that opens it.
 * Matches already on the page are skipped: a closing sheet's field lingers
 * through its exit animation, and an open composer shares the new one's id.
 * `touchOnly` leaves desktop focus to the opened view. Does nothing while
 * another stand-in already holds the keyboard.
 */
export function triggerFocusNewElement(
  selector: string,
  options: { touchOnly?: boolean } = {}
) {
  if ((options.touchOnly && !isTouchDevice()) || focusStandInActive()) return;
  const matches = () => document.querySelectorAll<HTMLElement>(selector);
  const present = new Set(matches());
  triggerFocusInput(() => Array.from(matches()).find((el) => !present.has(el)));
}

/**
 * Directive: focuses a target input when the host element is clicked.
 *
 * Pass a callback to the target element — it need not exist in the DOM at click
 * time. If the element is already visible, it is focused immediately. Otherwise
 * a MutationObserver waits for it to appear and focuses it once visible.
 *
 * The reason for this function to exist is that on iOS we have to perform a
 * disgusting workaround to accomplish this behavior. The virtual keyboard is
 * only allowed to appear synchronously, in response to user interaction. So,
 * if the target input does not currently exist, we have to create a temporary
 * input to focus immediately, then transfer focus to the real target once it
 * appears in the DOM.
 */
export function focusInput(
  el: HTMLElement,
  options: Accessor<FocusInputOptions>
) {
  const { getTarget, positionNear } = options();
  const anchor = positionNear ?? el;

  const handleClick = () => {
    triggerFocusInput(getTarget, anchor);
  };

  el.addEventListener('click', handleClick);
  onCleanup(() => el.removeEventListener('click', handleClick));
}

function isVisible(el: HTMLElement): boolean {
  // offsetParent is null for hidden elements, but also for position:fixed elements
  // and their descendants — fall back to bounding rect in that case.
  if (el.offsetParent !== null) return true;
  const rect = el.getBoundingClientRect();
  return rect.width > 0 || rect.height > 0;
}
