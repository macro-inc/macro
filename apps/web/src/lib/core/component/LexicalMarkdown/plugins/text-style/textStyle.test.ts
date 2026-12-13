import { $createListItemNode, $createListNode } from '@lexical/list';
import { $createHeadingNode } from '@lexical/rich-text';
import { SupportedNodeTypes } from '@macro-inc/lexical-core/node-list';
import {
  $createParagraphNode,
  $createRangeSelection,
  $createTextNode,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isRangeSelection,
  $setSelection,
  createEditor,
  FORMAT_TEXT_COMMAND,
  type LexicalEditor,
  type RangeSelection,
  type TextNode,
} from 'lexical';
import { describe, expect, test } from 'vitest';
import {
  $clearFormatting,
  $getSelectionAlignment,
  $getSelectionTextStyle,
  $setAlignment,
  $setHighlight,
  $setTextColor,
} from './textStyle';
import { textStylePlugin } from './textStylePlugin';

function createTestEditor(): LexicalEditor {
  const editor = createEditor({
    namespace: 'text-style-test',
    nodes: [...SupportedNodeTypes],
    onError: (error) => {
      throw error;
    },
  });
  const root = document.createElement('div');
  root.contentEditable = 'true';
  document.body.appendChild(root);
  editor.setRootElement(root);
  return editor;
}

function update(editor: LexicalEditor, fn: () => void) {
  editor.update(fn, { discrete: true });
}

/** Selects `node` from `start` to `end`. */
function $select(node: TextNode, start: number, end: number): RangeSelection {
  const selection = $createRangeSelection();
  selection.anchor.set(node.getKey(), start, 'text');
  selection.focus.set(node.getKey(), end, 'text');
  $setSelection(selection);
  return selection;
}

function $rangeSelection(): RangeSelection {
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) throw new Error('no range selection');
  return selection;
}

/** One paragraph holding "hello world", with "hello" selected. */
function $seedParagraph(): TextNode {
  const text = $createTextNode('hello world');
  $getRoot().clear().append($createParagraphNode().append(text));
  $select(text, 0, 5);
  return text;
}

function $allTextNodes(): TextNode[] {
  return $getRoot().getAllTextNodes();
}

describe('text color and highlight', () => {
  test('colors only the selected text and reads it back', () => {
    const editor = createTestEditor();
    update(editor, () => {
      $seedParagraph();
      $setTextColor($rangeSelection(), 'red');
    });
    editor.read(() => {
      const [colored, plain] = $allTextNodes();
      expect(colored.getTextContent()).toBe('hello');
      expect(plain.getStyle()).toBe('');
      expect($getSelectionTextStyle($rangeSelection()).color).toBe('red');
    });
  });

  test('reports mixed colors across differently colored text', () => {
    const editor = createTestEditor();
    update(editor, () => {
      $seedParagraph();
      $setTextColor($rangeSelection(), 'blue');
      const [, rest] = $allTextNodes();
      $select(rest, 0, rest.getTextContentSize());
      $setTextColor($rangeSelection(), 'green');
      const [first] = $allTextNodes();
      const selection = $createRangeSelection();
      selection.anchor.set(first.getKey(), 0, 'text');
      selection.focus.set(rest.getKey(), rest.getTextContentSize(), 'text');
      $setSelection(selection);
    });
    editor.read(() => {
      expect($getSelectionTextStyle($rangeSelection()).color).toBe('mixed');
    });
  });

  test('ignores a neighbor the selection only touches at its edge', () => {
    const editor = createTestEditor();
    update(editor, () => {
      $seedParagraph();
      $setTextColor($rangeSelection(), 'purple');
      // From the end of "hello" into " world": "hello" is not selected.
      const [first, rest] = $allTextNodes();
      const selection = $createRangeSelection();
      selection.anchor.set(first.getKey(), 5, 'text');
      selection.focus.set(rest.getKey(), 3, 'text');
      $setSelection(selection);
    });
    editor.read(() => {
      expect($getSelectionTextStyle($rangeSelection()).color).toBeNull();
    });
  });

  test('a highlight sets the format and its color; null removes both', () => {
    const editor = createTestEditor();
    update(editor, () => {
      $seedParagraph();
      $setHighlight($rangeSelection(), 'blue');
    });
    editor.read(() => {
      const [highlighted] = $allTextNodes();
      expect(highlighted.hasFormat('highlight')).toBe(true);
      expect($getSelectionTextStyle($rangeSelection()).highlight).toBe('blue');
    });
    update(editor, () => {
      $setHighlight($rangeSelection(), null);
    });
    editor.read(() => {
      const [first] = $allTextNodes();
      expect(first.hasFormat('highlight')).toBe(false);
      expect(first.getStyle()).toBe('');
    });
  });

  test('yellow is the plain highlight format with no stored color', () => {
    const editor = createTestEditor();
    update(editor, () => {
      $seedParagraph();
      $setHighlight($rangeSelection(), 'yellow');
    });
    editor.read(() => {
      const [highlighted] = $allTextNodes();
      expect(highlighted.hasFormat('highlight')).toBe(true);
      expect(highlighted.getStyle()).toBe('');
      expect($getSelectionTextStyle($rangeSelection()).highlight).toBe(
        'yellow'
      );
    });
  });
});

