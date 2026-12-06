import { $isTableCellNode } from '@lexical/table';
import { $findMatchingParent, mergeRegister } from '@lexical/utils';
import { $getSelection, $isRangeSelection, type LexicalEditor } from 'lexical';

const FOCUSED_CELL_CLASS = 'md-table-cell-focused';

export function $getSelectedTableCell() {
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) return null;

  const cell = $findMatchingParent(
    selection.anchor.getNode(),
    $isTableCellNode
  );
  if (!cell || selection.isCollapsed()) return cell;

  const endCell = $findMatchingParent(
    selection.focus.getNode(),
    $isTableCellNode
  );
  return cell.is(endCell) ? cell : null;
}

export function tableFocusedCellPlugin() {
  return (editor: LexicalEditor) => {
    let focusedCell: HTMLElement | null = null;

    const setFocusedCell = (cell: HTMLElement | null) => {
      if (cell === focusedCell) return;
      focusedCell?.classList.remove(FOCUSED_CELL_CLASS);
      focusedCell = cell;
      focusedCell?.classList.add(FOCUSED_CELL_CLASS);
    };

    const syncFocusedCell = () => {
      const root = editor.getRootElement();
      if (!root || root.ownerDocument.activeElement !== root) {
        setFocusedCell(null);
        return;
      }

      const key = editor
        .getEditorState()
        .read(() => $getSelectedTableCell()?.getKey());
      setFocusedCell(key ? editor.getElementByKey(key) : null);
    };

    const clearFocusedCell = () => setFocusedCell(null);

    return mergeRegister(
      editor.registerUpdateListener(syncFocusedCell),
      editor.registerRootListener((root) => {
        if (!root) return;
        root.addEventListener('focus', syncFocusedCell);
        root.addEventListener('blur', clearFocusedCell);
        syncFocusedCell();

        return () => {
          root.removeEventListener('focus', syncFocusedCell);
          root.removeEventListener('blur', clearFocusedCell);
          clearFocusedCell();
        };
      })
    );
  };
}
