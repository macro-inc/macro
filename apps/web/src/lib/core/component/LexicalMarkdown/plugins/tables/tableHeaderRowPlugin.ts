import {
  $isTableCellNode,
  $isTableNode,
  $isTableRowNode,
  $isTableSelection,
  TableCellHeaderStates,
  type TableNode,
} from '@lexical/table';
import { $findMatchingParent } from '@lexical/utils';
import {
  $addUpdateTag,
  $getSelection,
  $isRangeSelection,
  COMMAND_PRIORITY_EDITOR,
  createCommand,
  HISTORY_PUSH_TAG,
  type LexicalEditor,
} from 'lexical';

export const TOGGLE_TABLE_HEADER_ROW_COMMAND = createCommand<void>(
  'TOGGLE_TABLE_HEADER_ROW_COMMAND'
);

/** Toggle the first row in a single undo step, preserving column headers. */
export function $toggleTableHeaderRow(table: TableNode): boolean {
  const firstRow = table.getFirstChild();
  if (!$isTableRowNode(firstRow)) return false;

  const cells = firstRow.getChildren().filter($isTableCellNode);
  if (cells.length === 0) return false;

  const hasHeaderRow = cells.some((cell) =>
    cell.hasHeaderState(TableCellHeaderStates.ROW)
  );
  const headerState = hasHeaderRow
    ? TableCellHeaderStates.NO_STATUS
    : TableCellHeaderStates.ROW;

  $addUpdateTag(HISTORY_PUSH_TAG);
  for (const cell of cells) {
    cell.setHeaderStyles(headerState, TableCellHeaderStates.ROW);
  }
  return true;
}

export function tableHeaderRowPlugin() {
  return (editor: LexicalEditor) =>
    editor.registerCommand(
      TOGGLE_TABLE_HEADER_ROW_COMMAND,
      () => {
        const selection = $getSelection();
        if (!$isRangeSelection(selection) && !$isTableSelection(selection)) {
          return false;
        }

        const table = $findMatchingParent(
          selection.anchor.getNode(),
          $isTableNode
        );
        return table ? $toggleTableHeaderRow(table) : false;
      },
      COMMAND_PRIORITY_EDITOR
    );
}
