import { createEffect, onCleanup } from 'solid-js';

type TextControl = HTMLInputElement | HTMLTextAreaElement;

export type TextFieldWiring = {
  host: HTMLElement;
  /** The native field the component renders. */
  control: () => TextControl | undefined;
  value: () => string | undefined;
  /** Set on the element: like a disabled native field, it submits nothing. */
  disabled: () => boolean;
  setValue: (text: string | undefined) => void;
  setFormValue: (value: string | null) => void;
  onFormReset: (reset: () => void) => void;
  emit: (type: string) => void;
};

/**
 * A text field's part in its form and page: the host's `value` follows each
 * keystroke, `change` leaves the host when the native field commits, the form
 * submits the value, and a reset restores the `value` attribute.
 */
export function wireTextField(wiring: TextFieldWiring) {
  followTextInput(wiring.host, wiring.control, (text) => wiring.setValue(text));
  // The element stops the native `change` on its way up; it sends its own.
  const commit = (event: Event) => {
    if (event.target === wiring.control()) wiring.emit('change');
  };
  wiring.host.addEventListener('change', commit, true);
  onCleanup(() => wiring.host.removeEventListener('change', commit, true));
  createEffect(() =>
    wiring.setFormValue(wiring.disabled() ? null : (wiring.value() ?? ''))
  );
  wiring.onFormReset(() => {
    const initial = wiring.host.getAttribute('value') ?? undefined;
    wiring.setValue(initial);
    // The native field has reset itself to empty, and the value may not
    // have changed for Solid to write it back.
    const field = wiring.control();
    if (field) field.value = initial ?? '';
  });
}

/**
 * Follows the element's native text control as the person types. The host's
 * `value` must be current before the page's own `input` listener on the
 * element runs, and Solid hears `input` only on the document, after it: this
 * listens on the host while the event is still on its way down.
 */
export function followTextInput(
  host: HTMLElement,
  control: () => TextControl | undefined,
  onText: (text: string) => void
) {
  const listener = (event: Event) => {
    const field = control();
    if (field && event.target === field) onText(field.value);
  };
  host.addEventListener('input', listener, true);
  onCleanup(() => host.removeEventListener('input', listener, true));
}

/**
 * Follows the native checkbox or radios a Kobalte control renders. Kobalte
 * stops the person's `change` at the box and, whenever its state changes
 * (by the person, a form reset or a script), sends a synthetic `input` and
 * `change` of its own. The host takes the person's state from their `input`
 * before the page hears it, sends `change` for their `change`, and keeps
 * Kobalte's copies from the page.
 */
export function followToggle(
  host: HTMLElement,
  isControl: (target: EventTarget | null) => target is HTMLInputElement,
  onInput: (control: HTMLInputElement) => void,
  onCommit: () => void
) {
  const input = (event: Event) => {
    if (!isControl(event.target)) return;
    if (event.isTrusted) onInput(event.target);
    else event.stopPropagation();
  };
  const change = (event: Event) => {
    if (isControl(event.target) && event.isTrusted) onCommit();
  };
  host.addEventListener('input', input, true);
  host.addEventListener('change', change, true);
  onCleanup(() => {
    host.removeEventListener('input', input, true);
    host.removeEventListener('change', change, true);
  });
}

/**
 * Whether an event of `type` that `accept`s is still being dispatched: a
 * component's handler for it (Kobalte's, which Solid runs from the document)
 * can tell that event's changes from the person's. A microtask would end too
 * early: one runs between every two listeners of an event the browser sends.
 */
export function dispatching(
  type: string,
  accept: (event: Event) => boolean
): () => boolean {
  let latest: Event | undefined;
  const listener = (event: Event) => {
    if (accept(event)) latest = event;
  };
  document.addEventListener(type, listener, true);
  onCleanup(() => document.removeEventListener(type, listener, true));
  return () => latest !== undefined && latest.eventPhase !== Event.NONE;
}

/**
 * While a form that holds the host resets: Kobalte resets its controls on the
 * form's `reset` event, which must not read as the person changing them.
 */
export function formResetting(host: HTMLElement): () => boolean {
  return dispatching(
    'reset',
    (event) => event.target instanceof Node && event.target.contains(host)
  );
}
