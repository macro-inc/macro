import { $getNodeByKey, type LexicalEditor, type NodeKey } from 'lexical';
import {
  type Component,
  createMemo,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { Dynamic, Portal } from 'solid-js/web';
import { MarkdownStackingContext } from '../../constants';

type Decorator = [HTMLElement, Component, boolean];
type DecoratorMap = Record<NodeKey, Decorator>;
type DecoratorItem = {
  key: NodeKey;
  mountRef: HTMLElement;
  component: Component;
  inline: boolean;
};

/**
 * Filter the decorators we get from Lexical to the ones we can render.
 */
function validDecorators(
  editor: LexicalEditor,
  decorators: Record<string, any>
): DecoratorMap {
  const nextDecorators: DecoratorMap = {};
  for (const key in decorators) {
    const mountRef = editor.getElementByKey(key);
    if (!mountRef) continue;
    const component = decorators[key];
    if (!(component instanceof Function)) continue;
    const inline = editor
      .getEditorState()
      .read(() => $getNodeByKey(key)?.isInline() ?? false);
    nextDecorators[key] = [mountRef, component as Component, inline];
  }
  return nextDecorators;
}

/**
 * A word break the keyboard reads beside an inline decorator, but nobody sees.
 *
 * The browser hands an Android keyboard the editor's text, which includes a
 * chip's label (`@Alina`). A keyboard that composes words (Gboard, Samsung)
 * takes a caret touching that label for the end of a word and composes over
 * it: the label can't be edited, so the browser puts the composed word
 * (`Alinaok`) in the text beside the chip instead, and the typed name shows
 * twice. The browser reads an image to the keyboard as a non-letter, so the
 * caret touches no word and the keyboard starts a new one. A text separator
 * does that too, but gives the browser a caret position inside the chip: an
 * Enter beside it hid the keyboard.
 */
const pendingWordSeparators = new Set<HTMLImageElement>();
let wordSeparatorCheckScheduled = false;

function flushWordSeparators() {
  wordSeparatorCheckScheduled = false;
  if (pendingWordSeparators.size === 0) return;

  const images = [...pendingWordSeparators];
  pendingWordSeparators.clear();

  const blockSiblings = new Map<Element, boolean>();
  const imagesToHide: HTMLImageElement[] = [];

  for (const image of images) {
    if (!image.isConnected) continue;
    const content = image.nextElementSibling ?? image.previousElementSibling;
    if (!content) continue;
    let isBlock = blockSiblings.get(content);
    if (isBlock === undefined) {
      const display = getComputedStyle(content).display;
      isBlock = Boolean(display && !display.startsWith('inline'));
      blockSiblings.set(content, isBlock);
    }
    if (isBlock) {
      imagesToHide.push(image);
    }
  }

  for (const image of imagesToHide) {
    image.hidden = true;
  }
}

function scheduleWordSeparatorCheck(image: HTMLImageElement) {
  pendingWordSeparators.add(image);
  if (!wordSeparatorCheckScheduled) {
    wordSeparatorCheckScheduled = true;
    queueMicrotask(flushWordSeparators);
  }
}

function WordSeparator() {
  let image!: HTMLImageElement;

  // Beside a decorator that renders a block (a booking link card) the image
  // would sit on an empty line of its own, and the block parts it from any
  // word anyway. Batch reads after all portals in the update finish mounting so
  // each separator does not force style and layout between DOM writes.
  onMount(() => {
    scheduleWordSeparatorCheck(image);
  });

  onCleanup(() => {
    pendingWordSeparators.delete(image);
  });

  return (
    <img
      ref={image}
      alt=""
      aria-hidden="true"
      class="inline size-0"
      src="data:,"
    />
  );
}

export function DecoratorRenderer(props: { editor: LexicalEditor }) {
  const [decoratorItems, setDecoratorItems] = createStore<
    Record<NodeKey, DecoratorItem>
  >({});

  const cleanup = props.editor.registerDecoratorListener((rawDecorators) => {
    const incomingDecorators = validDecorators(props.editor, rawDecorators);
    for (const key in incomingDecorators) {
      const [mountRef, component, inline] = incomingDecorators[key];

      // Solid portals render wrapped in a div that cannot be targeted with JSX.
      // This is a workaround that targets the first-div-child of the mount ref
      // (which is the portal) so we can add "display: contents" to transparently
      // render the component in the portal.
      mountRef.classList.add('__decorator-mount-ref');

      setDecoratorItems(key, {
        key,
        mountRef,
        component,
        inline,
      });
    }

    for (const key in decoratorItems) {
      if (!incomingDecorators[key]) {
        setDecoratorItems(key, undefined!);
      }
    }
  });

  onCleanup(cleanup);

  const [editable, setEditable] = createSignal(props.editor.isEditable());
  // Lexical calls a listener's return value as its cleanup, and a setter
  // returns the value it set.
  onCleanup(
    props.editor.registerEditableListener((isEditable) => {
      setEditable(isEditable);
    })
  );

  const list = createMemo(() => {
    return Object.values(decoratorItems);
  });

  return (
    <div
      class="__decorators"
      style={{ 'z-index': MarkdownStackingContext.Decorators }}
    >
      <For each={list()}>
        {(item) => {
          return (
            <Portal mount={item.mountRef}>
              <Show when={item.inline && editable()}>
                <WordSeparator />
              </Show>
              <Dynamic component={item.component} />
              <Show when={item.inline && editable()}>
                <WordSeparator />
              </Show>
            </Portal>
          );
        }}
      </For>
    </div>
  );
}
