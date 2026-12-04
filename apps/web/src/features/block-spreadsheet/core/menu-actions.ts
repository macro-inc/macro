import type { CellAction } from '../components/SpreadsheetCellMenu';
import type { HeaderAction } from '../components/SpreadsheetHeaderMenu';

/** Whether the cell menu offers `action`: every one unless its host hides it
 * (a grid embedded where tables and validation don't apply). */
export function cellMenuOffers(
  action: CellAction,
  hidden: readonly CellAction[] = []
): boolean {
  return !hidden.includes(action);
}

/** Whether the row and column menu offers `action`: every one unless its
 * host hides it. */
export function headerMenuOffers(
  action: HeaderAction,
  hidden: readonly HeaderAction[] = []
): boolean {
  return !hidden.includes(action);
}
