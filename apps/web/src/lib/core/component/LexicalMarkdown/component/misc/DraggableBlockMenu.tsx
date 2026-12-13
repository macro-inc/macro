import { ScopedPortal } from '@core/component/ScopedPortal';
import { getScrollParentElement } from '@core/util/scrollParent';
import Dots from '@icon/system/regular/dots-six-vertical.svg';
import { $isListItemNode, $isListNode, type ListItemNode } from '@lexical/list';
import { $getNearestNodeFromDOMNode } from 'lexical';
import {
  createEffect,
  createSignal,
  onCleanup,
  Show,
  useContext,
} from 'solid-js';
import type { SetStoreFunction, Store } from 'solid-js/store';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import {
  $collectNestedGroup,
  DRAG_DATA_FORMAT,
  type DraggableBlockState,
} from '../../plugins/draggable-block/draggableBlockPlugin';
import { FOLDABLE_HEADING_ATTRIBUTE } from '../../plugins/heading-folds';

const HANDLE_SIZE = 20;
const HANDLE_GAP = 4;

/** The pointer rests on the drag handle of `block`. */
export type BlockHandleHover = {
  block: HTMLElement;
  /** The handle's box, in viewport pixels. */
  handle: DOMRect;
};

export function DraggableBlockMenu(props: {
  state: Store<DraggableBlockState>;
  setState: SetStoreFunction<DraggableBlockState>;
  active: boolean;
  /** Called with the hovered handle, and with null when the hover ends. */
  onHandleHover?: (hover: BlockHandleHover | null) => void;
}) {
  const lexicalWrapper = useContext(LexicalWrapperContext);
  const editor = () => lexicalWrapper?.editor;
  const [handleHovered, setHandleHovered] = createSignal(false);

  const handlePosition = () => {
    const elem = props.state.hoveredElement;
    if (!elem) return null;

    const rect = elem.getBoundingClientRect();
    const root = editor()?.getRootElement();
    if (!root) return null;
    const rootRect = root.getBoundingClientRect();

    const effectiveHeight = Math.min(rect.height, 24);
    // A heading's fold control takes the gutter column next to the text, and
    // the handle steps one column out. A gutter too narrow for both (a narrow
    // pane) keeps the fold control, and the heading shows no drag handle.
    const foldable = elem.hasAttribute(FOLDABLE_HEADING_ATTRIBUTE);
    const columns = foldable ? 2 : 1;
    const gutterLeft =
      getScrollParentElement(root)?.getBoundingClientRect().left ?? 0;
    if (foldable && rootRect.left - gutterLeft < 2 * (HANDLE_SIZE + HANDLE_GAP))
      return null;

    return {
      top: rect.top + (effectiveHeight - HANDLE_SIZE) / 2,
      left: rootRect.left - columns * (HANDLE_SIZE + HANDLE_GAP),
    };
  };

  const targetLinePosition = () => {
    const elem = props.state.targetElement;
    const position = props.state.targetPosition;
    if (!elem || !position) return null;

    const rect = elem.getBoundingClientRect();
    const rootRect = editor()?.getRootElement()?.getBoundingClientRect();
    if (!rootRect) return null;

    const padding = 4;
    return {
      top: position === 'before' ? rect.top - padding : rect.bottom + padding,
      left: rootRect.left,
      width: rootRect.width,
    };
  };

  // Edits move blocks under a still pointer; each one re-checks the hover.
  const [docVersion, setDocVersion] = createSignal(0);
  createEffect(() => {
    const ed = editor();
    if (!ed || !props.onHandleHover) return;
    // Lexical calls an update listener's return value as its cleanup, so
    // the listener must return nothing.
    onCleanup(
      ed.registerUpdateListener(() => {
        setDocVersion((v) => v + 1);
      })
    );
  });

  let reported: { block: HTMLElement; top: number } | null = null;
  createEffect(() => {
    docVersion();
    const block = props.state.hoveredElement;
    const position = handlePosition();
    if (
      !props.onHandleHover ||
      !props.active ||
      !handleHovered() ||
      props.state.isDragging ||
      !block ||
      !position
    ) {
      reported = null;
      props.onHandleHover?.(null);
      return;
    }
    // A block that an edit removed or moved has left its handle: end the
    // hover rather than name the block now beside it.
    if (
      reported &&
      reported.block === block &&
      (!block.isConnected || Math.abs(reported.top - position.top) > 0.5)
    ) {
      setHandleHovered(false);
      return;
    }
    reported = { block, top: position.top };
    props.onHandleHover({
      block,
      handle: new DOMRect(
        position.left,
        position.top,
        HANDLE_SIZE,
        HANDLE_SIZE
      ),
    });
  });

  function onDragStart(event: DragEvent) {
    const elem = props.state.hoveredElement;
    const ed = editor();
    if (!elem || !event.dataTransfer || !ed) return;

    let nodeKey = '';
    let dragImageElem: HTMLElement = elem;
    // Elements to temporarily hide so the parent list can be used as drag
    // image showing only the dragged group.
    let hideElems: HTMLElement[] = [];
    let listElemForImage: HTMLElement | null = null;

    ed.read(() => {
      const node = $getNearestNodeFromDOMNode(elem);
      if (!node) return;

      if ($isListItemNode(node)) {
        const parent = node.getParent();

        // First item of a list → drag the entire list.
        if (parent && $isListNode(parent) && parent.getFirstChild() === node) {
          nodeKey = parent.getKey();
          const le = ed.getElementByKey(nodeKey);
          if (le) dragImageElem = le;
          return;
        }

        // Non-first item with nested children: figure out which sibling
        // <li>s to temporarily hide so the parent list preview only shows
        // the dragged group.
        if (parent && $isListNode(parent)) {
          const group = $collectNestedGroup(node as ListItemNode);
          if (group.length > 1) {
            const groupKeys = new Set(group.map((n) => n.getKey()));
            for (const child of parent.getChildren()) {
              if (!groupKeys.has(child.getKey())) {
                const el = ed.getElementByKey(child.getKey());
                if (el) hideElems.push(el);
              }
            }
            listElemForImage = ed.getElementByKey(parent.getKey());
          }
        }
      }

      nodeKey = node.getKey();
    });

    if (!nodeKey) return;

    event.dataTransfer.effectAllowed = 'move';

    if (hideElems.length > 0 && listElemForImage) {
      const listImg: HTMLElement = listElemForImage;
      // Temporarily hide non-group siblings so the parent list element
      // only shows the items being dragged.  The browser captures the
      // drag image snapshot synchronously, so restoring in setTimeout is
      // safe.
      for (const el of hideElems) el.style.display = 'none';
      listImg.style.transform = 'translateZ(0)';
      event.dataTransfer.setDragImage(listImg, 0, 0);
      setTimeout(() => {
        for (const el of hideElems) el.style.display = '';
        listImg.style.transform = '';
      });
    } else {
      const { transform } = dragImageElem.style;
      dragImageElem.style.transform = 'translateZ(0)';
      event.dataTransfer.setDragImage(dragImageElem, 0, 0);
      setTimeout(() => {
        dragImageElem.style.transform = transform;
      });
    }

    event.dataTransfer.setData(DRAG_DATA_FORMAT, nodeKey);
    props.setState({ isDragging: true });
  }

  function onDragEnd() {
    props.setState({
      isDragging: false,
      targetElement: null,
      targetPosition: null,
      hoveredElement: null,
    });
  }

  return (
    <Show when={props.active}>
      <ScopedPortal scope="block">
        <div
          class="draggable-block-menu fixed z-user-highlight flex items-center justify-center cursor-grab rounded transition-opacity duration-100"
          classList={{
            'opacity-0 pointer-events-none': !handlePosition(),
            'opacity-100': !!handlePosition(),
          }}
          style={{
            top: (handlePosition()?.top ?? -9999) + 'px',
            left: (handlePosition()?.left ?? -9999) + 'px',
            width: HANDLE_SIZE + 'px',
            height: HANDLE_SIZE + 'px',
          }}
          draggable={!!handlePosition()}
          onDragStart={onDragStart}
          onDragEnd={onDragEnd}
          onPointerEnter={() => setHandleHovered(true)}
          onPointerLeave={() => setHandleHovered(false)}
          onPointerDown={() => setHandleHovered(false)}
        >
          <Dots
            class="size-5 text-ink-extra-muted opacity-50 pointer-events-none bg-
          [yellow]"
          />
        </div>

        <Show when={props.state.isDragging && targetLinePosition()}>
          {(pos) => (
            <div
              class="fixed bg-accent/60 pointer-events-none rounded-full ring-6 ring-accent/10"
              style={{
                top: pos().top - 1 + 'px',
                left: pos().left + 'px',
                width: pos().width + 'px',
                height: '2px',
              }}
            />
          )}
        </Show>
      </ScopedPortal>
    </Show>
  );
}
