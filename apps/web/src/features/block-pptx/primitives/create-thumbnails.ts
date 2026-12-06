/**
 * Slide thumbnails, rendered in the background (never ahead of the slide on
 * screen) and re-rendered when a slide's version changes. A rail that reports
 * which thumbnails are near its viewport (`setNearView`) gets only those
 * rendered; the others wait until they scroll near, and queued renders of
 * thumbnails that scrolled away are dropped.
 */

import type { SlideOutline } from '@core/pptx-engine/types';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { PresentationEngine } from '../context/pptx-editor-context';
import type { PresentationSession } from './create-presentation-session';
import type { RenderQueue } from './create-render-queue';

interface Entry {
  version: number;
  bitmap?: ImageBitmap;
  /** Pixel width it was rendered at. */
  width: number;
  pending: boolean;
}

export function createThumbnails(options: {
  engine: Pick<PresentationEngine, 'render'>;
  session: Pick<PresentationSession, 'outline' | 'slideVersion'>;
  queue: RenderQueue;
  /** Pixel width of a thumbnail (wider ones replace narrower ones). */
  width: Accessor<number>;
}) {
  const [entries, setEntries] = createSignal<ReadonlyMap<number, Entry>>(
    new Map()
  );

  /**
   * Slides a rail watches, and whether each is near its viewport. Slides no
   * rail watches (the master pane's pages) render whenever they are asked for.
   */
  const near = new Map<number, boolean>();
  const nearView = (id: number) => near.get(id) !== false;

  const update = (id: number, entry: Entry) =>
    setEntries((m) => {
      const next = new Map(m);
      const old = next.get(id);
      if (old?.bitmap && old.bitmap !== entry.bitmap) old.bitmap.close();
      next.set(id, entry);
      return next;
    });

  function request(slide: SlideOutline) {
    if (!nearView(slide.id)) return;
    const version = options.session.slideVersion(slide.id);
    const entry = entries().get(slide.id);
    const width = options.width();
    if (
      entry &&
      ((entry.version === version && entry.width >= width) || entry.pending)
    )
      return;
    // The version the bitmap on hand shows; kept when no new bitmap arrives.
    const shown = entry?.bitmap ? entry.version : -1;
    update(slide.id, {
      version,
      bitmap: entry?.bitmap,
      width: entry?.width ?? 0,
      pending: true,
    });
    const cache = entry?.bitmap ? 'stale' : 'miss';
    const wanted = () =>
      nearView(slide.id) &&
      (options.session.outline()?.slides.some((s) => s.id === slide.id) ??
        false);
    void options.queue
      .background(async () => {
        // The slide may have moved since it was queued.
        const index =
          options.session
            .outline()
            ?.slides.findIndex((s) => s.id === slide.id) ?? -1;
        if (index < 0) return undefined;
        return options.engine.render(index, width, {
          purpose: 'thumbnail',
          cache,
        });
      }, wanted)
      .then((bitmap) => {
        const current = entries().get(slide.id);
        update(slide.id, {
          // A dropped render leaves the old bitmap, which still shows `shown`.
          version: bitmap ? version : shown,
          bitmap: bitmap ?? current?.bitmap,
          width: bitmap ? width : (current?.width ?? 0),
          pending: false,
        });
        // Changed again while rendering: go round once more.
        if (options.session.slideVersion(slide.id) !== version) {
          const latest = options.session
            .outline()
            ?.slides.find((s) => s.id === slide.id);
          if (latest) request(latest);
        }
      })
      .catch(() => {
        const current = entries().get(slide.id);
        // Marked as tried at this version, so a failing render isn't retried
        // on every read.
        update(slide.id, {
          version,
          bitmap: current?.bitmap,
          width: current?.width ?? 0,
          pending: false,
        });
      });
  }

  onCleanup(() => {
    for (const e of entries().values()) e.bitmap?.close();
  });

  return {
    /**
     * Reports whether a rail's thumbnail of a slide is near its viewport;
     * `undefined` when no rail shows the slide any more.
     */
    setNearView(slideId: number, isNear: boolean | undefined) {
      if (isNear === undefined) {
        near.delete(slideId);
        return;
      }
      near.set(slideId, isNear);
      if (!isNear) return;
      const slide = options.session
        .outline()
        ?.slides.find((s) => s.id === slideId);
      if (slide) request(slide);
    },
    /** The latest thumbnail of a slide; requests a fresh one when stale. */
    thumbnail(slide: SlideOutline): ImageBitmap | undefined {
      const entry = entries().get(slide.id);
      if (
        !entry ||
        entry.version !== options.session.slideVersion(slide.id) ||
        entry.width < options.width()
      ) {
        queueMicrotask(() => request(slide));
      }
      return entry?.bitmap;
    },
  };
}

export type Thumbnails = ReturnType<typeof createThumbnails>;
