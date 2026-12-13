import { $createLinkNode } from '@lexical/link';
import { $isListNode } from '@lexical/list';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
  type Transformer,
} from '@lexical/markdown';
import { $createHeadingNode, $isQuoteNode } from '@lexical/rich-text';
import { $createTableNodeWithDimensions } from '@lexical/table';
import {
  $createParagraphNode,
  $createRangeSelection,
  $createTextNode,
  $getRoot,
  $isParagraphNode,
  createEditor,
  type ElementNode,
  type LexicalEditor,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import { RegisteredNodesByType, SupportedNodeTypes } from '../node-list';
import {
  $createCalloutNode,
  $exitCalloutOnEnter,
  $isCalloutNode,
  $liftOutOfCallouts,
  $normalizeCalloutChildren,
  $unwrapCalloutOnBackspace,
  $wrapInCallout,
  type CalloutNode,
} from '../nodes/CalloutNode';
import {
  ALL_TRANSFORMERS,
  EXTERNAL_TRANSFORMERS,
  INTERNAL_TRANSFORMERS,
} from '../transformers';

function createTestEditor(nodes = [...SupportedNodeTypes]): LexicalEditor {
  return createEditor({
    nodes,
    onError: (error) => {
      throw error;
    },
  });
}

function editorTransformers(
  editor: LexicalEditor,
  transformers: Transformer[]
): Transformer[] {
  return transformers.filter(
    (transformer) =>
      !('dependencies' in transformer) ||
      transformer.dependencies.every((node) => editor.hasNode(node))
  );
}

function importMarkdown(
  markdown: string,
  transformers: Transformer[] = ALL_TRANSFORMERS,
  editor = createTestEditor()
) {
  const usable = editorTransformers(editor, transformers);
  editor.update(() => $convertFromMarkdownString(markdown, usable), {
    discrete: true,
  });
  return { editor, transformers: usable };
}

function exportMarkdown(editor: LexicalEditor, transformers: Transformer[]) {
  let markdown = '';
  editor.read(() => {
    markdown = $convertToMarkdownString(transformers);
  });
  return markdown;
}

function firstCallout(editor: LexicalEditor): CalloutNode {
  let callout: CalloutNode | null = null;
  editor.read(() => {
    const first = $getRoot().getFirstChild();
    if ($isCalloutNode(first)) callout = first;
  });
  if (!callout) throw new Error('expected a callout first');
  return callout;
}

describe('callout markdown', () => {
  it.each([
    ['NOTE', 'info'],
    ['TIP', 'success'],
    ['WARNING', 'warning'],
    ['IMPORTANT', 'info'],
    ['CAUTION', 'warning'],
  ])('imports a [!%s] alert as a %s callout', (alert, tone) => {
    const { editor } = importMarkdown(`> [!${alert}]\n> Body text`);
    editor.read(() => {
      const callout = firstCallout(editor);
      expect(callout.getTone()).toBe(tone);
      expect(callout.getTextContent()).toBe('Body text');
    });
  });

  it.each([
    ['internal', INTERNAL_TRANSFORMERS],
    ['external', EXTERNAL_TRANSFORMERS],
    ['all', ALL_TRANSFORMERS],
  ])('round-trips paragraphs, lists and inline marks (%s)', (_, set) => {
    const source = [
      '> [!WARNING]',
      '> First **bold** line',
      '>',
      '> - one',
      '> - two',
      '',
      'After',
    ].join('\n');
    const { editor, transformers } = importMarkdown(source, set);
    editor.read(() => {
      const callout = firstCallout(editor);
      expect(callout.getTone()).toBe('warning');
      const [paragraph, list] = callout.getChildren();
      expect($isParagraphNode(paragraph)).toBe(true);
      expect($isListNode(list)).toBe(true);
      expect($isParagraphNode(callout.getNextSibling())).toBe(true);
    });
    expect(exportMarkdown(editor, transformers)).toBe(source);
  });

  it('exports each tone as its GitHub alert', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        for (const tone of ['info', 'warning', 'success'] as const) {
          $getRoot().append(
            $createCalloutNode(tone).append(
              $createParagraphNode().append($createTextNode(tone))
            )
          );
        }
      },
      { discrete: true }
    );
    expect(
      exportMarkdown(editor, editorTransformers(editor, EXTERNAL_TRANSFORMERS))
    ).toBe(
      [
        '> [!NOTE]\n> info',
        '> [!WARNING]\n> warning',
        '> [!TIP]\n> success',
      ].join('\n\n')
    );
  });

  it('exports from a bare editor state read', () => {
    const { editor, transformers } = importMarkdown('> [!TIP]\n> Body');
    const markdown = editor
      .getEditorState()
      .read(() => $convertToMarkdownString(transformers));
    expect(markdown).toBe('> [!TIP]\n> Body');
  });

  it('keeps a plain quote a quote', () => {
    const { editor } = importMarkdown('> just a quote');
    editor.read(() => {
      expect($isQuoteNode($getRoot().getFirstChild())).toBe(true);
    });
  });

  it('reads an alert as a quote where callouts are not registered', () => {
    const { editor } = importMarkdown(
      '> [!NOTE]\n> Body',
      ALL_TRANSFORMERS,
      createTestEditor(RegisteredNodesByType.chat)
    );
    editor.read(() => {
      expect($isQuoteNode($getRoot().getFirstChild())).toBe(true);
      expect($getRoot().getTextContent()).toContain('Body');
    });
  });

  it('does not nest callouts', () => {
    const { editor } = importMarkdown('> [!NOTE]\n> > [!TIP]\n> > inner');
    editor.read(() => {
      const nested = $getRoot()
        .getChildren()
        .filter($isCalloutNode)
        .flatMap((callout) => callout.getChildren().filter($isCalloutNode));
      expect(nested).toHaveLength(0);
      expect($getRoot().getTextContent()).toContain('inner');
    });
  });

  it('keeps empty paragraphs through internal Markdown', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const line = (text: string) =>
          $createParagraphNode().append($createTextNode(text));
        $getRoot().append(
          $createCalloutNode().append(
            $createParagraphNode(),
            line('first'),
            $createParagraphNode(),
            line('second'),
            $createParagraphNode()
          )
        );
      },
      { discrete: true }
    );
    const transformers = editorTransformers(editor, INTERNAL_TRANSFORMERS);
    const { editor: reopened } = importMarkdown(
      exportMarkdown(editor, transformers),
      INTERNAL_TRANSFORMERS
    );
    reopened.read(() => {
      expect(
        firstCallout(reopened)
          .getChildren()
          .map((child) => child.getTextContent())
      ).toEqual(['', 'first', '', 'second', '']);
    });
  });

  it('keeps a heading in the alert as a paragraph', () => {
    const { editor } = importMarkdown(
      '> [!NOTE]\n> before\n>\n> ## Title\n>\n> after'
    );
    editor.read(() => {
      expect($getRoot().getChildren().filter($isCalloutNode)).toHaveLength(1);
      const callout = firstCallout(editor);
      expect(callout.getChildren().every($isParagraphNode)).toBe(true);
      expect(callout.getTextContent()).toBe('before\n\nTitle\n\nafter');
    });
  });

  it('reads an alert holding code as a quote', () => {
    const { editor } = importMarkdown('> [!NOTE]\n> ```js\n> x()\n> ```');
    editor.read(() => {
      expect($getRoot().getChildren().some($isCalloutNode)).toBe(false);
      expect($isQuoteNode($getRoot().getFirstChild())).toBe(true);
      expect($getRoot().getTextContent()).toContain('x()');
    });
  });

  it('leaves an indented alert to the list item above it', () => {
    const { editor } = importMarkdown('1. item\n   > [!NOTE]\n   > body');
    editor.read(() => {
      expect($getRoot().getChildren().some($isCalloutNode)).toBe(false);
      expect($getRoot().getChildren().filter($isListNode)).toHaveLength(1);
    });
  });

  it('imports an empty alert with an empty paragraph', () => {
    const { editor } = importMarkdown('> [!TIP]');
    editor.read(() => {
      const callout = firstCallout(editor);
      expect(callout.getChildrenSize()).toBe(1);
      expect($isParagraphNode(callout.getFirstChild())).toBe(true);
    });
  });
});

