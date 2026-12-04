import { TOKENS } from '@core/hotkey/tokens';
import type { HotkeyCommand } from '@core/hotkey/types';

type MenuRow =
  | { kind: 'command'; data: Pick<HotkeyCommand, 'hotkeyToken'> }
  | { kind: string };

/**
 * Whether a Command K row gives the keyboard to the place it opens, which can
 * be a split other than the one the menu was opened from: a search and Go to
 * Search take it in the Search they run in. The menu then closes without
 * focusing again what had focus before it opened.
 */
export function destinationTakesKeyboard(row: MenuRow): boolean {
  if (row.kind === 'search') return true;
  if (row.kind !== 'command' || !('data' in row)) return false;
  return row.data.hotkeyToken === TOKENS.sidebar.goTo.search;
}
