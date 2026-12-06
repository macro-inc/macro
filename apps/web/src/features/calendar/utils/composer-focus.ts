import { tabbable } from 'tabbable';

/** Focuses the control after `from` in its composer form, where Tab would go. */
export function focusNextComposerControl(from: HTMLElement): boolean {
  const form = from.closest('form');
  if (!form) return false;
  const controls = tabbable(form);
  const index = controls.indexOf(from);
  const next = index < 0 ? undefined : controls[index + 1];
  if (!next) return false;
  next.focus();
  return true;
}

/** Focuses the first control inside `region`. */
export function focusFirstControl(region: HTMLElement) {
  tabbable(region)[0]?.focus();
}
