import { LexicalWrapperContext } from '@core/component/LexicalMarkdown/context/LexicalWrapperContext';
import { ENABLE_MARKDOWN_COMMENTS } from '@core/constant/featureFlags';
import { $getId } from '@macro-inc/lexical-core';
import {
  $getNodeByKey,
  type EditorState,
  type LexicalEditor,
  type NodeKey,
} from 'lexical';
import { type Accessor, createSignal, onCleanup, useContext } from 'solid-js';
import {
  type MarkdownDocumentContextValue,
  useMaybeMarkdownDocument,
} from '../context/markdown-document-context';

/** What a block's comment and reaction controls need from the document. */
export type BlockSlot = {
  document: MarkdownDocumentContextValue;
  editor: LexicalEditor;
  /** The block's durable id; undefined until the editor assigns one. */
  blockId: Accessor<string | undefined>;
  /**
   * Whether the block shows comments and reactions: it is in the document's
   * live editor (not a history preview) and the document takes comments.
   */
  enabled: Accessor<boolean>;
  /** Whether the person can comment on and react to the block. */
  canComment: Accessor<boolean>;
};

function readBlockId(state: EditorState, nodeKey: NodeKey) {
  return state.read(() => {
    const node = $getNodeByKey(nodeKey);
    return (node && $getId(node)) ?? undefined;
  });
}

/**
 * Comments and reactions for the block with this key, or undefined where a
 * block can't carry them: outside a markdown document (the editor is shared
 * with other hosts) or without an editor.
 */
export function useBlockSlot(
  nodeKey: Accessor<NodeKey>
): BlockSlot | undefined {
  const document = useMaybeMarkdownDocument();
  const editor = useContext(LexicalWrapperContext)?.editor;
  if (!document || !editor) return undefined;

  // A new block gets its id in a later update, and the id follows its node
  // through moves; the signal only notifies when the id changes.
  const [blockId, setBlockId] = createSignal(
    readBlockId(editor.getEditorState(), nodeKey())
  );
  // Braces: Lexical calls a function an update listener returns as cleanup.
  onCleanup(
    editor.registerUpdateListener(({ editorState }) => {
      setBlockId(readBlockId(editorState, nodeKey()));
    })
  );

  // A history preview renders its own editor inside the same document, with
  // the same block ids; acting from it would write to the live document.
  const enabled = () =>
    ENABLE_MARKDOWN_COMMENTS &&
    document.kind() === 'document' &&
    document.state.editor.md.editor === editor;

  return {
    document,
    editor,
    blockId,
    enabled,
    canComment: () => enabled() && document.permissions.canComment(),
  };
}
