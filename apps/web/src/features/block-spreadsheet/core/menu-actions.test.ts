import { describe, expect, it } from 'vitest';
import { menuOffers } from './menu-actions';

// The cell menu's actions, as SpreadsheetCellMenu lists them.
const CELL_ACTIONS = [
  'cut',
  'copy',
  'paste',
  'paste-values',
  'clear-values',
  'clear-formatting',
  'fill-down',
  'fill-right',
  'dropdown',
  'insert-checkbox',
  'remove-checkbox',
  'table',
  'comment',
] as const;

describe('grid menu actions', () => {
  it('offers every action by default, as the spreadsheet shows them', () => {
    expect(CELL_ACTIONS.filter((action) => menuOffers(action))).toEqual(
      CELL_ACTIONS
    );
  });

  it('leaves out the actions a host hides', () => {
    const hidden: (typeof CELL_ACTIONS)[number][] = ['dropdown', 'table'];
    expect(
      CELL_ACTIONS.filter((action) => !menuOffers(action, hidden))
    ).toEqual(hidden);
  });
});
