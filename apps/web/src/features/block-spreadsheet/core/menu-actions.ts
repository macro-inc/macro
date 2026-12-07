/**
 * Whether a grid menu offers `action`: every one unless its host hides it
 * (a grid embedded where tables, validation or sorting don't apply).
 */
export function menuOffers<Action extends string>(
  action: Action,
  hidden: readonly Action[] = []
): boolean {
  return !hidden.includes(action);
}
