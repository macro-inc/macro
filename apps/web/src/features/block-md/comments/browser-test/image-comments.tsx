import '@app/index.css';
import { buildConfig } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { MarkdownShell } from '@core/component/LexicalMarkdown/builder/MarkdownShell';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { COMMENT_ON_BLOCK_COMMAND } from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import { INSERT_MEDIA_COMMAND } from '@core/component/LexicalMarkdown/plugins/media';
import { UserContextProvider } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { $dfs } from '@lexical/utils';
import { $getId, $isImageNode } from '@macro-inc/lexical-core';
import { authKeys } from '@queries/auth/keys';
import type { UserInfoData } from '@queries/auth/user-info';
import { blockReactionKeys } from '@queries/block-reactions/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import {
  $getNodeByKey,
  $getRoot,
  COMMAND_PRIORITY_EDITOR,
  type NodeKey,
} from 'lexical';
import { createSignal, onCleanup, onMount } from 'solid-js';
import { render } from 'solid-js/web';
import {
  type MarkdownDocumentContextValue,
  MarkdownDocumentProvider,
} from '../../context/markdown-document-context';
import { createMarkdownDocumentState } from '../../context/markdown-document-state';
import { blockMarkId } from '../blockComments';

// `?role=commenter` opens the document for someone who can comment but not
// edit, `?role=reader` for someone who can only read it.
const ROLE = new URLSearchParams(location.search).get('role') ?? 'editor';
const CAN_COMMENT = ROLE !== 'reader';
const CAN_EDIT = ROLE === 'editor';
const VIEWER = 'macro|viewer@example.com';

initializeLexical();
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: VIEWER,
  email: 'viewer@example.com',
} as UserInfoData);

/** A 640x360 picture with a distinct quadrant. */
function imageUrl() {
  const canvas = document.createElement('canvas');
  canvas.width = 640;
  canvas.height = 360;
  const context = canvas.getContext('2d');
  if (context) {
    context.fillStyle = '#4f7cff';
    context.fillRect(0, 0, 640, 360);
    context.fillStyle = '#ffb84f';
    context.fillRect(320, 0, 320, 180);
  }
  return canvas.toDataURL('image/png');
}

function Fixture() {
  const state = createMarkdownDocumentState();
  const [commented, setCommented] = createSignal('');
  const [imageId, setImageId] = createSignal('');
  const editor = buildConfig('markdown')
    .namespace('image-comments')
    .withIds()
    .withHistory()
    .withMedia({ fileDrop: true });
  const context: MarkdownDocumentContextValue = {
    documentId: () => 'image-comments-fixture',
    kind: () => 'document',
    documentSource: () => ({ type: 'loading' }),
    permissions: {
      canComment: () => CAN_COMMENT,
      canEdit: () => CAN_EDIT,
      isOwner: () => false,
    },
    persistedName: () => 'Image comments',
    fallbackName: () => undefined,
    state,
    element: () => undefined,
  };

  // Stands in for the comments provider: a comment on a block becomes an
  // open, posted discussion on it.
  const commentOnBlock = (nodeKey: NodeKey) => {
    const blockId = editor.lexical.getEditorState().read(() => {
      const node = $getNodeByKey(nodeKey);
      return node ? $getId(node) : undefined;
    });
    if (!blockId) return false;
    const rootId = crypto.randomUUID();
    const id = blockMarkId(blockId, rootId);
    state.setCommentState('marks', id, {
      id,
      markNodes: {},
      owner: VIEWER,
      existsOnServer: true,
      isDraft: false,
      block: { blockId, rootId },
      thread: {
        threadId: rootId,
        rootId,
        anchorId: rootId,
        comments: [],
        isResolved: false,
      },
    });
    setCommented(blockId);
    return true;
  };

  onMount(() => {
    // The document's live editor, as the markdown editor registers it.
    state.editor.setMd('editor', editor.lexical);
    onCleanup(
      editor.lexical.registerCommand(
        COMMENT_ON_BLOCK_COMMAND,
        commentOnBlock,
        COMMAND_PRIORITY_EDITOR
      )
    );
    onCleanup(
      editor.lexical.registerUpdateListener(({ editorState }) => {
        const image = editorState.read(() =>
          $dfs()
            .map(({ node }) => node)
            .find($isImageNode)
        );
        setImageId((image && editorState.read(() => $getId(image))) ?? '');
      })
    );
  });

  return (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <MarkdownDocumentProvider context={context}>
          <StaticMarkdownContext>
            <main class="h-dvh overflow-y-auto p-6 bg-page text-ink max-w-3xl space-y-6">
              <h1 class="text-xl font-medium">Image comments</h1>
              <MarkdownShell
                config={editor}
                initialValue={'Text above the image.'}
                ariaLabel="Document"
              />
              <div class="flex gap-2">
                <button
                  onClick={() => {
                    // Read-only from the image's first render: the image reads
                    // editability when it mounts.
                    editor.lexical.setEditable(CAN_EDIT);
                    editor.lexical.update(() => $getRoot().selectEnd());
                    editor.lexical.dispatchCommand(INSERT_MEDIA_COMMAND, {
                      type: 'url',
                      url: imageUrl(),
                      alt: 'Chart',
                      mediaType: 'image',
                    });
                  }}
                >
                  Insert image
                </button>
                <button
                  onClick={() =>
                    fireAndForget(
                      queryClient.invalidateQueries(
                        blockReactionKeys.document(context.documentId())
                      ),
                      'image-comments-fixture'
                    )
                  }
                >
                  Reload reactions
                </button>
              </div>
              <output data-testid="image-id">{imageId()}</output>
              <output data-testid="commented">{commented()}</output>
              <output data-testid="active-thread">
                {state.comments.activeCommentThread ?? ''}
              </output>
            </main>
          </StaticMarkdownContext>
        </MarkdownDocumentProvider>
      </UserContextProvider>
    </QueryClientProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
