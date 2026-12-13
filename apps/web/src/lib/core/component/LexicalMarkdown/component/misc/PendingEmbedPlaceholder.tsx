import type { LexicalEditor } from 'lexical';
import {
  createEffect,
  createSignal,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import { MarkdownStackingContext } from '../../constants';
import {
  PENDING_EMBED_ATTRIBUTE,
  type PendingEmbedAnchor,
  pendingEmbedPlacement,
} from '../../plugins/actions/pending-embed';

/** Matches the space `[data-pending-embed]` reserves in styles.css. */
const PLACEHOLDER_HEIGHT_PX = 72;

type Box = { top: number; left: number; width: number };

/**
 * The dashed box standing in for an embed the person is still choosing. It
 * draws over space its block reserves through a DOM-only attribute, so the
 * document itself never changes and Lexical's DOM stays its own.
 */
export function PendingEmbedPlaceholder(props: {
  editor: LexicalEditor;
  anchor: PendingEmbedAnchor;
  title: string;
  /** What the person can do now; omitted while the choice is saving. */
  hint?: string;
  /** Draws the focus ring, while the picker for it is open. */
  active: boolean;
  ref?: (element: HTMLElement) => void;
  /** A click on the placeholder, to reopen or refocus its picker. */
  onActivate: () => void;
  /** Its block was deleted, here or by a collaborator. */
  onGone: () => void;
}) {
  const [box, setBox] = createSignal<Box>();
  const [container, setContainer] = createSignal<HTMLElement>();
  const mount = props.editor.getRootElement()?.parentElement ?? undefined;
  let marked: HTMLElement | null = null;

  const measure = () => {
    const origin = container();
    if (!marked || !origin) return;
    const from = origin.getBoundingClientRect();
    const block = marked.getBoundingClientRect();
    const next = {
      top: block.bottom - from.top - PLACEHOLDER_HEIGHT_PX,
      left: block.left - from.left,
      width: block.width,
    };
    const current = box();
    if (
      current?.top !== next.top ||
      current.left !== next.left ||
      current.width !== next.width
    )
      setBox(next);
  };

  const sync = () => {
    const placement = pendingEmbedPlacement(props.editor, props.anchor);
    if (!placement) {
      props.onGone();
      return;
    }
    // Lexical can replace the block's element, e.g. when it changes type.
    const element = props.editor.getElementByKey(props.anchor.blockKey);
    if (element !== marked) {
      marked?.removeAttribute(PENDING_EMBED_ATTRIBUTE);
      marked = element;
    }
    if (marked?.getAttribute(PENDING_EMBED_ATTRIBUTE) !== placement)
      marked?.setAttribute(PENDING_EMBED_ATTRIBUTE, placement);
    measure();
  };

  // A newer pick can reuse this placeholder for another block.
  createEffect(on(() => props.anchor, sync, { defer: true }));

  onMount(() => {
    sync();
    const root = props.editor.getRootElement();
    const resize = new ResizeObserver(measure);
    if (root) resize.observe(root);
    const stopUpdates = props.editor.registerUpdateListener(sync);
    onCleanup(() => {
      stopUpdates();
      resize.disconnect();
      marked?.removeAttribute(PENDING_EMBED_ATTRIBUTE);
      marked = null;
    });
  });

  return (
    <Show when={mount}>
      {(parent) => (
        <Portal mount={parent()}>
          <div
            ref={(element) => {
              setContainer(element);
              queueMicrotask(measure);
            }}
            class="absolute top-0 left-0"
            style={{ 'z-index': MarkdownStackingContext.Accessories }}
          >
            <Show when={box()}>
              {(position) => (
                <button
                  ref={props.ref}
                  type="button"
                  aria-label={
                    props.hint ? `${props.title}. ${props.hint}` : props.title
                  }
                  // One frame: the dashed edge turns solid accent while picking.
                  class="absolute flex flex-col items-center justify-center gap-1 rounded-[10px] border bg-transparent text-center outline-offset-2 select-none"
                  classList={{
                    'border-dashed border-edge': !props.active,
                    'border-accent': props.active,
                  }}
                  style={{
                    top: `${position().top}px`,
                    left: `${position().left}px`,
                    width: `${position().width}px`,
                    height: `${PLACEHOLDER_HEIGHT_PX}px`,
                  }}
                  onPointerDown={(event) => event.preventDefault()}
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => props.onActivate()}
                >
                  <span class="text-[13px] leading-4 text-ink-muted">
                    {props.title}
                  </span>
                  <Show when={props.hint}>
                    <span class="text-xs leading-4 text-ink-extra-muted">
                      {props.hint}
                    </span>
                  </Show>
                </button>
              )}
            </Show>
          </div>
        </Portal>
      )}
    </Show>
  );
}
