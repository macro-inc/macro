import { registerRichText } from '@lexical/rich-text';
import {
  $createAwaitNode,
  $isDocumentCardNode,
  AwaitNode,
  SupportedNodeTypes,
} from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getNodeByKey,
  $getRoot,
  $getSelection,
  $insertNodes,
  $isRangeSelection,
  $isTextNode,
  $nodesOfType,
  createEditor,
  type ParagraphNode,
} from 'lexical';
import { err, ok, type Result } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { takeDatabaseMountFocus } from './database-title-focus';
import { embedDatabase, insertNewDatabase } from './insert-database';
import {
  $capturePendingEmbedAnchor,
  type PendingEmbedAnchor,
} from './pending-embed';

const mocks = vi.hoisted(() => ({
  create: vi.fn(),
  track: vi.fn(),
  untrack: vi.fn(),
  failure: vi.fn(),
}));
vi.mock('@queries/storage/databases', () => ({ createDatabase: mocks.create }));
vi.mock('@core/signal/mention', () => ({
  trackMention: mocks.track,
  untrackMention: mocks.untrack,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.failure },
}));

function documentEditor() {
  const editor = createEditor({
    nodes: SupportedNodeTypes,
    onError: (error) => {
      throw error;
    },
  });
  editor.setRootElement(document.createElement('div'));
  registerRichText(editor);
  editor.update(
    () => {
      const text = $createTextNode('Before. After.');
      $getRoot().append($createParagraphNode().append(text));
      text.select(8, 8);
    },
    { discrete: true }
  );
  return editor;
}

