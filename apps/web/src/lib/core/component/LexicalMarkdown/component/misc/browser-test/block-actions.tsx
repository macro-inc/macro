import '@app/index.css';
import {
  DEFAULT_DARK_THEME,
  DEFAULT_LIGHT_THEME,
} from '@app/features/theme/constants';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { onElementConnect } from '@core/util/onElementConnect';
import { $createListItemNode, $createListNode } from '@lexical/list';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  COLLABORATION_TAG,
} from 'lexical';
import { createSignal, onCleanup } from 'solid-js';
import { render } from 'solid-js/web';
import {
  createLexicalWrapper,
  LexicalWrapperContext,
} from '../../../context/LexicalWrapperContext';
import { calloutPlugin } from '../../../plugins/callout/calloutPlugin';
import { commentPlugin } from '../../../plugins/comments/commentPlugin';
import {
  createDraggableBlockStore,
  draggableBlockPlugin,
} from '../../../plugins/draggable-block';
import { createAccessoryStore } from '../../../plugins/node-accessory/nodeAccessoryPlugin';
import { togglePlugin } from '../../../plugins/toggle/togglePlugin';
import { DraggableBlockMenu } from '../DraggableBlockMenu';

function Fixture() {
  const [editable, setEditable] = createSignal(true);
  const wrapper = createLexicalWrapper({
    type: 'markdown',
    namespace: 'block-actions-fixture',
    withIds: true,
    isInteractable: editable,
  });
  const { editor, plugins } = wrapper;
  const [state, setState] = createDraggableBlockStore();
  const params = new URLSearchParams(location.search);

  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  applyTheme(
    params.get('theme') === 'dark' ? DEFAULT_DARK_THEME : DEFAULT_LIGHT_THEME
  );

  onCleanup(() => {
    wrapper.cleanup();
    editor.setRootElement(null);
  });

  const mount = (root: HTMLDivElement) => {
    onElementConnect(root, () => {
      editor.setRootElement(root);
      plugins.richText().list().history();
      editor.update(
        () => {
          $getRoot().append(
            $createParagraphNode().append($createTextNode('First paragraph')),
            $createParagraphNode().append($createTextNode('Second paragraph')),
            $createListNode('bullet').append(
              $createListItemNode().append($createTextNode('First item')),
              $createListItemNode().append(
                $createListNode('bullet').append(
                  $createListItemNode().append($createTextNode('Nested item'))
                )
              ),
              $createListItemNode().append($createTextNode('Second item')),
              $createListItemNode().append($createTextNode('Third item'))
            )
          );
          if (params.has('scroll')) {
            for (let i = 0; i < 60; i++) {
              $getRoot().append(
                $createParagraphNode().append($createTextNode(`Paragraph ${i}`))
              );
            }
          }
        },
        { discrete: true }
      );
      plugins.use(draggableBlockPlugin({ setState, anchorElem: root }));
      // Turn into wraps blocks in callouts and toggles through their plugins.
      const [accessories, setAccessories] = createAccessoryStore();
      const blockControls = {
        accessories,
        setAccessories,
        isEditable: editable,
      };
      plugins.use(calloutPlugin(blockControls));
      plugins.use(togglePlugin(blockControls));
      plugins.use(
        commentPlugin({
          peerId: () => undefined,
          ops: {
            add() {},
            remove() {},
            setActiveIds() {},
            init() {},
          },
        })
      );
    });
  };

  return (
    <LexicalWrapperContext.Provider value={wrapper}>
      <main class="bg-page text-ink h-dvh overflow-y-auto px-6 py-6">
        <div class="mx-auto max-w-3xl">
          <div
            ref={mount}
            contentEditable={editable()}
            role="textbox"
            aria-multiline="true"
            aria-label="Document content"
            class="md w-full min-h-52 outline-none"
          />
          <DraggableBlockMenu state={state} setState={setState} active />
          <div class="sr-only focus-within:not-sr-only">
            <button
              type="button"
              onClick={() =>
                editor.update(
                  () => {
                    $getRoot()
                      .getFirstChild()
                      ?.insertAfter(
                        $createParagraphNode().append(
                          $createTextNode('Remote insertion')
                        )
                      );
                  },
                  { discrete: true, tag: COLLABORATION_TAG }
                )
              }
            >
              Insert remote paragraph
            </button>
            <button
              type="button"
              onClick={() =>
                editor.update(() => $getRoot().getFirstChild()?.remove(), {
                  discrete: true,
                  tag: COLLABORATION_TAG,
                })
              }
            >
              Remove first paragraph remotely
            </button>
            <button
              type="button"
              onClick={() => {
                setEditable(false);
                editor.setEditable(false);
              }}
            >
              Make editor read-only
            </button>
          </div>
        </div>
      </main>
    </LexicalWrapperContext.Provider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
