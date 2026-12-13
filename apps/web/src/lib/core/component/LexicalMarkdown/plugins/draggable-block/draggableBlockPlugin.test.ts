import { $createCodeNode, CodeNode } from '@lexical/code';
import { createEmptyHistoryState, registerHistory } from '@lexical/history';
import {
  $createListItemNode,
  $createListNode,
  ListItemNode,
  ListNode,
  registerList,
} from '@lexical/list';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
} from '@lexical/markdown';
import {
  $createHeadingNode,
  $createQuoteNode,
  $isHeadingNode,
  HeadingNode,
  QuoteNode,
} from '@lexical/rich-text';
import {
  $createCalloutNode,
  $createCommentNode,
  $createDatabaseQueryNode,
  $createDetailsNode,
  $createDetailsSummaryNode,
  $createDocumentMentionNode,
  $createImageNode,
  $getId,
  $isDatabaseQueryNode,
  $isImageNode,
  $setId,
  CalloutNode,
  CommentNode,
  clearDecorators,
  DatabaseQueryNode,
  DetailsNode,
  DetailsSummaryNode,
  DocumentMentionNode,
  ImageNode,
  nodeIdPlugin,
  setDecorator,
} from '@macro-inc/lexical-core';
import { I_DATABASE_QUERY_BLOCK } from '@macro-inc/lexical-core/transformers/databaseQuery';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $isElementNode,
  createEditor,
  DecoratorNode,
  HISTORY_PUSH_TAG,
  type LexicalNode,
  ParagraphNode,
  REDO_COMMAND,
  UNDO_COMMAND,
} from 'lexical';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { nodeTransformPlugin } from '../node-transform/nodeTransformPlugin';
import {
  $deleteMenuBlocks,
  $duplicateMenuBlocks,
  $getBlockMenuKeys,
  $getMenuBlocks,
  $getMenuBlockTransform,
  $getWholeBlockTextRange,
  $isTextMenuBlock,
  $transformMenuBlocks,
} from './blockMenuActions';
import {
  createDraggableBlockStore,
  draggableBlockPlugin,
} from './draggableBlockPlugin';

const RECT = { left: 100, right: 500, top: 100, bottom: 400 };

function mountEditor(host: HTMLElement) {
  const root = document.createElement('div');
  root.contentEditable = 'true';
  host.appendChild(root);
  document.body.appendChild(host);

  const editor = createEditor({ onError: (error) => Promise.reject(error) });
  editor.setRootElement(root);
  editor.update(
    () => {
      $getRoot().append($createParagraphNode().append($createTextNode('a')));
    },
    { discrete: true }
  );

  // jsdom has no layout: computed margins are empty unless set, and the root
  // and its paragraph share one rect.
  root.querySelector('p')?.style.setProperty('margin', '0px');
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue(
    DOMRect.fromRect({
      x: RECT.left,
      y: RECT.top,
      width: RECT.right - RECT.left,
      height: RECT.bottom - RECT.top,
    })
  );

  const [state, setState] = createDraggableBlockStore();
  const cleanup = draggableBlockPlugin({ setState })(editor);
  return { state, cleanup, root };
}

function hoverInsideEditor(target: HTMLElement) {
  target.dispatchEvent(
    new MouseEvent('mousemove', { bubbles: true, clientX: 200, clientY: 200 })
  );
  vi.runAllTimers();
}

describe('draggableBlockPlugin', () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    document.body.innerHTML = '';
  });

  it('shows the handle for the block under the cursor', () => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame'] });
    const { state, cleanup } = mountEditor(document.createElement('div'));

    hoverInsideEditor(document.body);

    expect(state.hoveredElement?.tagName).toBe('P');
    cleanup();
  });

  it('ignores an editor inside an inert layer covered by visible content', () => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame'] });
    const parked = document.createElement('div');
    parked.setAttribute('inert', '');
    const { state, cleanup } = mountEditor(parked);

    hoverInsideEditor(document.body);

    expect(state.hoveredElement).toBeNull();
    cleanup();
  });
});

