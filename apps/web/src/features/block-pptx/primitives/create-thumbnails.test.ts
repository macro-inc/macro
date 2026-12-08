import type { DeckOutline } from '@core/pptx-engine/types';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type { RenderQueue } from './create-render-queue';
import { createThumbnails } from './create-thumbnails';

const SLIDE = {
  id: 256,
  index: 0,
  layout: 'Blank',
  background: { kind: 'none', own: false },
  layoutId: 1,
  hidden: false,
  title: '',
  shapes: [],
};

const DECK: DeckOutline = {
  width: 960,
  height: 540,
  layouts: [],
  themeColors: [],
  tableStyles: [],
  slides: [SLIDE],
  masters: [],
};

describe('createThumbnails', () => {
  it('renders an edited slide that scrolled away before its render ran', async () => {
    // Background jobs wait here until the test runs them; each resolves the
    // job's promise and returns it, so awaiting it lets the thumbnail's own
    // completion (registered first) run.
    const queued: Array<() => Promise<unknown>> = [];
    const queue: RenderQueue = {
      urgent: (task) => task(),
      background: <T>(task: () => Promise<T>, wanted?: () => boolean) => {
        let resolve: (value: T | undefined) => void = () => {};
        const done = new Promise<T | undefined>((r) => {
          resolve = r;
        });
        queued.push(async () => {
          resolve(wanted && !wanted() ? undefined : await task());
          return done;
        });
        return done;
      },
    };
    const runQueued = () => queued.shift()?.();
    const bitmap = (): ImageBitmap => ({
      width: 160,
      height: 90,
      close: vi.fn(),
    });
    const render = vi.fn(async () => bitmap());
    const [version, setVersion] = createSignal(1);

    await createRoot(async (dispose) => {
      const thumbnails = createThumbnails({
        engine: { render },
        session: { outline: () => DECK, slideVersion: () => version() },
        queue,
        width: () => 160,
      });

      thumbnails.setNearView(SLIDE.id, true);
      await runQueued();
      expect(render).toHaveBeenCalledTimes(1);

      // Edited, then scrolled away before the queued render's turn.
      setVersion(2);
      thumbnails.setNearView(SLIDE.id, true);
      thumbnails.setNearView(SLIDE.id, false);
      await runQueued();
      expect(render).toHaveBeenCalledTimes(1);

      // Back in view: the thumbnail still shows version 1, so it re-renders.
      thumbnails.setNearView(SLIDE.id, true);
      await runQueued();
      expect(render).toHaveBeenCalledTimes(2);
      dispose();
    });
  });
});
