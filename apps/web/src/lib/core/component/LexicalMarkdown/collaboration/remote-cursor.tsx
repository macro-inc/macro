import { usePaneLive } from '@components/app/split-layout/pane-activity';
import { DEV_MODE_ENV } from '@core/constant/featureFlags';
import { idToEmail } from '@core/user';
import { createDOMRange, createRectsFromDOMRange } from '@lexical/selection';
import {
  type Awareness,
  isAwarenessWithSelection,
  type PeerAwareness,
} from '@macro-inc/collaboration/collab/awareness';
import type { LoroManager } from '@macro-inc/collaboration/collab/manager';
import type { NodeIdMappings } from '@macro-inc/lexical-core';
import { cn } from '@ui';
import { $getNodeByKey, $isTextNode, type LexicalEditor } from 'lexical';
import {
  type Accessor,
  createEffect,
  createSignal,
  type JSXElement,
  on,
  type Setter,
  untrack,
} from 'solid-js';
import { For, Portal } from 'solid-js/web';
import type { FloatingStyle } from '../plugins/find-and-replace';
import { $cursorToLexicalPoint } from './cursor';
import type { LexicalSelectionAwareness } from './LexicalAwareness';

const warn = (...args: any[]) => {
  if (DEV_MODE_ENV) {
    console.warn('Remote cursors:', ...args);
  }
};

const SMALLEST_RECT_WIDTH = 1.5;
const SMALLEST_SELECTION_WIDTH = 5;

type RemoteCursorWithStyle = {
  user: string | undefined;
  style: FloatingStyle[];
};

/** Processes the remote cursor updates and returns a list of RemoteCursorWithStyle */
function $processRemoteCursorUpdates(
  editor: LexicalEditor,
  loroManager: LoroManager,
  mapping: NodeIdMappings,
  awarenessState: PeerAwareness<LexicalSelectionAwareness | undefined>[]
): RemoteCursorWithStyle[] {
  const rootEditorRect = editor.getRootElement()?.getBoundingClientRect();
  return awarenessState
    .map((awareness) => {
      const user = awareness.user.userId ?? 'Anonymous';
      if (isAwarenessWithSelection(awareness)) {
        const cursorStyle = awareness.selection
          ? $getRemoteCursorStyle(
              loroManager,
              editor,
              mapping,
              awareness,
              rootEditorRect
            )
          : undefined;
        return {
          user,
          style: cursorStyle,
        };
      }

      return undefined;
    })
    .filter(
      (cursor) => cursor?.style && cursor?.style?.length > 0
    ) as RemoteCursorWithStyle[];
}

/** Converts a given awareness state into a RemoteCursorWithStyle
 *
 * @param loroDoc - The LoroDoc instance
 * @param mapping - The LoroNodeMapping instance
 * @param peerAwareness - The awareness state of the peer(user)
 * @returns The RemoteCursorWithStyle
 */
