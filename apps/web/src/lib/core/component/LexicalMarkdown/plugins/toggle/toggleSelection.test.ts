import { createEmptyHistoryState, registerHistory } from '@lexical/history';
import {
  $createTableNodeWithDimensions,
  TableCellNode,
  TableNode,
  TableRowNode,
} from '@lexical/table';
import {
  $createDetailsNode,
  $createDetailsSummaryNode,
  DetailsNode,
  DetailsSummaryNode,
} from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createRangeSelection,
  $createTextNode,
  $getRoot,
  $setSelection,
  createEditor,
  type LexicalNode,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import { revealToggleForFind } from './revealToggleForFind';
import {
  $moveHiddenSelectionToTitles,
  $selectionIsAtPageLevel,
} from './toggleSelection';

function createTestEditor() {
  return createEditor({
    nodes: [
      DetailsNode,
      DetailsSummaryNode,
      TableNode,
      TableCellNode,
      TableRowNode,
    ],
    onError: (error) => {
      throw error;
    },
  });
}

function $range(anchor: LexicalNode, focus: LexicalNode) {
  const selection = $createRangeSelection();
  selection.anchor.set(anchor.getKey(), 0, 'text');
  selection.focus.set(focus.getKey(), 1, 'text');
  $setSelection(selection);
  return selection;
}

describe('toggle selection', () => {
  it('allows a page range and refuses ranges across cells or from a cell to the page', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const first = $createTextNode('First');
        const last = $createTextNode('Last');
        const table = $createTableNodeWithDimensions(1, 2, false);
        const row = table.getFirstChildOrThrow<TableRowNode>();
        const [cell1, cell2] = [
          row.getFirstDescendant(),
          row.getLastDescendant(),
        ];
        if (!cell1 || !cell2) throw new Error('Expected table cells');
        const left = $createTextNode('Left');
        const right = $createTextNode('Right');
        cell1.replace($createParagraphNode().append(left));
        cell2.replace($createParagraphNode().append(right));
        $getRoot().append(
          $createParagraphNode().append(first),
          $createParagraphNode().append(last),
          table
        );
        expect($selectionIsAtPageLevel($range(first, last))).toBe(true);
        expect($selectionIsAtPageLevel($range(left, right))).toBe(false);
        expect($selectionIsAtPageLevel($range(left, last))).toBe(false);
      },
      { discrete: true }
    );
  });

  it('moves a restored endpoint to the outermost hidden body’s visible title', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const outside = $createTextNode('Outside');
        const hidden = $createTextNode('Hidden');
        const inner = $createDetailsNode().append(
          $createDetailsSummaryNode(),
          $createParagraphNode().append(hidden)
        );
        const title = $createDetailsSummaryNode().append(
          $createTextNode('Visible title')
        );
        const outer = $createDetailsNode().append(title, inner);
        $getRoot().append(outer, $createParagraphNode().append(outside));
        const selection = $range(hidden, outside);
        expect($moveHiddenSelectionToTitles(selection)).toBe(true);
        expect(selection.anchor.getNode().is(title)).toBe(true);
        expect(selection.focus.getNode().is(outside)).toBe(true);
        expect(outer.isOpen()).toBe(false);
        expect(inner.isOpen()).toBe(false);
      },
      { discrete: true }
    );
  });
});

describe('toggle find reveal', () => {
  it('opens the document node for an editor without adding a Lexical undo entry', () => {
    const editor = createTestEditor();
    const history = createEmptyHistoryState();
    const unregister = registerHistory(editor, history, 0);
    let matchKey = '';
    editor.update(
      () => {
        const text = $createTextNode('Find me');
        matchKey = text.getKey();
        $getRoot().append(
          $createDetailsNode().append(
            $createDetailsSummaryNode(),
            $createParagraphNode().append(text)
          )
        );
      },
      { discrete: true }
    );
    revealToggleForFind(editor, matchKey, true);
    expect(editor.getEditorState().toJSON().root.children[0]).toMatchObject({
      open: true,
    });
    expect(history.undoStack).toHaveLength(0);
    unregister();
  });
});
