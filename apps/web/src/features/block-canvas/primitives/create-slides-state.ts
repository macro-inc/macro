import {
  type ArtifactContent,
  type ArtifactItem,
  type GraphicsCommand,
  type GraphicsEditor,
  insertShapesCommand,
  layoutBounds,
  presentationOrder,
  setArtifactCommand,
  setPresentationOrderCommand,
  sortKeysBetween,
} from '@macro-inc/graphics';
import { createMemo, createSignal, onCleanup } from 'solid-js';
import {
  isSlideSource,
  SLIDE_SIZES,
  type SlideSize,
  slideDeckStyle,
  withDeckStyle,
} from '../core/slide-document';

/** Slides sit in a row on the canvas with this much room between them. */
const SLIDE_GAP = 160;

const NO_FILL = {
  fill: 'transparent',
  stroke: 'transparent',
  strokeWidth: 0,
  opacity: 1,
};

export const NEW_SLIDE_HTML = (
  id: string
) => `<section id="${id}" style="padding: 120px 160px; display: flex; flex-direction: column; justify-content: center; gap: 40px">
  <h1>Title</h1>
  <p>Double-click any text to edit it.</p>
</section>`;

const newSlideId = () => `slide-${crypto.randomUUID().slice(0, 8)}`;

const sameSlides = (a: readonly ArtifactItem[], b: readonly ArtifactItem[]) =>
  a.length === b.length && a.every((item, index) => item === b[index]);

/**
 * A deck over a canvas: its slides are the canvas's slide artifacts, in
 * presentation order. Every change is one undoable canvas operation.
 */
export function createSlidesState(editor: GraphicsEditor) {
  const [document_, setDocument] = createSignal(editor.document);
  onCleanup(editor.subscribeDocument(setDocument));

  const slides = createMemo(
    () =>
      presentationOrder(document_()).filter((item) =>
        isSlideSource(item.geometry.html)
      ),
    [],
    { equals: sameSlides }
  );

  const [currentId, setCurrentId] = createSignal<string>();
  let lastIndex = 0;
  // A peer can delete or reorder the slide on screen: stay near the same place.
  const index = createMemo(() => {
    const found = slides().findIndex((item) => item.id === currentId());
    if (found !== -1) lastIndex = found;
    return found !== -1
      ? found
      : Math.min(lastIndex, Math.max(slides().length - 1, 0));
  });
  const current = createMemo(() => slides()[index()]);

  /** The size new slides take: the deck's, else wide. */
  const size = () => {
    const first = slides()[0]?.geometry;
    return first
      ? { width: first.designWidth, height: first.designHeight }
      : SLIDE_SIZES['16:9'];
  };

  /** A command that leaves the canvas selection alone: slides have their own. */
  function run<Payload>(command: GraphicsCommand<Payload>, payload: Payload) {
    const selected = editor.getSession().selectedIds;
    editor.execute(command, payload);
    editor.selectMany(selected);
  }

  /** A sort key that places a new slide right after `after`. */
  function orderAfter(after: ArtifactItem | undefined) {
    const list = presentationOrder(editor.document);
    const at = after ? list.findIndex((item) => item.id === after.id) : -1;
    const lower = (at === -1 ? list.at(-1) : after)?.geometry.presentOrder;
    const upper = at === -1 ? undefined : list[at + 1]?.geometry.presentOrder;
    try {
      return sortKeysBetween(lower ?? null, upper ?? null, 1)[0]!;
    } catch {
      // Two slides added at once by different people can share a key.
      return sortKeysBetween(
        list.at(-1)?.geometry.presentOrder ?? null,
        null,
        1
      )[0]!;
    }
  }

  /** Where a new slide goes on the canvas: to the right of everything. */
  function placement() {
    const scene = layoutBounds(editor.document, editor.document.rootId);
    if (!scene.width && !scene.height) return { x: 0, y: 0 };

    const last = slides().at(-1);
    const row = last ? layoutBounds(editor.document, last.id) : scene;
    return { x: scene.x + scene.width + SLIDE_GAP, y: row.y };
  }

  function insert(html: string, after = current(), { width, height } = size()) {
    const id = crypto.randomUUID();
    run(insertShapesCommand, [
      {
        item: {
          id,
          type: 'artifact',
          appearance: NO_FILL,
          geometry: {
            title: '',
            html,
            width,
            height,
            designWidth: width,
            designHeight: height,
            presentOrder: orderAfter(after),
          },
        },
        point: placement(),
      },
    ]);
    setCurrentId(id);
    return id;
  }

  return {
    slides,
    index,
    current,
    size,
    select: (id: string) => setCurrentId(id),
    go(delta: number) {
      const next = slides()[index() + delta];
      if (next) setCurrentId(next.id);
    },
    add: (chosen?: SlideSize) => {
      const after = current();
      // A new slide joins the deck of the slide it follows.
      const html = withDeckStyle(
        NEW_SLIDE_HTML(newSlideId()),
        slideDeckStyle(after?.geometry.html ?? '')
      );
      // The first slide sets the deck's size.
      const first = chosen && !slides().length;
      return insert(html, after, first ? SLIDE_SIZES[chosen] : size());
    },
    duplicate(id: string) {
      const item = slides().find((slide) => slide.id === id);
      // Each slide has a frame of its own, so the copy keeps the source as it
      // is: its id and every rule that names it still match.
      if (item)
        insert(item.geometry.html, item, {
          width: item.geometry.designWidth,
          height: item.geometry.designHeight,
        });
    },
    remove(id: string) {
      const selected = editor.getSession().selectedIds;
      editor.select(id);
      editor.deleteSelection();
      editor.selectMany(selected.filter((other) => other !== id));
    },
    /**
     * Move a slide to a place in the deck, counted among slides. Artifacts that
     * are not slides keep their places in the presentation.
     */
    moveTo(id: string, to: number) {
      const ids = slides().map((item) => item.id);
      const from = ids.indexOf(id);
      if (from === -1 || to < 0 || to >= ids.length || from === to) return;

      ids.splice(from, 1);
      ids.splice(to, 0, id);
      // Each place a slide held takes the next slide in the new order.
      const slideIds = new Set(ids);
      let next = 0;
      run(setPresentationOrderCommand, {
        ids: presentationOrder(editor.document).map((item) =>
          slideIds.has(item.id) ? (ids[next++] ?? item.id) : item.id
        ),
      });
    },
    change(id: string, content: ArtifactContent) {
      run(setArtifactCommand, { id, content });
    },
  };
}
export type SlidesState = ReturnType<typeof createSlidesState>;
