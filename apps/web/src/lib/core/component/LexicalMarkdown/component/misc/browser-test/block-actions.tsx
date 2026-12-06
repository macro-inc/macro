import '@app/index.css';
import {
  DEFAULT_DARK_THEME,
  DEFAULT_LIGHT_THEME,
} from '@app/features/theme/constants';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { onElementConnect } from '@core/util/onElementConnect';
import { $createListItemNode, $createListNode } from '@lexical/list';
import { $createParagraphNode, $createTextNode, $getRoot } from 'lexical';
import { onCleanup } from 'solid-js';
import { render } from 'solid-js/web';
import {
  createLexicalWrapper,
  LexicalWrapperContext,
} from '../../../context/LexicalWrapperContext';
import { commentPlugin } from '../../../plugins/comments/commentPlugin';
import {
  createDraggableBlockStore,
  draggableBlockPlugin,
} from '../../../plugins/draggable-block';
import { DraggableBlockMenu } from '../DraggableBlockMenu';

function Fixture() {
  const wrapper = createLexicalWrapper({
    type: 'markdown',
    namespace: 'block-actions-fixture',
    withIds: true,
    isInteractable: () => true,
  });
  const { editor, plugins } = wrapper;
  const [state, setState] = createDraggableBlockStore();

  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  applyTheme(
    new URLSearchParams(location.search).get('theme') === 'dark'
      ? DEFAULT_DARK_THEME
      : DEFAULT_LIGHT_THEME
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
              $createListItemNode().append($createTextNode('Second item'))
            )
          );
        },
        { discrete: true }
      );
      plugins.use(draggableBlockPlugin({ setState, anchorElem: root }));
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
            contentEditable
            role="textbox"
            aria-multiline="true"
            aria-label="Document content"
            class="md w-full min-h-52 outline-none"
          />
          <DraggableBlockMenu state={state} setState={setState} active />
        </div>
      </main>
    </LexicalWrapperContext.Provider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
