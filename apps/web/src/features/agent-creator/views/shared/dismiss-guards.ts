const OPEN_OVERLAY_SELECTOR = [
  '[role="dialog"][data-expanded]',
  '[role="dialog"][data-open]',
  '[role="alertdialog"][data-expanded]',
  '[role="alertdialog"][data-open]',
  '[role="menu"][data-expanded]',
  '[role="listbox"][data-expanded]',
  '[data-corvu-drawer-content][data-open]',
  '[aria-modal="true"]',
  'dialog[open]',
  '[data-teammate-sidebar]:not([data-docked]):not([inert])',
].join(', ');

const OVERLAY_ANCESTOR_SELECTOR = [
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[role="menu"]',
  '[role="listbox"]',
  '[data-corvu-drawer-content]',
  '[aria-modal="true"]',
  'dialog[open]',
  '[data-teammate-sidebar]:not([data-docked]):not([inert])',
].join(', ');

/**
 * Whether a higher-layer overlay (Kobalte dialog/menu/listbox, Corvu drawer or
 * dialog/tour, native `<dialog open>`, or an open narrow-pane teammate sidebar)
 * is open and should handle Escape or pointer interaction before the creator.
 */
export function hasBlockingOverlay(target?: EventTarget | null): boolean {
  if (target instanceof Element && target.closest(OVERLAY_ANCESTOR_SELECTOR)) {
    return true;
  }
  return document.querySelector(OPEN_OVERLAY_SELECTOR) !== null;
}

/** Whether a document-level keydown event should dismiss the creator. */
export function shouldDismissOnEscape(
  event: KeyboardEvent,
  options: { canDismiss: boolean; isActive: boolean }
): boolean {
  if (
    event.key !== 'Escape' ||
    event.defaultPrevented ||
    event.isComposing ||
    event.metaKey ||
    event.ctrlKey ||
    event.altKey ||
    !options.canDismiss ||
    !options.isActive
  ) {
    return false;
  }
  return !hasBlockingOverlay(event.target);
}

export type BackdropClientMetrics = {
  clientLeft: number;
  clientTop: number;
  clientWidth: number;
  clientHeight: number;
  getBoundingClientRect: () => Pick<DOMRectReadOnly, 'left' | 'top'>;
};

/**
 * Whether pointer coordinates fall inside the backdrop's scrollable client area
 * rather than on its vertical or horizontal scrollbars.
 */
export function isInsideBackdropClientArea(
  event: Pick<MouseEvent, 'clientX' | 'clientY'>,
  element: BackdropClientMetrics
): boolean {
  if (element.clientWidth === 0 && element.clientHeight === 0) {
    return true;
  }
  const rect = element.getBoundingClientRect();
  const x = event.clientX - rect.left - element.clientLeft;
  const y = event.clientY - rect.top - element.clientTop;
  if (element.clientWidth > 0 && (x < 0 || x >= element.clientWidth)) {
    return false;
  }
  if (element.clientHeight > 0 && (y < 0 || y >= element.clientHeight)) {
    return false;
  }
  return true;
}
