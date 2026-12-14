import { copyLink } from '@app/features/block-md/util/copyLink';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { useMaybeBlockId, useMaybeBlockName } from '@core/block';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { toast } from '@core/component/Toast/Toast';
import { ENABLE_MARKDOWN_COMMENTS } from '@core/constant/featureFlags';
import { IS_MAC } from '@core/constant/isMac';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { getScrollParentElement } from '@core/util/scrollParent';
import ArrowsClockwise from '@icon/system/regular/arrows-clockwise.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import ChatTeardrop from '@icon/system/regular/chat-teardrop.svg';
import CodeBlock from '@icon/system/regular/code-block.svg';
import Copy from '@icon/system/regular/copy.svg';
import Dots from '@icon/system/regular/dots-six-vertical.svg';
import Info from '@icon/system/regular/info.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import ListBullets from '@icon/system/regular/list-bullets.svg';
import ListChecks from '@icon/system/regular/list-checks.svg';
import ListNumbers from '@icon/system/regular/list-numbers.svg';
import Quote from '@icon/system/regular/quotes.svg';
import TextH1 from '@icon/system/regular/text-h-one.svg';
import TextH3 from '@icon/system/regular/text-h-three.svg';
import TextH2 from '@icon/system/regular/text-h-two.svg';
import TextT from '@icon/system/regular/text-t.svg';
import Trash from '@icon/system/regular/trash-simple.svg';
import { CodeNode } from '@lexical/code';
import { $isListItemNode, $isListNode, ListNode } from '@lexical/list';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import {
  $getId,
  CalloutNode,
  CommentNode,
  DetailsNode,
} from '@macro-inc/lexical-core';
import { Button, Dropdown, Hotkey, SingleSelectCheck } from '@ui';
import {
  $getNearestNodeFromDOMNode,
  $getSelection,
  $setSelection,
  HISTORY_PUSH_TAG,
  type LexicalEditor,
  type LexicalNode,
  ParagraphNode,
  SKIP_DOM_SELECTION_TAG,
} from 'lexical';
import {
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  onCleanup,
  Show,
  useContext,
} from 'solid-js';
import type { SetStoreFunction, Store } from 'solid-js/store';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import {
  COMMENT_ON_BLOCK_COMMAND,
  CREATE_DRAFT_COMMENT_COMMAND,
} from '../../plugins/comments/commentPlugin';
import {
  $canTransformMenuBlock,
  $collectNestedGroup,
  $deleteMenuBlocks,
  $duplicateMenuBlocks,
  $getBlockMenuKeys,
  $getMenuBlocks,
  $getMenuBlockTransform,
  $getWholeBlockTextRange,
  $isTextMenuBlock,
  $transformMenuBlocks,
} from '../../plugins/draggable-block/blockMenuActions';
import {
  DRAG_DATA_FORMAT,
  type DraggableBlockState,
} from '../../plugins/draggable-block/draggableBlockPlugin';
import { FOLDABLE_HEADING_ATTRIBUTE } from '../../plugins/heading-folds';
import {
  $getLocationUrl,
  serializePersistentLocation,
} from '../../plugins/location/locationPlugin';

const HANDLE_SIZE = 24;
const HANDLE_GAP = 4;
const CLICK_DISTANCE = 4;

/**
 * Centers the handle on the block's first line of text, below any padding
 * (callouts, code blocks), so it lines up with a heading's fold control. A
 * block shorter than one line (a rule) centers it on the whole block.
 */
function handleTop(elem: HTMLElement, rect: DOMRect) {
  const style = getComputedStyle(elem);
  const inset =
    (parseFloat(style.paddingTop) || 0) +
    (parseFloat(style.borderTopWidth) || 0);
  const lineHeight =
    parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.2 || 0;
  if (!lineHeight || inset + lineHeight > rect.height) {
    return rect.top + (Math.min(rect.height, HANDLE_SIZE) - HANDLE_SIZE) / 2;
  }
  return rect.top + inset + (lineHeight - HANDLE_SIZE) / 2;
}

