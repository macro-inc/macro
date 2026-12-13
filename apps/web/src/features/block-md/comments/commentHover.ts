import type { LexicalEditor } from 'lexical';
import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';
import type { MarkId, MarkStore } from './commentType';

/** Matches `.md-mark.comment.hovered` in the editor styles. */
export const HOVERED_MARK_CLASS = 'hovered';
/**
 * Set beside `HOVERED_MARK_CLASS`, so editor styles for a hovered anchor that
 * is not a mark (a whole block) never match a `hovered` class that came in
 * with pasted or imported markup.
 */
export const HOVERED_ANCHOR_CLASS = 'md-comment-hovered';

/**
 * The comment mark drawn by `element` or its nearest mark ancestor. Marks
 * without a margin card are skipped; an overlap belongs to every mark it
 * draws, so the first one with a card wins.
 */
export function markIdAt(
  element: EventTarget | null,
  marks: MarkStore,
  hasCard: (markId: MarkId) => boolean
): MarkId | null {
  if (!(element instanceof Element)) return null;
  let markElement = element.closest('mark.comment');
  while (markElement) {
    for (const mark of Object.values(marks)) {
      if (!mark || !hasCard(mark.id)) continue;
      if (Object.values(mark.markNodes).includes(markElement as HTMLElement))
        return mark.id;
    }
    markElement = markElement.parentElement?.closest('mark.comment') ?? null;
  }
  return null;
}

/**
 * Links a comment's mark and its margin card on hover: pointing at either
 * marks the other. The card reads `hoveredMarkId`; the mark gets
 * `HOVERED_MARK_CLASS` on every element that draws it.
 */
export function createCommentHover(options: {
  editor: Accessor<LexicalEditor | undefined>;
  marks: Accessor<MarkStore>;
  hasCard: (markId: MarkId) => boolean;
  enabled: Accessor<boolean>;
}) {
  const [hoveredMarkId, setHoveredMarkId] = createSignal<MarkId | null>(null);

  const markAt = (target: EventTarget | null) =>
    markIdAt(target, options.marks(), options.hasCard);

  // Delegated on the editor root so marks Lexical recreates need no wiring.
  createEffect(() => {
    const editor = options.editor();
    if (!editor || !options.enabled()) return;
    const onOver = (event: PointerEvent) =>
      setHoveredMarkId(markAt(event.target));
    const onOut = (event: PointerEvent) =>
      setHoveredMarkId(markAt(event.relatedTarget));
    let root: HTMLElement | null = null;
    const detach = () => {
      root?.removeEventListener('pointerover', onOver);
      root?.removeEventListener('pointerout', onOut);
    };
    const unregister = editor.registerRootListener((next) => {
      detach();
      root = next;
      root?.addEventListener('pointerover', onOver);
      root?.addEventListener('pointerout', onOut);
    });
    onCleanup(() => {
      unregister();
      detach();
      setHoveredMarkId(null);
    });
  });

  createEffect(() => {
    const markId = hoveredMarkId();
    if (!markId) return;
    const elements = Object.values(options.marks()[markId]?.markNodes ?? {});
    for (const element of elements)
      element?.classList.add(HOVERED_MARK_CLASS, HOVERED_ANCHOR_CLASS);
    onCleanup(() => {
      for (const element of elements)
        element?.classList.remove(HOVERED_MARK_CLASS, HOVERED_ANCHOR_CLASS);
    });
  });

  return {
    hoveredMarkId,
    /** Card pointer handlers: enter with the card's mark, leave with null. */
    setHoveredMarkId: (markId: MarkId | null) => {
      if (options.enabled()) setHoveredMarkId(markId);
    },
    /** Clears the hover if it belongs to `markId`, as its card unmounts. */
    release: (markId: MarkId) => {
      if (hoveredMarkId() === markId) setHoveredMarkId(null);
    },
  };
}
