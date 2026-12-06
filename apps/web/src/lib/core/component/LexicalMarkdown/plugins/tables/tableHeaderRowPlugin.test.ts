import { createEmptyHistoryState, registerHistory } from '@lexical/history';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
} from '@lexical/markdown';
import { TableCellHeaderStates } from '@lexical/table';
import { INTERNAL_TRANSFORMERS } from '@macro-inc/lexical-core';
import { SupportedNodeTypes } from '@macro-inc/lexical-core/node-list';
import { createEditor, REDO_COMMAND, UNDO_COMMAND } from 'lexical';
import { describe, expect, it } from 'vitest';
import {
  $toggleTableHeaderRow,
  TOGGLE_TABLE_HEADER_ROW_COMMAND,
  tableHeaderRowPlugin,
} from './tableHeaderRowPlugin';
import {
  $getCell,
  $getTable,
  buildTable,
  placeCaret,
  textGrid,
} from './tableTestUtils';

describe('table header row', () => {
  it('toggles only the row flag on the first row and undoes the whole toggle at once', async () => {
    const editor = createEditor({ nodes: SupportedNodeTypes });
    const unregisterHistory = registerHistory(
      editor,
      createEmptyHistoryState(),
      300
    );
    const unregisterToggle = tableHeaderRowPlugin()(editor);
    try {
      await buildTable(
        editor,
        textGrid([
          ['A', 'B'],
          ['C', 'D'],
        ])
      );
      editor.update(
        () => {
          $getCell(0, 0).setHeaderStyles(TableCellHeaderStates.COLUMN);
          $getCell(1, 0).setHeaderStyles(TableCellHeaderStates.COLUMN);
          $toggleTableHeaderRow($getTable());
        },
        { discrete: true }
      );
      await placeCaret(editor, 'D');
      const before = editor.getEditorState().toJSON();

      expect(
        editor.dispatchCommand(TOGGLE_TABLE_HEADER_ROW_COMMAND, undefined)
      ).toBe(true);
      const withoutHeaderRow = editor.read(() => [
        $getCell(0, 0).getHeaderStyles(),
        $getCell(0, 1).getHeaderStyles(),
        $getCell(1, 0).getHeaderStyles(),
        $getCell(1, 1).getHeaderStyles(),
      ]);
      expect(withoutHeaderRow).toEqual([
        TableCellHeaderStates.COLUMN,
        TableCellHeaderStates.NO_STATUS,
        TableCellHeaderStates.COLUMN,
        TableCellHeaderStates.NO_STATUS,
      ]);
      const after = editor.getEditorState().toJSON();

      editor.dispatchCommand(UNDO_COMMAND, undefined);
      expect(editor.read(() => editor.getEditorState().toJSON())).toEqual(
        before
      );
      editor.dispatchCommand(REDO_COMMAND, undefined);
      expect(editor.read(() => editor.getEditorState().toJSON())).toEqual(
        after
      );
      editor.dispatchCommand(TOGGLE_TABLE_HEADER_ROW_COMMAND, undefined);
      expect(editor.read(() => editor.getEditorState().toJSON())).toEqual(
        before
      );
    } finally {
      unregisterToggle();
      unregisterHistory();
    }
  });

  it.each([
    ['without a header row', ''],
    ['with a header row', ' header="row"'],
  ])('round-trips stored Markdown %s', (_label, headerAttribute) => {
    const editor = createEditor({ nodes: SupportedNodeTypes });
    const stored = `<m-table><m-table-row><m-table-cell${headerAttribute}>Heading</m-table-cell></m-table-row><m-table-row><m-table-cell>Value</m-table-cell></m-table-row></m-table>`;
    editor.update(
      () => $convertFromMarkdownString(stored, INTERNAL_TRANSFORMERS),
      { discrete: true }
    );
    expect(editor.read(() => $getCell(0, 0).getHeaderStyles())).toBe(
      headerAttribute
        ? TableCellHeaderStates.ROW
        : TableCellHeaderStates.NO_STATUS
    );
    expect(
      editor.read(() => $convertToMarkdownString(INTERNAL_TRANSFORMERS))
    ).toBe(stored);
  });
});
