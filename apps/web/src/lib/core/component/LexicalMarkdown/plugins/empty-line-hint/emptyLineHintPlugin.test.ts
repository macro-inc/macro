import { $createHeadingNode, HeadingNode } from '@lexical/rich-text';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
  type ElementNode,
  type LexicalEditor,
  SKIP_SCROLL_INTO_VIEW_TAG,
} from 'lexical';
import { afterEach, expect, it } from 'vitest';
import {
  EMPTY_LINE_HINT_ATTRIBUTE,
  emptyLineHintPlugin,
} from './emptyLineHintPlugin';

const cleanups: (() => void)[] = [];
afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
});

/** A focused editor holding a line of text and an empty line with the caret. */
function editorWithEmptyLine(line: 'paragraph' | 'h2') {
  const editor = createEditor({
    nodes: [HeadingNode],
    onError: (e) => {
      throw e;
    },
  });
  const root = document.createElement('div');
  root.contentEditable = 'true';
  root.tabIndex = 0;
  document.body.append(root);
  editor.setRootElement(root);
  const dispose = emptyLineHintPlugin()(editor);
  cleanups.push(() => {
    dispose();
    editor.setRootElement(null);
    root.remove();
  });
  editor.update(
    () => {
      const empty =
        line === 'paragraph'
          ? $createParagraphNode()
          : $createHeadingNode('h2');
      $getRoot().append(
        $createParagraphNode().append($createTextNode('Goals')),
        empty
      );
      empty.selectStart();
    },
    { discrete: true }
  );
  root.focus();
  return { editor, root, dispose };
}

const hints = (root: HTMLElement) =>
  [...root.querySelectorAll(`[${EMPTY_LINE_HINT_ATTRIBUTE}]`)].map((el) => [
    el.tagName,
    el.getAttribute(EMPTY_LINE_HINT_ATTRIBUTE),
  ]);

function type(editor: LexicalEditor, text: string) {
  editor.update(
    () => {
      const last = $getRoot().getLastChildOrThrow<ElementNode>();
      last.append($createTextNode(text));
      last.selectEnd();
    },
    // jsdom can't measure the caret to scroll it into view.
    { discrete: true, tag: SKIP_SCROLL_INTO_VIEW_TAG }
  );
}

it('hints the focused empty paragraph until it gets text', () => {
  const { editor, root } = editorWithEmptyLine('paragraph');
  expect(hints(root)).toEqual([['P', 'Press / for commands, @ to mention']]);

  type(editor, '/');
  expect(hints(root)).toEqual([]);
});

it('names an empty heading by its level, until the plugin is removed', () => {
  const { root, dispose } = editorWithEmptyLine('h2');
  expect(hints(root)).toEqual([['H2', 'Heading 2']]);

  dispose();
  expect(hints(root)).toEqual([]);
});

it('hides the hint while the editor is blurred or read-only', () => {
  const { editor, root } = editorWithEmptyLine('paragraph');
  const elsewhere = document.createElement('input');
  document.body.append(elsewhere);
  cleanups.push(() => elsewhere.remove());

  elsewhere.focus();
  expect(hints(root)).toEqual([]);

  root.focus();
  expect(hints(root)).toHaveLength(1);
  editor.setEditable(false);
  expect(hints(root)).toEqual([]);

  // Focus leaving a read-only editor still counts once it is editable again.
  elsewhere.focus();
  editor.setEditable(true);
  expect(hints(root)).toEqual([]);
});

it('leaves a blank document to its own placeholder', () => {
  const { editor, root } = editorWithEmptyLine('paragraph');
  editor.update(
    () => {
      $getRoot().getFirstChildOrThrow().remove();
    },
    { discrete: true }
  );
  expect(hints(root)).toEqual([]);
});