const TRANSFORMS = [
  {
    labelKey: 'markdownEditor.normalText',
    icon: TextT,
    key: 'paragraph',
    dependencies: [ParagraphNode],
  },
  {
    labelKey: 'markdownEditor.heading1',
    icon: TextH1,
    key: 'heading1',
    dependencies: [HeadingNode],
  },
  {
    labelKey: 'markdownEditor.heading2',
    icon: TextH2,
    key: 'heading2',
    dependencies: [HeadingNode],
  },
  {
    labelKey: 'markdownEditor.heading3',
    icon: TextH3,
    key: 'heading3',
    dependencies: [HeadingNode],
  },
  {
    labelKey: 'markdownEditor.quote',
    icon: Quote,
    key: 'quote',
    dependencies: [QuoteNode],
  },
  {
    labelKey: 'markdownEditor.callout',
    icon: Info,
    key: 'callout',
    dependencies: [CalloutNode],
  },
  {
    labelKey: 'markdownEditor.code',
    icon: CodeBlock,
    key: 'code',
    dependencies: [CodeNode],
  },
  {
    labelKey: 'markdownEditor.bulletList',
    icon: ListBullets,
    key: 'list-bullet',
    dependencies: [ListNode],
  },
  {
    labelKey: 'markdownEditor.numberedList',
    icon: ListNumbers,
    key: 'list-number',
    dependencies: [ListNode],
  },
  {
    labelKey: 'markdownEditor.checklist',
    icon: ListChecks,
    key: 'list-check',
    dependencies: [ListNode],
  },
  {
    labelKey: 'markdownEditor.toggle',
    icon: CaretRight,
    key: 'toggle',
    dependencies: [DetailsNode],
  },
] as const;