describe('creating a database in a document', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.create.mockResolvedValue(ok('db-1'));
    mocks.track.mockResolvedValue('mention-1');
  });

  it('creates once and anchors an expanded editor between the surrounding text', async () => {
    const editor = documentEditor();
    await insertNewDatabase(editor, {
      sourceDocumentId: 'doc-1',
      sourceBlockName: 'md',
    });
    expect(mocks.create).toHaveBeenCalledExactlyOnceWith({
      name: 'Untitled database',
      source: 'slash-menu',
    });
    expect(mocks.track).toHaveBeenCalledWith('doc-1', 'database', 'db-1');
    editor.read(() => {
      const children = $getRoot().getChildren();
      expect(children.map((node) => node.getType())).toEqual([
        'paragraph',
        'document-card',
        'paragraph',
      ]);
      expect(children[0].getTextContent()).toBe('Before. ');
      expect(children[2].getTextContent()).toBe('After.');
      const card = children[1];
      expect($isDocumentCardNode(card)).toBe(true);
      if (!$isDocumentCardNode(card)) throw new Error('Missing card');
      expect(card.getDocumentId()).toBe('db-1');
      expect(card.getBlockName()).toBe('database');
      expect(card.getMentionUuid()).toBe('mention-1');
    });
  });

  it('uses the placeholder already shown while the creation module loaded', async () => {
    const editor = documentEditor();
    let key!: string;
    editor.update(
      () => {
        const placeholder = $createAwaitNode({
          awaitId: 'pending',
          text: 'Creating database…',
        });
        $insertNodes([placeholder]);
        key = placeholder.getKey();
      },
      { discrete: true }
    );
    let finish!: (result: Result<string, unknown>) => void;
    mocks.create.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      })
    );
    const creating = insertNewDatabase(editor, undefined, key);
    expect(editor.read(() => $nodesOfType(AwaitNode))).toHaveLength(1);
    finish(ok('db-1'));
    await creating;
    expect(mocks.create).toHaveBeenCalledOnce();
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(1);
  });

  it.each(['removed', 'read-only'] as const)(
    'does not create if the pending insert became %s while its module loaded',
    async (state) => {
      const editor = documentEditor();
      let key!: string;
      editor.update(
        () => {
          const placeholder = $createAwaitNode({
            awaitId: 'pending',
            text: 'Creating database…',
          });
          $insertNodes([placeholder]);
          key = placeholder.getKey();
        },
        { discrete: true }
      );
      if (state === 'removed')
        editor.update(() => $getNodeByKey(key)?.remove(), { discrete: true });
      else editor.setEditable(false);
      await insertNewDatabase(editor, undefined, key);
      expect(mocks.create).not.toHaveBeenCalled();
      expect(editor.read(() => $getRoot().getTextContent())).toBe(
        'Before. After.'
      );
    }
  );

  it('does not insert elsewhere when the placeholder was removed during creation', async () => {
    let finish!: (result: Result<string, unknown>) => void;
    mocks.create.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      })
    );
    const editor = documentEditor();
    const creating = insertNewDatabase(editor);
    editor.update(
      () =>
        $getRoot()
          .clear()
          .append(
            $createParagraphNode().append($createTextNode('Replacement'))
          ),
      { discrete: true }
    );
    finish(ok('db-1'));
    await creating;
    expect(editor.read(() => $getRoot().getTextContent())).toBe('Replacement');
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('cleans up tracking when the placeholder is removed while tracking runs', async () => {
    const editor = documentEditor();
    mocks.track.mockImplementation(async () => {
      editor.update(() => $getRoot().clear(), { discrete: true });
      return 'mention-1';
    });
    await insertNewDatabase(editor, { sourceDocumentId: 'doc-1' });
    expect(mocks.untrack).toHaveBeenCalledExactlyOnceWith('doc-1', 'mention-1');
    expect(editor.read(() => $getRoot().getChildrenSize())).toBe(0);
  });

  it('removes the placeholder and reports a failed create without retrying', async () => {
    mocks.create.mockResolvedValue(err([{ message: 'Refused' }]));
    const editor = documentEditor();
    await insertNewDatabase(editor);
    expect(mocks.create).toHaveBeenCalledTimes(1);
    expect(mocks.failure).toHaveBeenCalledTimes(1);
    expect(editor.read(() => $getRoot().getTextContent())).toBe(
      'Before. After.'
    );
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('does not create from a read-only editor', async () => {
    const editor = documentEditor();
    editor.setEditable(false);
    await insertNewDatabase(editor);
    expect(mocks.create).not.toHaveBeenCalled();
  });

  it.each(['create', 'track'] as const)(
    'removes the placeholder when %s rejects and lets the action report the failure',
    async (boundary) => {
      const editor = documentEditor();
      const failure = new Error('Service unavailable');
      mocks[boundary].mockRejectedValueOnce(failure);
      await expect(
        insertNewDatabase(editor, { sourceDocumentId: 'doc-1' })
      ).rejects.toBe(failure);
      expect(editor.read(() => $getRoot().getTextContent())).toBe(
        'Before. After.'
      );
      expect(editor.getEditorState().toJSON().root.children).not.toEqual(
        expect.arrayContaining([expect.objectContaining({ type: 'await' })])
      );
    }
  );

  it.each(['create', 'track'] as const)(
    'cleans up when the document becomes read-only during %s',
    async (boundary) => {
      const editor = documentEditor();
      mocks[boundary].mockImplementationOnce(async () => {
        editor.setEditable(false);
        return boundary === 'create' ? ok('db-1') : 'mention-1';
      });
      await insertNewDatabase(editor, { sourceDocumentId: 'doc-1' });
      expect(editor.read(() => $getRoot().getTextContent())).toBe(
        'Before. After.'
      );
      expect(editor.isEditable()).toBe(false);
      if (boundary === 'track')
        expect(mocks.untrack).toHaveBeenCalledExactlyOnceWith(
          'doc-1',
          'mention-1'
        );
    }
  );
});

