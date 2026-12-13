import { $createTableSelection } from '@lexical/table';
import {
  $createRangeSelection,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $setSelection,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import { $getSelectedTableCell } from './tableFocusedCellPlugin';
import {
  $getCell,
  $getTable,
  buildTable,
  createTableTestEditor,
  placeCaret,
  textGrid,
} from './tableTestUtils';

describe('focused table cell selection', () => {
  it('resolves a caret and an in-cell text range to their shared cell', async () => {
    const editor = createTableTestEditor();
    try {
      await buildTable(
        editor,
        textGrid([
          ['Heading', 'Owner'],
          ['Value', 'Name'],
        ])
      );
      const cellKey = editor.read(() => $getCell(1, 1).getKey());

      await placeCaret(editor, 'Name');
      expect(editor.read(() => $getSelectedTableCell()?.getKey())).toBe(
        cellKey
      );

      editor.update(() => $getCell(1, 1).getAllTextNodes()[0].select(1, 3), {
        discrete: true,
      });
      expect(editor.read(() => $getSelectedTableCell()?.getKey())).toBe(
        cellKey
      );
    } finally {
      editor.update(() => $getRoot().clear(), { discrete: true });
      const root = editor.getRootElement();
      editor.setRootElement(null);
      root?.remove();
    }
  });

  it('resolves neither a cross-cell text range nor a table selection', async () => {
    const editor = createTableTestEditor();
    try {
      await buildTable(
        editor,
        textGrid([
          ['Heading', 'Owner'],
          ['Value', 'Name'],
        ])
      );
      editor.update(
        () => {
          const selection = $createRangeSelection();
          selection.anchor.set(
            $getCell(0, 0).getAllTextNodes()[0].getKey(),
            1,
            'text'
          );
          selection.focus.set(
            $getCell(1, 1).getAllTextNodes()[0].getKey(),
            2,
            'text'
          );
          $setSelection(selection);
        },
        { discrete: true }
      );
      expect(editor.read(() => $isRangeSelection($getSelection()))).toBe(true);
      expect(editor.read($getSelectedTableCell)).toBeNull();

      editor.update(
        () => {
          const selection = $createTableSelection();
          selection.set(
            $getTable().getKey(),
            $getCell(0, 0).getKey(),
            $getCell(1, 1).getKey()
          );
          $setSelection(selection);
        },
        { discrete: true }
      );
      expect(editor.read($getSelectedTableCell)).toBeNull();
    } finally {
      editor.update(() => $getRoot().clear(), { discrete: true });
      const root = editor.getRootElement();
      editor.setRootElement(null);
      root?.remove();
    }
  });
});