function $getBlockLink(blocks: LexicalNode[], blockId: string) {
  const previous = $getSelection();
  try {
    const range = blocks.every($isTextMenuBlock)
      ? $getWholeBlockTextRange(blocks)
      : null;
    $setSelection(range);
    const url = $getLocationUrl('md', blockId);
    if (range) return url;

    // Decorators have no text range. Their persistent node IDs can still be
    // resolved by the same location command to scroll to the block.
    const anchor = $getId(blocks[0]);
    const focus = $getId(blocks[blocks.length - 1]);
    if (!anchor || !focus) return url;
    const location = new URL(url);
    location.searchParams.set(
      'location',
      serializePersistentLocation({
        type: 'persistent',
        anchor: { id: anchor, offset: 0 },
        focus: { id: focus, offset: 0 },
      })
    );
    return location.toString();
  } finally {
    $setSelection(previous);
  }
}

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
  const blockId = useMaybeBlockId();
  const blockName = useMaybeBlockName();
  const menuId = createUniqueId();
  const menuOpen = () => props.active && props.state.menuKeys !== null;
  const [layoutVersion, refreshLayout] = createSignal(0);
  let pointerStart: { x: number; y: number } | undefined;
  let pointerMoved = false;
  let pressedTarget: ReturnType<typeof getHandleTarget>;
  let restoreFocus = false;
  let handle: HTMLButtonElement | undefined;
  let menuContent: HTMLElement | undefined;
  let submenuContent: HTMLElement | undefined;

  const menuElement = () => {
    const key = props.state.menuAnchorKey;
    return key ? editor()?.getElementByKey(key) : null;
  };

  const transforms = createMemo(() => {
    const ed = editor();
    const keys = props.state.menuKeys;
    if (!ed || !keys) return [];
    return ed.getEditorState().read(() => {
      const blocks = $getMenuBlocks(keys);
      if (blocks.length !== keys.length) return [];
      return TRANSFORMS.filter(
        (entry) =>
          ed.hasNodes([...entry.dependencies]) &&
          blocks.every((block) => $canTransformMenuBlock(block, entry.key))
      );
    });
  });

  // The block type to check in Turn into, when every block shares one.
  const currentTransform = createMemo(() => {
    const ed = editor();
    const keys = props.state.menuKeys;
    if (!ed || !keys) return null;
    return ed.getEditorState().read(() => {
      const types = new Set($getMenuBlocks(keys).map($getMenuBlockTransform));
      return types.size === 1 ? [...types][0] : null;
    });
  });

  const canComment = createMemo(() => {
    const ed = editor();
    const keys = props.state.menuKeys;
    if (
      !ENABLE_MARKDOWN_COMMENTS ||
      (blockName && blockName !== 'md') ||
      !ed?.hasNode(CommentNode) ||
      !keys
    )
      return false;
    return ed.getEditorState().read(() => {
      const blocks = $getMenuBlocks(keys);
      if (blocks.length !== keys.length) return false;
      // One block with a durable id takes a comment on the whole block,
      // text or not; several blocks share a comment on their text.
      if (blocks.length === 1 && $getId(blocks[0])) return true;
      if (!blocks.every($isTextMenuBlock)) return false;
      return !!$getWholeBlockTextRange(blocks)?.getTextContent().trim();
    });
  });

  createEffect(() => {
    if (!menuOpen()) return;
    const ed = editor();
    const keys = props.state.menuKeys;
    if (!ed || !keys) return;

    const highlighted = new Set<HTMLElement>();
    const highlight = () => {
      if (
        ed
          .getEditorState()
          .read(() => $getMenuBlocks(keys).length !== keys.length)
      ) {
        invalidateMenu();
        return;
      }
      const next = new Set(
        keys.flatMap((key) => {
          const element = ed.getElementByKey(key);
          return element ? [element] : [];
        })
      );
      for (const element of highlighted) {
        if (!next.has(element)) {
          element.classList.remove('md-block-menu-selected');
          highlighted.delete(element);
        }
      }
      for (const element of next) {
        element.classList.add('md-block-menu-selected');
        highlighted.add(element);
      }
      if (next.size !== keys.length) invalidateMenu();
    };
    const updatePosition = () => {
      const root = ed.getRootElement();
      const block = menuElement();
      if (!root || !block || !root.contains(block)) {
        invalidateMenu();
        return;
      }

      const rect = block.getBoundingClientRect();
      const viewport = getScrollParentElement(root)?.getBoundingClientRect();
      const top = Math.max(0, viewport?.top ?? 0);
      const bottom = Math.min(window.innerHeight, viewport?.bottom ?? Infinity);
      if (rect.bottom <= top || rect.top >= bottom) {
        invalidateMenu();
        return;
      }
      refreshLayout((version) => version + 1);
    };
    highlight();
    updatePosition();
    const unregister = ed.registerUpdateListener(() => {
      highlight();
      if (menuOpen()) updatePosition();
    });
    window.addEventListener('scroll', updatePosition, {
      capture: true,
      passive: true,
    });
    window.addEventListener('resize', updatePosition);
    onCleanup(() => {
      unregister();
      window.removeEventListener('scroll', updatePosition, true);
      window.removeEventListener('resize', updatePosition);
      for (const element of highlighted) {
        element.classList.remove('md-block-menu-selected');
      }
    });
  });

  const handlePosition = createMemo(() => {
    layoutVersion();
    const elem = menuOpen() ? menuElement() : props.state.hoveredElement;
    const root = editor()?.getRootElement();
    if (!elem || !root?.contains(elem)) return null;
    const rect = elem.getBoundingClientRect();
    const rootRect = root.getBoundingClientRect();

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
      top: handleTop(elem, rect),
      left: Math.max(
        gutterLeft,
        rootRect.left - columns * (HANDLE_SIZE + HANDLE_GAP)
      ),
    };
  });

  const anchorRect = createMemo(() => {
    const position = handlePosition();
    const rect = position
      ? {
          x: position.left,
          y: position.top,
          width: HANDLE_SIZE,
          height: HANDLE_SIZE,
        }
      : menuElement()?.getBoundingClientRect();
    return () => rect;
  });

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

  function closeMenu() {
    props.setState({ menuKeys: null, menuAnchorKey: null });
  }

  function menuOwnsFocus(element: Element | null) {
    return (
      (handle !== undefined && element === handle) ||
      menuContent?.contains(element) ||
      submenuContent?.contains(element)
    );
  }

  function invalidateMenu() {
    if (menuOwnsFocus(document.activeElement)) restoreFocus = true;
    closeMenu();
  }

  function getHandleTarget() {
    const ed = editor();
    const elem = props.state.hoveredElement;
    if (!ed?.isEditable() || !elem) return undefined;
    return ed.read(() => {
      const node = $getNearestNodeFromDOMNode(elem);
      if (node)
        return { keys: $getBlockMenuKeys(ed, node), anchorKey: node.getKey() };
    });
  }

  function selectHandle(target: ReturnType<typeof getHandleTarget>) {
    if (pointerMoved || props.state.isDragging) return;
    if (menuOpen()) {
      restoreFocus = true;
      closeMenu();
      return;
    }
    if (target?.keys.length) {
      props.setState({
        menuKeys: target.keys,
        menuAnchorKey: target.anchorKey,
      });
    }
  }

  function editBlocks(
    action: string,
    $edit: (editor: LexicalEditor, blocks: LexicalNode[]) => void,
    restoreEditorFocus = true
  ) {
    const ed = editor();
    const keys = props.state.menuKeys;
    if (!ed?.isEditable() || !keys) return;

    restoreFocus = restoreEditorFocus;
    const interaction = beginInteraction(`document.block_menu.${action}`, {
      attributes: {
        ...(blockId && { 'document.id': blockId }),
        'document.block_count': keys.length,
      },
    });
    try {
      ed.update(
        () => {
          const blocks = $getMenuBlocks(keys);
          if (blocks.length === keys.length) $edit(ed, blocks);
        },
        { discrete: true, tag: [HISTORY_PUSH_TAG, SKIP_DOM_SELECTION_TAG] }
      );
    } finally {
      closeMenu();
      interaction.end();
    }
  }

  function duplicateBlocks() {
    editBlocks('duplicate', (_ed, blocks) => $duplicateMenuBlocks(blocks));
  }

  function deleteBlocks() {
    editBlocks('delete', (_ed, blocks) => $deleteMenuBlocks(blocks));
  }

  // The shortcuts the menu shows beside Duplicate and Delete. Keys pressed in
  // Turn into (a portal whose events still bubble here) never edit blocks.
  function onMenuKeyDown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.altKey || event.shiftKey) return;
    if (event.target instanceof Node && submenuContent?.contains(event.target))
      return;
    const mod = IS_MAC ? event.metaKey : event.ctrlKey;
    if (mod && event.key.toLowerCase() === 'd') {
      event.preventDefault();
      duplicateBlocks();
    } else if (
      !mod &&
      !event.metaKey &&
      !event.ctrlKey &&
      (event.key === 'Backspace' || event.key === 'Delete')
    ) {
      event.preventDefault();
      deleteBlocks();
    }
  }

  function copyBlockLink() {
    editBlocks('copy_link', (_ed, blocks) => {
      fireAndForget(
        copyLink($getBlockLink(blocks, blockId ?? '')),
        'markdown-editor'
      );
    });
  }

  function commentOnBlocks() {
    editBlocks(
      'comment',
      (ed, blocks) => {
        if (
          blocks.length === 1 &&
          ed.dispatchCommand(COMMENT_ON_BLOCK_COMMAND, blocks[0].getKey())
        )
          return;
        const range = $getWholeBlockTextRange(blocks);
        if (range) $setSelection(range);
        if (
          !range ||
          !ed.dispatchCommand(CREATE_DRAFT_COMMENT_COMMAND, undefined)
        ) {
          toast.failure(t('markdownEditor.commentStartFailed'));
          restoreFocus = true;
        }
      },
      false
    );
  }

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
      menuOpen() ||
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
    if (!elem || !event.dataTransfer || !ed || menuOpen()) {
      event.preventDefault();
      return;
    }
    pointerMoved = true;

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
          const group = $collectNestedGroup(node);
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
        <Dropdown
          open={menuOpen()}
          onOpenChange={(open) => {
            if (!open) closeMenu();
          }}
          getAnchorRect={anchorRect()}
          placement="bottom-start"
          shift={HANDLE_SIZE / 2}
          modal={false}
        >
          <Button
            ref={handle}
            variant="ghost"
            size="icon-xs"
            aria-label={t('markdownEditor.blockActions')}
            tooltip={{
              content: t('markdownEditor.blockActions'),
              shortcut: 'meta+/',
              // Opens into the gutter so it never covers the text beside
              // the handle.
              placement: 'bottom-end',
              disabled: menuOpen() || props.state.isDragging,
            }}
            aria-haspopup="menu"
            aria-expanded={menuOpen()}
            aria-controls={menuOpen() ? menuId : undefined}
            aria-keyshortcuts={IS_MAC ? 'Meta+/' : 'Control+/'}
            tabIndex={-1}
            class="draggable-block-menu fixed z-user-highlight cursor-grab"
            hidden={!handlePosition()}
            style={{
              top: `${handlePosition()?.top ?? 0}px`,
              left: `${handlePosition()?.left ?? 0}px`,
            }}
            draggable={!!handlePosition() && !menuOpen() && !isTouchDevice()}
            onPointerEnter={() => setHandleHovered(true)}
            onPointerLeave={() => setHandleHovered(false)}
            onPointerDown={(event: PointerEvent) => {
              setHandleHovered(false);
              pointerStart = { x: event.clientX, y: event.clientY };
              pointerMoved = false;
              // A mouse press can move focus to the button before click.
              pressedTarget = getHandleTarget();
              if (event.pointerType === 'touch') event.preventDefault();
            }}
            onMouseDown={(event: MouseEvent) => {
              if (isTouchDevice()) event.preventDefault();
            }}
            onPointerMove={(event: PointerEvent) => {
              if (
                pointerStart &&
                Math.hypot(
                  event.clientX - pointerStart.x,
                  event.clientY - pointerStart.y
                ) > CLICK_DISTANCE
              ) {
                pointerMoved = true;
              }
            }}
            onPointerCancel={() => {
              pointerMoved = true;
            }}
            onClick={(event: MouseEvent) => {
              if (
                pointerStart &&
                Math.hypot(
                  event.clientX - pointerStart.x,
                  event.clientY - pointerStart.y
                ) > CLICK_DISTANCE
              )
                pointerMoved = true;
              pointerStart = undefined;
              selectHandle(pressedTarget ?? getHandleTarget());
              pressedTarget = undefined;
            }}
            onDragStart={onDragStart}
            onDragEnd={onDragEnd}
          >
            <Dots
              class="size-4 text-ink-extra-muted pointer-events-none"
              aria-hidden="true"
            />
          </Button>

          <Dropdown.Content
            id={menuId}
            ref={menuContent}
            aria-label={t('markdownEditor.blockActions')}
            class="min-w-[230px] max-w-[min(22rem,calc(100vw-1rem))]"
            onKeyDown={onMenuKeyDown}
            onEscapeKeyDown={() => {
              restoreFocus = true;
            }}
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              const focus = document.activeElement;
              if (
                restoreFocus &&
                !menuOpen() &&
                (focus === document.body || menuOwnsFocus(focus))
              ) {
                editor()?.focus();
              }
              restoreFocus = false;
            }}
          >
            <Dropdown.GroupFrame>
              <Show when={transforms().length}>
                {/* On a narrow page there is no room beside the menu, so the
                    submenu slides over it instead of running off screen. */}
                <Dropdown.Sub overlap>
                  <Dropdown.SubTrigger>
                    <ArrowsClockwise
                      class="size-4 shrink-0"
                      aria-hidden="true"
                    />
                    <span class="flex-1 truncate">
                      {t('markdownEditor.turnInto')}
                    </span>
                    <CaretRight
                      class="size-3 shrink-0 text-ink-extra-muted"
                      aria-hidden="true"
                    />
                  </Dropdown.SubTrigger>
                  <Dropdown.SubContent ref={submenuContent}>
                    <Dropdown.GroupFrame>
                      <For each={transforms()}>
                        {(entry) => (
                          <Dropdown.Item
                            role="menuitemradio"
                            aria-checked={currentTransform() === entry.key}
                            onSelect={() =>
                              editBlocks('transform', (ed, blocks) =>
                                $transformMenuBlocks(ed, blocks, entry.key)
                              )
                            }
                          >
                            <entry.icon
                              class="size-4 shrink-0"
                              aria-hidden="true"
                            />
                            <span class="flex-1 truncate">
                              {t(entry.labelKey)}
                            </span>
                            <SingleSelectCheck
                              active={currentTransform() === entry.key}
                            />
                          </Dropdown.Item>
                        )}
                      </For>
                    </Dropdown.GroupFrame>
                  </Dropdown.SubContent>
                </Dropdown.Sub>
              </Show>
              <Dropdown.Item onSelect={duplicateBlocks}>
                <Copy class="size-4 shrink-0" aria-hidden="true" />
                <span class="flex-1 truncate">
                  {t('markdownEditor.duplicateBlock')}
                </span>
                <Hotkey shortcut="cmd+d" theme="subtle" />
              </Dropdown.Item>
              <Show when={!blockName || blockName === 'md'}>
                <Dropdown.Item onSelect={copyBlockLink}>
                  <LinkIcon class="size-4 shrink-0" aria-hidden="true" />
                  <span class="flex-1 truncate">
                    {t('markdownEditor.copyLinkToBlock')}
                  </span>
                </Dropdown.Item>
              </Show>
              <Show when={canComment()}>
                <Dropdown.Item onSelect={commentOnBlocks}>
                  <ChatTeardrop class="size-4 shrink-0" aria-hidden="true" />
                  <span class="flex-1 truncate">
                    {t('markdownEditor.commentOnBlock')}
                  </span>
                </Dropdown.Item>
              </Show>
            </Dropdown.GroupFrame>
            <Dropdown.GroupFrame>
              <Dropdown.Item
                class="text-failure-ink data-highlighted:text-failure-ink"
                onSelect={deleteBlocks}
              >
                <Trash class="size-4 shrink-0" aria-hidden="true" />
                <span class="flex-1 truncate">
                  {t('markdownEditor.deleteBlock')}
                </span>
                <Hotkey shortcut="backspace" theme="subtle" />
              </Dropdown.Item>
            </Dropdown.GroupFrame>
          </Dropdown.Content>
        </Dropdown>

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