describe('block menu edits', () => {
  it('rejects a block range after a new paragraph is inserted between its endpoints', () => {
    const editor = createEditor();
    editor.update(
      () => {
        const first = $createParagraphNode().append($createTextNode('First'));
        const last = $createParagraphNode().append($createTextNode('Last'));
        $getRoot().append(first, last);
      },
      { discrete: true }
    );
    const selected = editor.read(() => $getRoot().getChildrenKeys());
    expect(editor.read(() => $getMenuBlocks(selected))).toHaveLength(2);

    editor.update(
      () => {
        $getRoot().getFirstChildOrThrow().insertAfter($createParagraphNode());
      },
      { discrete: true }
    );
    expect(editor.read(() => $getMenuBlocks(selected))).toEqual([]);
  });

  it('finds the whole text range between empty boundary paragraphs', () => {
    const editor = createEditor();
    editor.update(
      () => {
        const first = $createParagraphNode();
        const second = $createParagraphNode().append($createTextNode('First'));
        const third = $createParagraphNode().append($createTextNode('Last'));
        const last = $createParagraphNode();
        $getRoot().append(first, second, third, last);

        expect(
          $getWholeBlockTextRange([
            first,
            second,
            third,
            last,
          ])?.getTextContent()
        ).toMatch(/^First\s+Last$/);
        expect($getWholeBlockTextRange([first])).toBeNull();
      },
      { discrete: true }
    );
  });

  it('duplicates an embed with fresh editor identity and deletes it in one undo step', () => {
    const editor = createEditor({ nodes: [DatabaseQueryNode] });
    editor.update(
      () => {
        $getRoot().append(
          $createDatabaseQueryNode({
            queryId: 'fixture-query',
            databaseId: 'fixture-database',
            prompt: 'List the open tasks',
            displayMode: 'table',
          })
        );
      },
      { discrete: true }
    );
    const unregisterIds = nodeIdPlugin({
      nodes: [DatabaseQueryNode],
      mappings: { idToNodeKeyMap: new Map(), nodeKeyToIdMap: new Map() },
    })(editor);
    const history = registerHistory(
      editor,
      {
        ...createEmptyHistoryState(),
        current: { editor, editorState: editor.getEditorState() },
      },
      1000
    );

    editor.update(
      () => {
        const source = $getRoot().getFirstChildOrThrow();
        $duplicateMenuBlocks([source]);
      },
      { discrete: true, tag: HISTORY_PUSH_TAG }
    );
    const [markdown, embedProps] = editor.read(() => {
      const [source, duplicate] = $getRoot().getChildren();
      if (!$isDatabaseQueryNode(source) || !$isDatabaseQueryNode(duplicate)) {
        throw new Error('Expected two database embeds');
      }
      expect(duplicate.exportComponentProps()).toEqual(
        source.exportComponentProps()
      );
      expect($getId(duplicate)).toBeTruthy();
      expect($getId(duplicate)).not.toBe($getId(source));
      return [
        $convertToMarkdownString([I_DATABASE_QUERY_BLOCK]),
        source.exportComponentProps(),
      ] as const;
    });
    const reopened = createEditor({
      nodes: I_DATABASE_QUERY_BLOCK.dependencies,
    });
    reopened.update(
      () => $convertFromMarkdownString(markdown, [I_DATABASE_QUERY_BLOCK]),
      { discrete: true }
    );
    expect(
      reopened.read(() =>
        $getRoot()
          .getChildren()
          .filter($isDatabaseQueryNode)
          .map((node) => node.exportComponentProps())
      )
    ).toEqual([embedProps, embedProps]);

    editor.update(
      () => {
        $deleteMenuBlocks($getRoot().getChildren());
      },
      { discrete: true, tag: HISTORY_PUSH_TAG }
    );
    expect(
      editor.read(() =>
        $getRoot()
          .getChildren()
          .map((node) => node.getType())
      )
    ).toEqual(['paragraph']);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() =>
        $getRoot()
          .getChildren()
          .map((node) => node.getType())
      )
    ).toEqual(['database-query', 'database-query']);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(editor.read(() => $getRoot().getChildrenSize())).toBe(1);
    editor.dispatchCommand(REDO_COMMAND, undefined);
    expect(editor.read(() => $getRoot().getChildrenSize())).toBe(2);
    editor.dispatchCommand(REDO_COMMAND, undefined);
    expect(
      editor.read(() =>
        $getRoot()
          .getChildren()
          .map((node) => node.getType())
      )
    ).toEqual(['paragraph']);
    history();
    unregisterIds();
  });

  it('duplicates a nested list item without carrying over its comment anchor', () => {
    const editor = createEditor({
      nodes: [ListNode, ListItemNode, CommentNode],
    });
    editor.update(
      () => {
        const text = $createTextNode('Parent');
        $setId(text, 'original');
        const parent = $createListItemNode().append(
          $createCommentNode({ ids: ['thread'], threadId: 1 }).append(text)
        );
        const nested = $createListItemNode().append(
          $createListNode('bullet').append(
            $createListItemNode().append($createTextNode('Child'))
          )
        );
        const other = $createListItemNode().append($createTextNode('Other'));
        const list = $createListNode('bullet').append(parent, nested, other);
        $getRoot().append(list);
        $duplicateMenuBlocks([parent]);
      },
      { discrete: true }
    );

    editor.read(() => {
      const list = $getRoot().getFirstChildOrThrow();
      if (!(list instanceof ListNode)) throw new Error('Expected a list');
      expect(list.getChildren().map((item) => item.getTextContent())).toEqual([
        'Parent',
        'Child',
        'Parent',
        'Child',
        'Other',
      ]);
      const duplicate = list.getChildAtIndex(2);
      if (!(duplicate instanceof ListItemNode))
        throw new Error('Expected a list item');
      expect(duplicate.getFirstChildOrThrow().getType()).toBe('text');
      expect($getId(duplicate.getFirstChildOrThrow())).toBeNull();
    });
  });

  it('excludes the block at the end of a backward selection and preserves image identity on duplication', () => {
    const editor = createEditor({ nodes: [ImageNode] });
    editor.update(
      () => {
        const first = $createTextNode('First');
        const last = $createTextNode('Last');
        const image = $createImageNode({
          srcType: 'url',
          url: 'https://example.com/photo.png',
          alt: 'Photo',
        });
        const paragraph = $createParagraphNode().append(first);
        $getRoot().append(
          paragraph,
          image,
          $createParagraphNode().append(last)
        );
        last.select(0, 0).setTextNodeRange(last, 0, first, 1);
        expect($getBlockMenuKeys(editor)).toEqual([
          paragraph.getKey(),
          image.getKey(),
        ]);
        expect($isTextMenuBlock(image)).toBe(false);
        $duplicateMenuBlocks([image]);
        const copy = image.getNextSibling();
        if (!copy || !$isImageNode(copy))
          throw new Error('Expected an image copy');
        expect(copy.exportJSON()).toEqual(image.exportJSON());
        expect(copy.getKey()).not.toBe(image.getKey());
      },
      { discrete: true }
    );
  });

  it('renders duplicated images and mentions against the copy, not the original', () => {
    const editor = createEditor({ nodes: [ImageNode, DocumentMentionNode] });
    const decoratedKey = (props: { key: string }) => props.key;
    setDecorator(ImageNode, decoratedKey);
    setDecorator(DocumentMentionNode, decoratedKey);
    const unregisterIds = nodeIdPlugin({
      nodes: [ImageNode, ParagraphNode],
      mappings: { idToNodeKeyMap: new Map(), nodeKeyToIdMap: new Map() },
    })(editor);
    editor.update(
      () => {
        $getRoot().append(
          $createImageNode({
            srcType: 'url',
            url: 'https://example.com/photo.png',
            alt: 'Photo',
          }),
          $createParagraphNode().append(
            $createDocumentMentionNode({
              documentId: 'fixture-document',
              documentName: 'Plan',
              blockName: 'md',
            })
          )
        );
      },
      { discrete: true }
    );
    // Rendering fills each node's decorator cache, as the editor does.
    const render = (node: LexicalNode) => {
      if (!(node instanceof DecoratorNode))
        throw new Error('Expected a decorator');
      return node.decorate(editor, editor._config)();
    };
    editor.read(() => {
      const [image, paragraph] = $getRoot().getChildren();
      if (!$isElementNode(paragraph)) throw new Error('Expected a paragraph');
      const mention = paragraph.getFirstChildOrThrow();
      expect(render(image)).toBe(image.getKey());
      expect(render(mention)).toBe(mention.getKey());
    });

    editor.update(
      () => {
        $duplicateMenuBlocks($getRoot().getChildren());
      },
      { discrete: true }
    );

    editor.read(() => {
      const [image, imageCopy, paragraph, paragraphCopy] =
        $getRoot().getChildren();
      if (!$isElementNode(paragraph) || !$isElementNode(paragraphCopy))
        throw new Error('Expected paragraphs');
      const mentionCopy = paragraphCopy.getFirstChildOrThrow();
      expect(render(imageCopy)).toBe(imageCopy.getKey());
      expect(render(mentionCopy)).toBe(mentionCopy.getKey());
      expect(imageCopy.exportJSON()).toEqual({
        ...image.exportJSON(),
        $: { id: $getId(imageCopy) },
      });
      const ids = [image, imageCopy, paragraph, paragraphCopy].map($getId);
      expect(ids.every(Boolean)).toBe(true);
      expect(new Set(ids).size).toBe(ids.length);
    });
    unregisterIds();
    clearDecorators();
  });

  it('duplicates a callout and a toggle with their settings and fresh nested blocks', () => {
    const editor = createEditor({
      nodes: [CalloutNode, DetailsNode, DetailsSummaryNode, ImageNode],
    });
    setDecorator(ImageNode, (props: { key: string }) => props.key);
    const unregisterIds = nodeIdPlugin({
      nodes: [CalloutNode, DetailsNode, ImageNode, ParagraphNode],
      mappings: { idToNodeKeyMap: new Map(), nodeKeyToIdMap: new Map() },
    })(editor);
    editor.update(
      () => {
        $getRoot().append(
          $createCalloutNode('warning').append(
            $createParagraphNode().append($createTextNode('Heads up')),
            $createImageNode({
              srcType: 'url',
              url: 'https://example.com/photo.png',
              alt: 'Photo',
            })
          ),
          $createDetailsNode(true).append(
            $createDetailsSummaryNode().append($createTextNode('Summary')),
            $createParagraphNode().append($createTextNode('Body'))
          )
        );
      },
      { discrete: true }
    );
    const render = (node: LexicalNode) => {
      if (!(node instanceof DecoratorNode))
        throw new Error('Expected a decorator');
      return node.decorate(editor, editor._config)();
    };
    // Block ids are per node; everything else must match the original.
    const $tree = (node: LexicalNode): unknown => {
      const { $: _ids, ...json } = node.exportJSON();
      return $isElementNode(node)
        ? { ...json, children: node.getChildren().map($tree) }
        : json;
    };
    const $ids = (node: LexicalNode): (string | null | undefined)[] => [
      $getId(node),
      ...($isElementNode(node) ? node.getChildren().flatMap($ids) : []),
    ];
    editor.read(() => {
      const callout = $getRoot().getFirstChildOrThrow();
      if (!$isElementNode(callout)) throw new Error('Expected a callout');
      render(callout.getLastChildOrThrow());
    });

    editor.update(
      () => {
        $duplicateMenuBlocks($getRoot().getChildren());
      },
      { discrete: true }
    );

    editor.read(() => {
      const [callout, calloutCopy, toggle, toggleCopy] =
        $getRoot().getChildren();
      expect($tree(calloutCopy)).toEqual($tree(callout));
      expect($tree(toggleCopy)).toEqual($tree(toggle));
      expect(calloutCopy.exportJSON()).toMatchObject({ tone: 'warning' });
      expect(toggleCopy.exportJSON()).toMatchObject({ open: true });
      if (!$isElementNode(calloutCopy)) throw new Error('Expected a callout');
      const imageCopy = calloutCopy.getLastChildOrThrow();
      expect(render(imageCopy)).toBe(imageCopy.getKey());
      const ids = [callout, calloutCopy, toggle, toggleCopy].flatMap($ids);
      const assigned = ids.filter(Boolean);
      expect(assigned.length).toBeGreaterThanOrEqual(6);
      expect(new Set(assigned).size).toBe(assigned.length);
    });
    unregisterIds();
    clearDecorators();
  });

  it('resolves a range spanning the root to each block and list item once', () => {
    const editor = createEditor({ nodes: [ListNode, ListItemNode] });
    editor.update(
      () => {
        const first = $createListItemNode().append($createTextNode('First'));
        const last = $createListItemNode().append($createTextNode('Last'));
        const list = $createListNode('bullet').append(first, last);
        const paragraph = $createParagraphNode().append($createTextNode('End'));
        const root = $getRoot().append(list, paragraph);

        root.select(0, 0);
        expect($getBlockMenuKeys(editor)).toEqual([first.getKey()]);
        root.select(0, 1);
        expect($getBlockMenuKeys(editor)).toEqual([
          first.getKey(),
          last.getKey(),
        ]);
        root.select(0, 2);
        expect($getBlockMenuKeys(editor)).toEqual([
          first.getKey(),
          last.getKey(),
          paragraph.getKey(),
        ]);
      },
      { discrete: true }
    );
  });

  it('transforms only the chosen list item and keeps adjacent items in their original format', () => {
    const editor = createEditor({
      nodes: [ListNode, ListItemNode, HeadingNode],
    });
    const unregisterList = registerList(editor);
    const unregisterTransform = nodeTransformPlugin()(editor);
    editor.update(
      () => {
        const first = $createListItemNode().append($createTextNode('First'));
        const middle = $createListItemNode().append($createTextNode('Middle'));
        const last = $createListItemNode().append($createTextNode('Last'));
        $getRoot().append(
          $createListNode('bullet').append(first, middle, last)
        );
        $transformMenuBlocks(editor, [middle], 'list-number');
      },
      { discrete: true }
    );
    editor.read(() => {
      expect(
        $getRoot()
          .getChildren()
          .map((node) =>
            node instanceof ListNode
              ? [node.getListType(), node.getTextContent()]
              : null
          )
      ).toEqual([
        ['bullet', 'First'],
        ['number', 'Middle'],
        ['bullet', 'Last'],
      ]);
    });

    editor.update(
      () => {
        const list = $getRoot().getChildAtIndex(1);
        if (!(list instanceof ListNode))
          throw new Error('Expected a numbered list');
        $transformMenuBlocks(editor, [list.getFirstChildOrThrow()], 'heading2');
      },
      { discrete: true }
    );
    editor.read(() => {
      const heading = $getRoot().getChildAtIndex(1);
      if (!$isHeadingNode(heading)) throw new Error('Expected a heading');
      expect(heading.getTag()).toBe('h2');
      expect(heading.getTextContent()).toBe('Middle');
    });
    unregisterTransform();
    unregisterList();
  });

  it("names each block's current Turn into entry, and none it can't show", () => {
    const editor = createEditor({
      nodes: [ListNode, ListItemNode, HeadingNode, QuoteNode, CodeNode],
    });
    editor.update(
      () => {
        $getRoot().append(
          $createParagraphNode().append($createTextNode('Body')),
          $createHeadingNode('h2').append($createTextNode('Title')),
          $createHeadingNode('h5').append($createTextNode('Small')),
          $createQuoteNode().append($createTextNode('Quote')),
          $createListNode('check').append(
            $createListItemNode().append($createTextNode('Task'))
          ),
          $createCodeNode().append($createTextNode('code'))
        );
      },
      { discrete: true }
    );
    editor.read(() => {
      const transforms = $getRoot()
        .getChildren()
        .map((block) =>
          block instanceof ListNode
            ? $getMenuBlockTransform(block.getFirstChildOrThrow())
            : $getMenuBlockTransform(block)
        );
      expect(transforms).toEqual([
        'paragraph',
        'heading2',
        null,
        'quote',
        'list-check',
        'code',
      ]);
    });
  });

  it('keeps trailing numbered items at their original numbers when splitting a nested list', () => {
    const editor = createEditor({ nodes: [ListNode, ListItemNode] });
    const unregisterList = registerList(editor);
    const unregisterTransform = nodeTransformPlugin()(editor);
    editor.update(
      () => {
        const first = $createListItemNode().append($createTextNode('First'));
        const nested = $createListItemNode().append(
          $createListNode('bullet').append(
            $createListItemNode().append($createTextNode('Child'))
          )
        );
        const middle = $createListItemNode().append($createTextNode('Middle'));
        const last = $createListItemNode().append($createTextNode('Last'));
        $getRoot().append(
          $createListNode('number', 7).append(first, nested, middle, last)
        );
      },
      { discrete: true }
    );

    editor.update(
      () => {
        const list = $getRoot().getFirstChildOrThrow();
        if (!(list instanceof ListNode)) throw new Error('Expected a list');
        const middle = list.getChildAtIndex(2);
        if (!middle) throw new Error('Expected the middle item');
        $transformMenuBlocks(editor, [middle], 'list-bullet');
      },
      { discrete: true }
    );
    const trailing = editor.read(() => {
      const list = $getRoot().getLastChild();
      if (!(list instanceof ListNode)) throw new Error('Expected a list');
      return [list.getStart(), list.getTextContent()];
    });
    expect(trailing).toEqual([9, 'Last']);
    unregisterTransform();
    unregisterList();
  });
});