function $getRemoteCursorStyle(
  loroManager: LoroManager,
  editor: LexicalEditor,
  mapping: NodeIdMappings,
  peerAwareness: PeerAwareness<LexicalSelectionAwareness>,
  rootEditorRect: DOMRect | undefined
): FloatingStyle[] | undefined {
  const focus = peerAwareness.selection?.focus;
  const anchor = peerAwareness.selection?.anchor;

  if (!focus || !anchor) {
    warn('no focus or anchor');
    return undefined;
  }

  const anchorPoint = $cursorToLexicalPoint(
    anchor,
    loroManager,
    editor,
    mapping
  );

  const focusPoint = $cursorToLexicalPoint(focus, loroManager, editor, mapping);

  if (!anchorPoint || !focusPoint) {
    warn('no anchor or focus point', anchorPoint, focusPoint);
    return undefined;
  }

  const anchorNode = $getNodeByKey(anchorPoint.key);
  const focusNode = $getNodeByKey(focusPoint.key);

  if (!anchorNode || !focusNode) {
    warn('no anchor or focus node');
    return undefined;
  }

  let selectionRects;

  if (!$isTextNode(anchorNode) || !$isTextNode(focusNode)) {
    const spansOneNode = anchorNode === focusNode;
    const anchorElement = editor.getElementByKey(anchorNode.__key);
    const focusElement = editor.getElementByKey(focusNode.__key);

    if (!anchorElement || !focusElement || !rootEditorRect) {
      warn('could not find element for anchor or focus node');
      return undefined;
    }

    const anchorRect = anchorElement.getBoundingClientRect();
    const focusRect = focusElement.getBoundingClientRect();

    const top = Math.min(anchorRect.top, focusRect.top);
    const left = Math.min(anchorRect.left, focusRect.left);
    const bottom = Math.max(anchorRect.bottom, focusRect.bottom);

    // If the node spans multiple nodes, we move the selection to the gutter
    let offset = spansOneNode ? 0 : 10;

    selectionRects = [
      {
        height: bottom - top,
        width: SMALLEST_RECT_WIDTH,
        top: top,
        left: left - offset,
      },
    ];
  } else {
    const range = createDOMRange(
      editor,
      anchorNode,
      anchorPoint.offset,
      focusNode,
      focusPoint.offset
    );

    if (!range) {
      warn('failed to get range from anchor and focus');
      return undefined;
    }
    selectionRects = createRectsFromDOMRange(editor, range);
  }

  if (!rootEditorRect) {
    warn('failed to find the root editor rect');
    return undefined;
  }

  return selectionRects.map((rect) => {
    const top = rect.top - rootEditorRect.top;
    const left = rect.left - rootEditorRect.left;

    const height = rect.height;
    const width =
      rect.width >= SMALLEST_RECT_WIDTH ? rect.width : SMALLEST_RECT_WIDTH;

    return {
      width: `${width}px`,
      height: `${height}px`,
      transform: `translate(${left}px, ${top}px)`,
      color: peerAwareness.user.color,
    };
  });
}

type UseRemoteCursorsProps = {
  loroManager: LoroManager;
  mapping: NodeIdMappings;
  editor: LexicalEditor;
  awareness: Awareness<LexicalSelectionAwareness>;
};

type UseRemoteCursors = {
  remoteCursors: Accessor<RemoteCursorWithStyle[]>;
  setRemoteCursors: Setter<RemoteCursorWithStyle[]>;
  refreshRemoteCursors: () => void;
  RemoteCursorsOverlay: (innerProps: {
    anchorElem?: HTMLElement | undefined;
    highlightLayer?: HTMLElement | undefined;
  }) => JSXElement;
};

export function useRemoteCursors(
  props: UseRemoteCursorsProps
): UseRemoteCursors {
  const [remoteCursors, setRemoteCursors] = createSignal<
    RemoteCursorWithStyle[]
  >([]);

  // Placing a cursor reads layout; in a background tab that forces layout of
  // the hidden editor on every collaborator keystroke. Place them once on show.
  const live = usePaneLive();
  let stale = false;
  createEffect(
    on(live, (isLive) => {
      if (isLive && stale) refreshRemoteCursors();
    })
  );

  const refreshRemoteCursors = () => {
    if (!untrack(live)) {
      stale = true;
      return;
    }
    stale = false;
    const remoteCursorState = props.awareness.remote();
    if (!remoteCursorState) {
      warn("couldn't get remote cursor state");
      return;
    }
    // Not `editor.read()`: this can run inside update listeners, where `read()`
    // would commit a pending update and run every update listener again.
    const cursors = props.editor
      .getEditorState()
      .read(
        () =>
          $processRemoteCursorUpdates(
            props.editor,
            props.loroManager,
            props.mapping,
            remoteCursorState
          ),
        { editor: props.editor }
      );
    setRemoteCursors(cursors);
  };

  return {
    remoteCursors,
    setRemoteCursors,
    refreshRemoteCursors,
    RemoteCursorsOverlay: (innerProps: {
      anchorElem?: HTMLElement;
      highlightLayer?: HTMLElement;
    }) => {
      return (
        <RemoteCursorsOverlay
          anchorElem={innerProps.anchorElem}
          highlightLayer={innerProps.highlightLayer}
          editor={props.editor}
          mapping={props.mapping}
          loroManager={props.loroManager}
          awareness={props.awareness}
          remoteCursors={remoteCursors}
          setRemoteCursors={setRemoteCursors}
          refreshRemoteCursors={refreshRemoteCursors}
        />
      );
    },
  };
}