describe('clear formatting', () => {
  test('removes marks and colors but keeps the text', () => {
    const editor = createTestEditor();
    update(editor, () => {
      $seedParagraph();
      const selection = $rangeSelection();
      selection.formatText('bold');
      $setTextColor($rangeSelection(), 'red');
      $setHighlight($rangeSelection(), 'green');
      $clearFormatting($rangeSelection());
    });
    editor.read(() => {
      const nodes = $allTextNodes();
      expect(nodes.map((node) => node.getTextContent()).join('')).toBe(
        'hello world'
      );
      for (const node of nodes) {
        expect(node.getFormat()).toBe(0);
        expect(node.getStyle()).toBe('');
      }
    });
  });
});

describe('alignment', () => {
  test('aligns top-level paragraphs and headings, not list items', () => {
    const editor = createTestEditor();
    update(editor, () => {
      const heading = $createHeadingNode('h2').append($createTextNode('Title'));
      const paragraph = $createParagraphNode().append($createTextNode('Body'));
      const list = $createListNode('bullet').append(
        $createListItemNode().append($createTextNode('Item'))
      );
      $getRoot().clear().append(heading, paragraph, list);
      const selection = $createRangeSelection();
      const [first, , last] = $allTextNodes();
      selection.anchor.set(first.getKey(), 0, 'text');
      selection.focus.set(last.getKey(), 4, 'text');
      $setSelection(selection);
      expect($setAlignment(selection, 'center')).toBe(true);
    });
    editor.read(() => {
      const [heading, paragraph, list] = $getRoot().getChildren();
      if (
        !$isElementNode(heading) ||
        !$isElementNode(paragraph) ||
        !$isElementNode(list)
      ) {
        throw new Error('expected element nodes');
      }
      expect(heading.getFormatType()).toBe('center');
      expect(paragraph.getFormatType()).toBe('center');
      expect(list.getFormatType()).toBe('');
      expect($getSelectionAlignment($rangeSelection())).toBe('center');
    });
  });

  test('left clears the stored format and reports no change when already left', () => {
    const editor = createTestEditor();
    update(editor, () => {
      $seedParagraph();
      expect($setAlignment($rangeSelection(), 'left')).toBe(false);
      $setAlignment($rangeSelection(), 'right');
      expect($setAlignment($rangeSelection(), 'left')).toBe(true);
    });
    editor.read(() => {
      const [paragraph] = $getRoot().getChildren();
      if (!$isElementNode(paragraph)) throw new Error('expected a paragraph');
      expect(paragraph.getFormatType()).toBe('');
    });
  });

  test('is null when the selection touches no paragraph or heading', () => {
    const editor = createTestEditor();
    update(editor, () => {
      const text = $createTextNode('Item');
      $getRoot()
        .clear()
        .append(
          $createListNode('bullet').append($createListItemNode().append(text))
        );
      $select(text, 0, 4);
    });
    editor.read(() => {
      expect($getSelectionAlignment($rangeSelection())).toBeNull();
    });
  });
});

describe('textStylePlugin', () => {
  test('the plain highlight toggle applies the last color, then removes any', () => {
    const editor = createTestEditor();
    const cleanup = textStylePlugin({
      lastHighlight: () => 'pink',
      setLastHighlight: () => {},
    })(editor);
    update(editor, () => {
      $seedParagraph();
    });
    editor.dispatchCommand(FORMAT_TEXT_COMMAND, 'highlight');
    editor.read(() => {
      expect($getSelectionTextStyle($rangeSelection()).highlight).toBe('pink');
    });
    editor.dispatchCommand(FORMAT_TEXT_COMMAND, 'highlight');
    editor.read(() => {
      const [first] = $allTextNodes();
      expect(first.hasFormat('highlight')).toBe(false);
      expect(first.getStyle()).toBe('');
    });
    cleanup();
  });
});
