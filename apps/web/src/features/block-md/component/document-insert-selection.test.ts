import {
  $createListItemNode,
  $createListNode,
  ListItemNode,
  ListNode,
} from '@lexical/list';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $setSelection,
  createEditor,
} from 'lexical';
import { expect, it } from 'vitest';
import { $selectDocumentInsertTarget } from './document-insert-selection';

it('keeps the current caret when applying a block style', () => {
  const editor = createEditor();
  editor.update(
    () => {
      const text = $createTextNode('Introduction');
      $getRoot().append(
        $createParagraphNode().append(text),
        $createParagraphNode().append($createTextNode('Conclusion'))
      );
      text.select(5, 5);

      $selectDocumentInsertTarget(true);

      const selection = $getSelection();
      expect($isRangeSelection(selection) && selection.anchor.getNode()).toBe(
        text
      );
      expect($isRangeSelection(selection) && selection.anchor.offset).toBe(5);
      expect($getRoot().getChildrenSize()).toBe(2);
    },
    { discrete: true }
  );
});

it('appends a top-level insertion target after a list when there is no caret', () => {
  const editor = createEditor({ nodes: [ListNode, ListItemNode] });
  editor.update(
    () => {
      const root = $getRoot();
      const list = $createListNode('bullet').append(
        $createListItemNode().append($createTextNode('Existing item'))
      );
      root.append(list);
      $setSelection(null);

      $selectDocumentInsertTarget(true);

      const selection = $getSelection();
      expect(root.getChildren().map((node) => node.getType())).toEqual([
        'list',
        'paragraph',
      ]);
      expect(list.getTextContent()).toBe('Existing item');
      expect($isRangeSelection(selection) && selection.anchor.getNode()).toBe(
        root.getLastChild()
      );
    },
    { discrete: true }
  );
});

it('reuses a trailing empty paragraph when there is no caret', () => {
  const editor = createEditor();
  editor.update(
    () => {
      const blank = $createParagraphNode();
      $getRoot().append(
        $createParagraphNode().append($createTextNode('Existing text')),
        blank
      );
      $setSelection(null);

      $selectDocumentInsertTarget(true);

      const selection = $getSelection();
      expect($getRoot().getChildrenSize()).toBe(2);
      expect($isRangeSelection(selection) && selection.anchor.getNode()).toBe(
        blank
      );
    },
    { discrete: true }
  );
});

it('places a picker caret after the last block without adding a paragraph', () => {
  const editor = createEditor({ nodes: [ListNode, ListItemNode] });
  editor.update(
    () => {
      const root = $getRoot();
      root.append(
        $createListNode('bullet').append(
          $createListItemNode().append($createTextNode('Existing item'))
        )
      );
      $setSelection(null);

      $selectDocumentInsertTarget(false);

      const selection = $getSelection();
      expect(root.getChildrenSize()).toBe(1);
      expect($isRangeSelection(selection) && selection.anchor.getNode()).toBe(
        root
      );
      expect($isRangeSelection(selection) && selection.anchor.offset).toBe(1);
    },
    { discrete: true }
  );
});