type RemoteCursorsOverlayProps = {
  anchorElem?: HTMLElement;
  highlightLayer?: HTMLElement;
  editor: LexicalEditor;
  mapping: NodeIdMappings;
  loroManager: LoroManager;
  awareness: Awareness<LexicalSelectionAwareness>;
  remoteCursors: Accessor<RemoteCursorWithStyle[]>;
  setRemoteCursors: Setter<RemoteCursorWithStyle[]>;
  refreshRemoteCursors: () => void;
};

function RemoteCursorsOverlay(props: RemoteCursorsOverlayProps) {
  const tagHideAt = new Map<string, number>();

  createEffect(
    on(
      () => props.awareness.remote(),
      () => props.refreshRemoteCursors()
    )
  );

  // Purge entries for cursors that have left so the tag resets on next appearance.
  createEffect(() => {
    const active = new Set(
      props.remoteCursors().map((c) => c.user ?? 'Anonymous')
    );
    for (const user of [...tagHideAt.keys()]) {
      if (!active.has(user)) tagHideAt.delete(user);
    }
  });

  return (
    <Portal mount={props.anchorElem}>
      <For each={props.remoteCursors()}>
        {(cursor) => {
          const userKey = cursor.user ?? 'Anonymous';
          const userName = cursor.user
            ? idToEmail(cursor.user).split('@')[0]
            : 'Anonymous';

          const startStyle = cursor.style[0];

          const overlayColor = `var(--color-${startStyle.color}, var(--color-pink))`;
          const tagName = `var(--color-${startStyle.color}, var(--color-pink))`;
          const textColor = `var(--color-surface)`;

          const userTagHeight = 20;

          // HACK: for now we ensure AI names stick around by ensuring they conform to the name pattern. We prob want to take a param instead.
          const isAI = userKey.endsWith('(AI)');

          if (!tagHideAt.has(userKey)) {
            tagHideAt.set(userKey, Date.now() + 1500);
          }
          const remaining = tagHideAt.get(userKey)! - Date.now();
          const [shouldShow, setShouldShow] = createSignal<boolean>(
            isAI || remaining > 0
          );
          if (!isAI && remaining > 0) {
            setTimeout(() => setShouldShow(false), remaining);
          }

          return (
            <>
              <Portal mount={props.highlightLayer}>
                <For each={cursor.style}>
                  {(style) => {
                    const { color: _, ...rest } = style;
                    const width = parseInt(rest.width.replace('px', ''));
                    const isSelection = width > SMALLEST_SELECTION_WIDTH;

                    return (
                      <div
                        class={cn(
                          'm-0 text-transparent absolute top-0 left-[-0.5px] pointer-events-none'
                        )}
                        id="remote-cursor"
                        style={{
                          ...rest,
                          opacity: isSelection ? 1 : 1,
                          'background-color': overlayColor,
                        }}
                      />
                    );
                  }}
                </For>
              </Portal>
              <div
                class={cn(
                  'hidden m-0 text-transparent absolute pointer-events-none px-2 rounded-xs items-center',
                  shouldShow() && 'flex'
                )}
                style={{
                  transform: startStyle?.transform,
                  top: `-${userTagHeight + 2}px`,
                  left: startStyle.width,
                  'background-color': tagName,
                  color: textColor,
                  height: `${userTagHeight}px`,
                  width: 'fit-content',
                }}
              >
                <p class="text-xs">{userName}</p>
              </div>
            </>
          );
        }}
      </For>
    </Portal>
  );
}
