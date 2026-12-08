import '@app/index.css';
import { createCommentHover } from '@block-md/comments/commentHover';
import type { MarkStore } from '@block-md/comments/commentType';
import { commentPlugin } from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import { theme } from '@core/component/LexicalMarkdown/theme';
import { $createCommentNode, CommentNode } from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
} from 'lexical';
import { For, onCleanup, onMount } from 'solid-js';
import { createStore } from 'solid-js/store';
import { render } from 'solid-js/web';

function Fixture() {
  const enabled = !new URLSearchParams(location.search).has('disabled');
  const [marks, setMarks] = createStore<MarkStore>({});
  const editor = createEditor({
    namespace: 'comment-hover',
    nodes: [CommentNode],
    theme,
    onError: (error) => {
      throw error;
    },
  });
  const hover = createCommentHover({
    editor: () => editor,
    marks: () => marks,
    hasCard: (id) => Boolean(marks[id]),
    enabled: () => enabled,
  });
  let root!: HTMLDivElement;

  onMount(() => {
    editor.setRootElement(root);
    const cleanupComments = commentPlugin({
      peerId: () => '1',
      documentId: 'comment-hover-fixture',
      ops: {
        add: (id, node, element, existsOnServer, isDraft) => {
          setMarks(id, (mark) => ({
            id,
            markNodes: { ...mark?.markNodes, [node.getKey()]: element },
            existsOnServer,
            owner: '',
            isDraft,
          }));
        },
        remove: (id, key, last) => {
          if (last) setMarks(id, undefined);
          else setMarks(id, 'markNodes', key, undefined);
        },
        init: () => {},
        setActiveIds: () => {},
      },
    })(editor);
    editor.update(
      () => {
        $getRoot().append(
          $createParagraphNode().append(
            $createCommentNode({ ids: ['first'] }).append(
              $createTextNode('First commented range')
            )
          ),
          $createParagraphNode().append(
            $createCommentNode({ ids: ['second'] }).append(
              $createTextNode('Second commented range')
            )
          ),
          $createParagraphNode().append($createTextNode('Plain text'))
        );
      },
      { discrete: true }
    );
    onCleanup(() => {
      cleanupComments();
      editor.setRootElement(null);
    });
  });

  return (
    <main class="bg-page text-ink flex items-start gap-8 p-6">
      <div
        ref={root}
        contentEditable
        role="textbox"
        aria-label="Document"
        class="border border-edge p-4 w-96"
      />
      <aside aria-label="Comments" class="flex flex-col gap-2">
        <For each={Object.keys(marks)}>
          {(id) => (
            <div
              class="border border-edge p-4"
              data-highlight={
                hover.hoveredMarkId() === id ? 'hovered' : undefined
              }
              onPointerEnter={() => hover.setHoveredMarkId(id)}
              onPointerLeave={() => hover.setHoveredMarkId(null)}
            >
              Comment {id}
            </div>
          )}
        </For>
      </aside>
    </main>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