describe('embedding a chosen database at a pending embed', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.track.mockResolvedValue('mention-1');
  });

  function anchored() {
    const editor = documentEditor();
    let anchor!: PendingEmbedAnchor;
    editor.read(() => {
      const captured = $capturePendingEmbedAnchor();
      if (!captured) throw new Error('No anchor');
      anchor = captured;
    });
    return { editor, anchor };
  }

  it('embeds where the command ran, even after the caret moved, without creating', async () => {
    const { editor, anchor } = anchored();
    editor.update(() => $getRoot().selectEnd(), { discrete: true });
    const key = await embedDatabase(editor, {
      anchor,
      databaseId: 'existing',
      name: 'Roadmap',
      context: { sourceDocumentId: 'doc-1', sourceBlockName: 'md' },
    });
    expect(mocks.create).not.toHaveBeenCalled();
    expect(mocks.track).toHaveBeenCalledWith('doc-1', 'database', 'existing');
    editor.read(() => {
      const children = $getRoot().getChildren();
      expect(children.map((node) => node.getTextContent())).toEqual([
        'Before. ',
        expect.any(String),
        'After.',
      ]);
      const card = children[1];
      if (!$isDocumentCardNode(card)) throw new Error('Missing card');
      expect(card.getKey()).toBe(key);
      expect(card.getDocumentId()).toBe('existing');
    });
    expect(takeDatabaseMountFocus(editor, key ?? '')).toBeUndefined();
  });

  it('asks a created database to focus its title when it mounts', async () => {
    const { editor, anchor } = anchored();
    const key = await embedDatabase(editor, {
      anchor,
      databaseId: 'db-1',
      name: 'Untitled database',
      mountFocus: 'title',
    });
    expect(takeDatabaseMountFocus(editor, key ?? '')).toBe('title');
    expect(takeDatabaseMountFocus(editor, key ?? '')).toBeUndefined();
  });

  it('leaves focus and a caret placed meanwhile to the person who moved', async () => {
    const { editor, anchor } = anchored();
    const root = editor.getRootElement();
    if (!root) throw new Error('No root');
    root.contentEditable = 'true';
    root.tabIndex = 0;
    document.body.append(root);
    // jsdom has no layout: Lexical scrolls a focused editor's caret into view.
    const rect = Range.prototype.getBoundingClientRect;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
    // They clicked into a new paragraph while the database was being created.
    root.focus();
    editor.update(
      () => {
        const elsewhere = $createTextNode('Elsewhere');
        $getRoot().append($createParagraphNode().append(elsewhere));
        elsewhere.select(4, 4);
      },
      { discrete: true }
    );
    const key = await embedDatabase(editor, {
      anchor,
      databaseId: 'db-1',
      name: 'Untitled database',
      mountFocus: 'title',
    });
    root.remove();
    Range.prototype.getBoundingClientRect = rect;
    expect(key).toBeDefined();
    expect(takeDatabaseMountFocus(editor, key ?? '')).toBeUndefined();
    editor.read(() => {
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('No caret');
      expect(selection.anchor.getNode().getTextContent()).toBe('Elsewhere');
      expect(selection.anchor.offset).toBe(4);
    });
  });

  it('keeps a caret placed meanwhile in the text the card splits off', async () => {
    const { editor, anchor } = anchored();
    const root = editor.getRootElement();
    if (!root) throw new Error('No root');
    root.contentEditable = 'true';
    root.tabIndex = 0;
    document.body.append(root);
    const rect = Range.prototype.getBoundingClientRect;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
    root.focus();
    // "Before. |After." was captured; they moved on to "Before. Af|ter.".
    editor.update(
      () => {
        const text = $getRoot().getFirstDescendant();
        if (!$isTextNode(text)) throw new Error('Missing text');
        text.select(10, 10);
      },
      { discrete: true }
    );
    await embedDatabase(editor, {
      anchor,
      databaseId: 'db-1',
      name: 'Untitled database',
      mountFocus: 'title',
    });
    root.remove();
    Range.prototype.getBoundingClientRect = rect;
    editor.read(() => {
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('No caret');
      expect(selection.anchor.getNode().getTextContent()).toBe('After.');
      expect(selection.anchor.offset).toBe(2);
    });
  });

  it('embeds after the block, not at a stale offset, once its text changed', async () => {
    const { editor, anchor } = anchored();
    // A collaborator types before the caret: the saved offset now points mid-word.
    editor.update(
      () => {
        const text = $getRoot().getFirstDescendant();
        if (!$isTextNode(text)) throw new Error('Missing text');
        text.setTextContent('Well. Before. After.');
      },
      { discrete: true }
    );
    await embedDatabase(editor, {
      anchor,
      databaseId: 'existing',
      name: 'Roadmap',
    });
    editor.read(() => {
      const children = $getRoot().getChildren();
      expect(children[0]?.getTextContent()).toBe('Well. Before. After.');
      expect($isDocumentCardNode(children[1])).toBe(true);
    });
  });

  it('embeds after the block once the caret node moved to another block', async () => {
    const editor = documentEditor();
    let anchor!: PendingEmbedAnchor;
    editor.update(
      () => {
        const bold = $createTextNode('ab').toggleFormat('bold');
        const plain = $createTextNode('cd');
        $getRoot().clear().append($createParagraphNode().append(bold, plain));
        plain.select(1, 1);
        const captured = $capturePendingEmbedAnchor();
        if (!captured) throw new Error('No anchor');
        anchor = captured;
      },
      { discrete: true }
    );
    // A split before the plain text carries its node, unchanged, to a new block.
    editor.update(
      () => {
        const paragraph = $getRoot().getFirstChildOrThrow<ParagraphNode>();
        const plain = paragraph.getLastChildOrThrow();
        paragraph.insertAfter($createParagraphNode().append(plain));
      },
      { discrete: true }
    );
    await embedDatabase(editor, {
      anchor,
      databaseId: 'existing',
      name: 'Roadmap',
    });
    editor.read(() => {
      const children = $getRoot().getChildren();
      expect(children[0]?.getTextContent()).toBe('ab');
      expect($isDocumentCardNode(children[1])).toBe(true);
      expect(children[2]?.getTextContent()).toBe('cd');
    });
  });

  it('embeds after the block once the children an element offset counts changed', async () => {
    const editor = documentEditor();
    let anchor!: PendingEmbedAnchor;
    editor.update(
      () => {
        const bold = $createTextNode('ab').toggleFormat('bold');
        const plain = $createTextNode('cd');
        const paragraph = $createParagraphNode().append(bold, plain);
        $getRoot().clear().append(paragraph);
        paragraph.select(1, 1);
        const captured = $capturePendingEmbedAnchor();
        if (!captured) throw new Error('No anchor');
        anchor = captured;
      },
      { discrete: true }
    );
    expect(anchor.point.type).toBe('element');
    // A collaborator moves the bold boundary: same text, same keys, new split.
    editor.update(
      () => {
        const [bold, plain] = $getRoot()
          .getFirstChildOrThrow<ParagraphNode>()
          .getChildren();
        if (!$isTextNode(bold) || !$isTextNode(plain))
          throw new Error('Missing text');
        bold.setTextContent('a');
        plain.setTextContent('bcd');
      },
      { discrete: true }
    );
    await embedDatabase(editor, {
      anchor,
      databaseId: 'existing',
      name: 'Roadmap',
    });
    editor.read(() => {
      const children = $getRoot().getChildren();
      expect(children[0]?.getTextContent()).toBe('abcd');
      expect($isDocumentCardNode(children[1])).toBe(true);
    });
  });

  it('writes nothing once a newer pick replaced this one', async () => {
    const { editor, anchor } = anchored();
    const key = await embedDatabase(editor, {
      anchor,
      databaseId: 'existing',
      name: 'Roadmap',
      context: { sourceDocumentId: 'doc-1' },
      isWanted: () => false,
    });
    expect(key).toBeUndefined();
    expect(editor.read(() => $getRoot().getTextContent())).toBe(
      'Before. After.'
    );
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('writes nothing and releases the mention once the block is gone', async () => {
    const { editor, anchor } = anchored();
    editor.update(
      () =>
        $getRoot()
          .clear()
          .append($createParagraphNode().append($createTextNode('Other'))),
      { discrete: true }
    );
    const key = await embedDatabase(editor, {
      anchor,
      databaseId: 'existing',
      name: 'Roadmap',
      context: { sourceDocumentId: 'doc-1' },
    });
    expect(key).toBeUndefined();
    expect(editor.read(() => $getRoot().getTextContent())).toBe('Other');
    expect(mocks.untrack).toHaveBeenCalledExactlyOnceWith('doc-1', 'mention-1');
  });
});
