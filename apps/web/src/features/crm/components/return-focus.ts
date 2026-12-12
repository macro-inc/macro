/**
 * Once a dialog has closed, focuses the first of `targets` still on the
 * page and enabled: the button that opened it, then what took its place.
 */
export function returnFocusTo(
  ...targets: (() => HTMLElement | null | undefined)[]
) {
  return (event: Event) => {
    event.preventDefault();
    // After the dialog's own focus restore, which runs once this returns.
    queueMicrotask(() => {
      targets
        .map((target) => target())
        .find(
          (element) => element?.isConnected && !element.matches(':disabled')
        )
        ?.focus({ preventScroll: true });
    });
  };
}

/**
 * What a dialog should give focus back to, from what had focus as it opened:
 * a menu item leaves with its menu, so its menu's trigger stands in for it.
 */
export function dialogOpener(
  active: Element | null | undefined
): HTMLElement | undefined {
  if (!(active instanceof HTMLElement) || active === document.body) return;
  const trigger = active
    .closest('[role="menu"]')
    ?.getAttribute('aria-labelledby');
  if (!trigger) return active;
  return document.getElementById(trigger) ?? undefined;
}
