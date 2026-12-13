import { render } from '@solidjs/testing-library';
import { $createParagraphNode, $createTextNode, $getRoot } from 'lexical';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  createLexicalWrapper,
  LexicalWrapperContext,
} from '../../context/LexicalWrapperContext';
import { createDraggableBlockStore } from '../../plugins/draggable-block/draggableBlockPlugin';
import { DraggableBlockMenu } from './DraggableBlockMenu';

const cleanups: (() => void)[] = [];
afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
});

describe('DraggableBlockMenu', () => {
  // Lexical calls whatever an update listener returns before the next update,
  // so a listener that returns a value breaks every later edit.
  it('lets the editor keep updating while the handle hover is watched', () => {
    const wrapper = createLexicalWrapper({
      type: 'markdown',
      namespace: 'draggable-block-menu',
      isInteractable: () => true,
    });
    const { editor } = wrapper;
    const root = document.createElement('div');
    root.contentEditable = 'true';
    document.body.append(root);
    editor.setRootElement(root);
    cleanups.push(() => {
      editor.setRootElement(null);
      root.remove();
    });

    const [state, setState] = createDraggableBlockStore();
    const { unmount } = render(() => (
      <LexicalWrapperContext.Provider value={wrapper}>
        <DraggableBlockMenu
          state={state}
          setState={setState}
          active
          onHandleHover={vi.fn()}
        />
      </LexicalWrapperContext.Provider>
    ));
    cleanups.push(unmount);

    for (const text of ['first', 'second', 'third']) {
      expect(() =>
        editor.update(
          () => {
            $getRoot().append(
              $createParagraphNode().append($createTextNode(text))
            );
          },
          { discrete: true }
        )
      ).not.toThrow();
    }
    expect(
      editor.getEditorState().read(() => $getRoot().getTextContent())
    ).toContain('third');
  });
});
