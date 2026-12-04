import { describe, expect, it } from 'vitest';
import type { CellAction } from '../components/SpreadsheetCellMenu';
import type { HeaderAction } from '../components/SpreadsheetHeaderMenu';
import { cellMenuOffers, headerMenuOffers } from './menu-actions';

const ACTIONS: CellAction[] = [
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
];

describe('cell menu actions', () => {
  it('offers every action by default, as the spreadsheet shows them', () => {
    expect(ACTIONS.filter((action) => cellMenuOffers(action))).toEqual(ACTIONS);
  });

  it('leaves out the actions a host hides', () => {
    const hidden: CellAction[] = ['dropdown', 'table'];
    expect(ACTIONS.filter((action) => !cellMenuOffers(action, hidden))).toEqual(
      hidden
    );
  });
});

describe('row and column menu actions', () => {
  it('offers every action by default and leaves out hidden ones', () => {
    const actions: HeaderAction[] = ['insert-before', 'resize', 'sort-asc'];
    expect(actions.filter((action) => headerMenuOffers(action))).toEqual(
      actions
    );
    expect(
      actions.filter((action) => headerMenuOffers(action, ['resize']))
    ).toEqual(['insert-before', 'sort-asc']);
  });
});
