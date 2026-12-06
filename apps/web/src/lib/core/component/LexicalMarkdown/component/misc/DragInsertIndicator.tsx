import type { LexicalEditor } from 'lexical';
import { Show, useContext } from 'solid-js';
import type { Store } from 'solid-js/store';
import { Portal } from 'solid-js/web';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import type { DragInsertState } from '../../plugins';

export function DragInsertIndicator(props: {
  state: Store<DragInsertState>;
  active: boolean;
  editor?: LexicalEditor;
}) {
  const lexicalWrapper = useContext(LexicalWrapperContext);
  const editor = () => props.editor ?? lexicalWrapper?.editor;

  const derivedRect = () => {
    const key = props.state.nodeKey;
    const element = key === null ? null : editor()?.getElementByKey(key);
    const rect = element?.getBoundingClientRect() ?? {
      top: 0,
      bottom: 0,
      left: 0,
      width: 0,
    };
    const rootRect = editor()?.getRootElement()?.getBoundingClientRect();
    const isListItem = element?.tagName === 'LI';
    const horizontalBounds = isListItem ? rect : (rootRect ?? rect);
    const padding = props.state.visible ? (isListItem ? 1 : 6) : 0;

    return {
      top:
        (props.state.position === 'before'
          ? rect.top - padding
          : rect.bottom + padding) + 'px',
      left: `${horizontalBounds.left}px`,
      width: `${horizontalBounds.width}px`,
      height: '2px',
    };
  };

  return (
    <Show when={props.active}>
      <Portal>
        <div
          data-drag-insert-indicator
          class="z-tool-tip invisible fixed bg-accent/60 pointer-events-none rounded-full ring-6 ring-accent/10 transition-all duration-100 ease-in-out"
          classList={{
            visible: props.state.visible,
          }}
          style={{ ...derivedRect() }}
        />
      </Portal>
    </Show>
  );
}
