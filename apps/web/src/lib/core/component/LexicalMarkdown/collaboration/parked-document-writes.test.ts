import { FROM_LORO_TAG } from '@core/component/LexicalMarkdown/collaboration/CollabProvider';
import { $reconcileLexicalState } from '@core/component/LexicalMarkdown/collaboration/reconcile';
import {
  initializeEditorWithVersionedState,
  loroSyncState,
} from '@core/component/LexicalMarkdown/utils';
import { registerRichText } from '@lexical/rich-text';
import { SyncDirection } from '@loro-mirror/core';
import {
  createLoroManager,
  type LoroManager,
} from '@macro-inc/collaboration/collab/manager';
import {
  $updateAllNodeIds,
  BACKGROUND_UPDATE_TAGS,
  COLLABORATION_TAG,
  type NodeIdMappings,
  nodeIdPlugin,
} from '@macro-inc/lexical-core';
import { MARKDOWN_LORO_SCHEMA } from '@macro-inc/lexical-core/markdown-loro-schema';
import {
  NodeReplacements,
  SupportedNodeTypes,
} from '@macro-inc/lexical-core/node-list';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $isElementNode,
  createEditor,
  type SerializedEditorState,
} from 'lexical';
import { LoroDoc } from 'loro-crdt';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { holdsRemoteReads } from './CollabProvider';

// The editor utilities pull in the plugin barrel, whose leaves open the
// storage and connection-gateway sockets on import.
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

type Manager = LoroManager<typeof MARKDOWN_LORO_SCHEMA>;

/** The manager's state, which is the editor's serialized state. */
function editorStateOf(manager: Manager): SerializedEditorState {
  const state: unknown = manager.state?.state;
  return state as SerializedEditorState;
}

const settle = async () => {
  for (let i = 0; i < 5; i += 1)
    await new Promise<void>((resolve) => queueMicrotask(resolve));
};

/** An editor wired to its Loro manager as CollabProvider wires them. */
async function openDocument(snapshot?: Uint8Array) {
  const editor = createEditor({
    namespace: 'parked-document',
    nodes: [...SupportedNodeTypes, ...NodeReplacements],
    onError: (error) => {
      throw error;
    },
  });
  const mappings: NodeIdMappings = {
    idToNodeKeyMap: new Map(),
    nodeKeyToIdMap: new Map(),
  };
  editor.setRootElement(document.createElement('div'));
  registerRichText(editor);
  nodeIdPlugin({ nodes: SupportedNodeTypes, mappings })(editor);
  let manager!: Manager;
  createRoot(() => {
    manager = createLoroManager(MARKDOWN_LORO_SCHEMA, { documentId: 'doc' });
  });
  await manager.initializeFromSnapshot(
    snapshot ?? new LoroDoc().export({ mode: 'snapshot' })
  );
  const syncs: Promise<unknown>[] = [];
  editor.registerUpdateListener(({ editorState, tags, mutatedNodes }) => {
    if (tags.has(FROM_LORO_TAG) || !mutatedNodes?.size) return;
    syncs.push(manager.syncToLoro(loroSyncState(editorState) as never));
  });
  const reconcile = (state: unknown) =>
    editor.update(
      () => {
        $reconcileLexicalState(
          editor.getEditorState().toJSON(),
          state as SerializedEditorState,
          mappings,
          () => manager.peerIdStr
        );
        $updateAllNodeIds(mappings);
      },
      { discrete: true, tag: [FROM_LORO_TAG, COLLABORATION_TAG] }
    );
  manager.onStateChange((update) => {
    if (update.metadata.direction === SyncDirection.TO_LORO) return;
    reconcile(update.state);
  });
  // As CollabProvider opens a stored document.
  if (snapshot)
    initializeEditorWithVersionedState(
      editor,
      editorStateOf(manager),
      () => manager.peerIdStr
    );
  return { editor, manager, mappings, syncs };
}

const paragraphTexts = (manager: Manager) =>
  editorStateOf(manager).root.children.map((node) =>
    'children' in node
      ? (node.children as { text?: string }[]).map((c) => c.text).join('')
      : ''
  );

/** Replaces the text of the root's `index`th paragraph. */
const setParagraph = (index: number, text: string) => () => {
  const paragraph = $getRoot().getChildAtIndex(index);
  if (!$isElementNode(paragraph)) throw new Error('expected a paragraph');
  paragraph.clear().append($createTextNode(text));
};

describe('a parked editable document', () => {
  it("keeps a collaborator's edit when a background update writes while parked", async () => {
    const mine = await openDocument();
    mine.editor.update(
      () => {
        $getRoot()
          .clear()
          .append(
            $createParagraphNode().append($createTextNode('block A')),
            $createParagraphNode().append($createTextNode('block B'))
          );
        $updateAllNodeIds(mine.mappings);
      },
      { discrete: true }
    );
    await Promise.all(mine.syncs);
    const theirs = await openDocument(
      mine.manager.doc.export({ mode: 'snapshot' })
    );

    // My tab parks; the document is one I can edit.
    mine.manager.holdRemoteReads(
      holdsRemoteReads({ live: false, canEdit: true })
    );

    // A collaborator edits block A.
    const from = theirs.manager.doc.version();
    theirs.editor.update(setParagraph(0, 'block A, edited remotely'), {
      discrete: true,
    });
    await Promise.all(theirs.syncs);
    mine.manager.importUpdate(
      theirs.manager.doc.export({ mode: 'update', from })
    );
    await settle();

    // Meanwhile my parked editor updates block B on its own (a mention
    // renamed, an upload finished), which writes its whole state.
    mine.editor.update(setParagraph(1, 'block B, renamed'), {
      discrete: true,
      tag: BACKGROUND_UPDATE_TAGS,
    });
    await Promise.all(mine.syncs);
    await settle();

    expect(paragraphTexts(mine.manager)).toEqual([
      'block A, edited remotely',
      'block B, renamed',
    ]);
  });
});