describe('callout node', () => {
  it('restores its tone through updateFromJSON', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const callout = $createCalloutNode('info').append(
          $createParagraphNode()
        );
        $getRoot().append(callout);
        callout.updateFromJSON({ ...callout.exportJSON(), tone: 'success' });
        expect(callout.getTone()).toBe('success');
      },
      { discrete: true }
    );
  });

  it('round-trips through JSON', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        $getRoot().append(
          $createCalloutNode('warning').append(
            $createParagraphNode().append($createTextNode('x'))
          )
        );
      },
      { discrete: true }
    );
    const json = JSON.stringify(editor.getEditorState().toJSON());
    const copy = createTestEditor();
    copy.setEditorState(copy.parseEditorState(json));
    copy.read(() => {
      expect(firstCallout(copy).getTone()).toBe('warning');
    });
  });

  it('moves disallowed blocks out in order, splitting the callout', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const callout = $createCalloutNode('success').append(
          $createParagraphNode().append($createTextNode('a')),
          $createTableNodeWithDimensions(1, 1, false),
          $createParagraphNode().append($createTextNode('b'))
        );
        $getRoot().append(callout);
        $normalizeCalloutChildren(callout);
        const [first, table, second] = $getRoot().getChildren();
        expect($isCalloutNode(first)).toBe(true);
        expect(first.getTextContent()).toBe('a');
        expect(table.getType()).toBe('table');
        expect($isCalloutNode(second)).toBe(true);
        expect((second as CalloutNode).getTone()).toBe('success');
        expect(second.getTextContent()).toBe('b');
      },
      { discrete: true }
    );
  });

  it('unwraps into its blocks on backspace at the start', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const first = $createParagraphNode().append($createTextNode('a'));
        const second = $createParagraphNode().append($createTextNode('b'));
        const callout = $createCalloutNode().append(first, second);
        $getRoot().append(callout);
        const selection = $createRangeSelection();
        selection.anchor.set(first.getKey(), 0, 'element');
        selection.focus.set(first.getKey(), 0, 'element');
        expect(callout.collapseAtStart(selection)).toBe(true);
        const children = $getRoot().getChildren();
        expect(children.some($isCalloutNode)).toBe(false);
        expect(children.map((child) => child.getTextContent())).toEqual([
          'a',
          'b',
        ]);
      },
      { discrete: true }
    );
  });

  it('unwraps on backspace at its start, after another block', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const text = $createTextNode('inside');
        const first = $createParagraphNode().append(text);
        $getRoot().append(
          $createParagraphNode().append($createTextNode('before')),
          $createCalloutNode().append(first)
        );
        const selection = $createRangeSelection();
        selection.anchor.set(text.getKey(), 1, 'text');
        selection.focus.set(text.getKey(), 1, 'text');
        expect($unwrapCalloutOnBackspace(selection)).toBe(false);
        selection.anchor.set(text.getKey(), 0, 'text');
        selection.focus.set(text.getKey(), 0, 'text');
        expect($unwrapCalloutOnBackspace(selection)).toBe(true);
        expect(
          $getRoot()
            .getChildren()
            .map((child) => child.getTextContent())
        ).toEqual(['before', 'inside']);
        expect($getRoot().getChildren().some($isCalloutNode)).toBe(false);
      },
      { discrete: true }
    );
  });

  it('unwraps on backspace at the start of a link', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const text = $createTextNode('linked');
        $getRoot().append(
          $createParagraphNode().append($createTextNode('before')),
          $createCalloutNode().append(
            $createParagraphNode().append(
              $createLinkNode('https://example.com').append(text)
            )
          )
        );
        const selection = $createRangeSelection();
        selection.anchor.set(text.getKey(), 0, 'text');
        selection.focus.set(text.getKey(), 0, 'text');
        expect($unwrapCalloutOnBackspace(selection)).toBe(true);
        expect(
          $getRoot()
            .getChildren()
            .map((child) => child.getTextContent())
        ).toEqual(['before', 'linked']);
      },
      { discrete: true }
    );
  });

  it('wraps across a callout, keeping the order', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const [a, b, c] = ['a', 'b', 'c'].map((text) =>
          $createParagraphNode().append($createTextNode(text))
        );
        const middle = $createCalloutNode('warning').append(b);
        $getRoot().append(a, middle, c);
        const callout = $wrapInCallout([a, middle, c]);
        expect($getRoot().getChildren()).toEqual([callout]);
        expect(
          callout?.getChildren().map((child) => child.getTextContent())
        ).toEqual(['a', 'b', 'c']);
      },
      { discrete: true }
    );
  });

  it('does not wrap blocks in a table cell', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const table = $createTableNodeWithDimensions(1, 2, false);
        $getRoot().append(table);
        const row = table.getFirstChildOrThrow<ElementNode>();
        const blocks = row.getChildren<ElementNode>().map((cell) => {
          const paragraph = $createParagraphNode().append(
            $createTextNode('cell')
          );
          cell.clear();
          cell.append(paragraph);
          return paragraph;
        });
        expect($wrapInCallout(blocks)).toBeNull();
        expect(table.getTextContent()).toContain('cell');
        expect(
          blocks.every((block) => !$isCalloutNode(block.getParent()))
        ).toBe(true);
      },
      { discrete: true }
    );
  });

  it('exits on enter in an empty last paragraph', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const filled = $createParagraphNode().append($createTextNode('x'));
        const empty = $createParagraphNode();
        const callout = $createCalloutNode().append(filled, empty);
        $getRoot().append(callout);
        const selection = $createRangeSelection();
        selection.anchor.set(empty.getKey(), 0, 'element');
        selection.focus.set(empty.getKey(), 0, 'element');
        expect($exitCalloutOnEnter(selection)).toBe(true);
        expect(callout.getChildrenSize()).toBe(1);
        expect(callout.getNextSibling()?.is(empty)).toBe(true);
      },
      { discrete: true }
    );
  });

  it('stays inside on enter in its only empty paragraph', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const empty = $createParagraphNode();
        $getRoot().append($createCalloutNode().append(empty));
        const selection = $createRangeSelection();
        selection.anchor.set(empty.getKey(), 0, 'element');
        selection.focus.set(empty.getKey(), 0, 'element');
        expect($exitCalloutOnEnter(selection)).toBe(false);
      },
      { discrete: true }
    );
  });

  it('wraps blocks into one callout, turning headings into paragraphs', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const heading = $createHeadingNode('h2').append($createTextNode('a'));
        const paragraph = $createParagraphNode().append($createTextNode('b'));
        $getRoot().append(heading, paragraph);
        const callout = $wrapInCallout([heading, paragraph], 'warning');
        expect(callout?.getTone()).toBe('warning');
        expect($getRoot().getChildren()).toHaveLength(1);
        expect(callout?.getChildren().every($isParagraphNode)).toBe(true);
        expect(callout?.getTextContent()).toBe('a\n\nb');
      },
      { discrete: true }
    );
  });

  it('lifts selected blocks out, keeping the rest in callouts', () => {
    const editor = createTestEditor();
    editor.update(
      () => {
        const [a, b, c] = ['a', 'b', 'c'].map((text) =>
          $createParagraphNode().append($createTextNode(text))
        );
        $getRoot().append($createCalloutNode('success').append(a, b, c));
        $liftOutOfCallouts([b]);
        const children = $getRoot().getChildren();
        expect(children.map((child) => child.getType())).toEqual([
          'callout',
          'paragraph',
          'callout',
        ]);
        expect(children.map((child) => child.getTextContent())).toEqual([
          'a',
          'b',
          'c',
        ]);
      },
      { discrete: true }
    );
  });
});
