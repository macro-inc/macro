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
