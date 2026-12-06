/**
 * Whether focus is still free for `within` to take: nothing has it, or it is
 * already inside `within`. Work that finishes later (a save, a load) checks
 * this before moving focus, so it never pulls the person out of a field they
 * moved to meanwhile.
 */
export function isFocusUnclaimed(within: Element | null | undefined): boolean {
  const active = document.activeElement;
  if (!active || active === document.body) return true;
  return !!within?.contains(active);
}
