/**
 * The open presentation as reactive state: its outline, the current slide,
 * undo history, and which slides need re-rendering.
 *
 * Every change goes through `apply`/`undo`/`redo`, which keep the outline in
 * step with the engine and bump the render version of each slide whose
 * pixels changed. A collaborative engine stores edits as they are made (the
 * shared presentation is the document) and reports other people's edits as
 * they arrive; there is nothing to save.
 *
 * In Slide Master view the outline's slides are the deck's masters and
 * layouts (read by id), so the slide editor edits them as it edits slides.
 */

import type {
  DeckOutline,
  EditOp,
  EditResult,
  SlideOutline,
} from '@core/pptx-engine/types';
import { type Accessor, batch, createSignal, onCleanup } from 'solid-js';
import type {
  EditOutcome,
  HistoryState,
  PresentationEngine,
} from '../context/pptx-editor-context';
import { masterDeck, masterPageIds } from '../core/master-view';

/** Normal editing, or Slide Master view (masters and layouts as the slides). */
export type SessionView = 'normal' | 'master';

export interface PresentationSessionOptions {
  engine: PresentationEngine;
  canEdit: Accessor<boolean>;
  notifyError: (message: string) => void;
}

export interface PresentationSession {
  /**
   * The outline the editor shows: the deck, or in Slide Master view the deck
   * with its masters and layouts as the slides.
   */
  outline: Accessor<DeckOutline | undefined>;
  /** The deck itself (its slides), whatever the view. */
  deck: Accessor<DeckOutline | undefined>;
  view: Accessor<SessionView>;
  /**
   * Opens Slide Master view on the current slide's layout (PowerPoint's View
   * ▸ Slide Master).
   */
  enterMasterView: () => Promise<void>;
  /** Back to the slides (Close Master View), brought up to date. */
  exitMasterView: () => Promise<void>;
  slideIndex: Accessor<number>;
  setSlideIndex: (index: number) => void;
  currentSlide: Accessor<SlideOutline | undefined>;
  history: Accessor<HistoryState>;
  /** Render version of a slide; changes whenever its pixels may have changed. */
  slideVersion: (slideId: number) => number;
  /** Applies a batch; resolves with what changed, or `null` when it was refused. */
  apply: (ops: EditOp[], group?: string) => Promise<EditResult | null>;
  /**
   * Applies a batch like `apply`; resolves with the id of the undo step it
   * made or joined (`undefined` when it was refused or changed nothing).
   */
  applyStep: (ops: EditOp[], group?: string) => Promise<number | undefined>;
  undo: () => Promise<EditResult | null>;
  redo: () => Promise<EditResult | null>;
  /**
   * Registers edits still on their way to the engine (typing sent as it
   * happens): undo and redo wait for `flush` first, so they never land ahead
   * of a change made before them. Returns the unregister.
   */
  registerPending: (flush: () => Promise<unknown>) => () => void;
  breakGroup: () => void;
  /** Reloads the outline from the engine. */
  refresh: () => Promise<void>;
  /**
   * Draws every slide (and shown master page) again and re-reads the
   * outlines, after the engine gained fonts.
   */
  redraw: () => Promise<void>;
}

export function createPresentationSession(
  options: PresentationSessionOptions
): PresentationSession {
  const { engine } = options;
  const [deck, setOutline] = createSignal<DeckOutline>();
  const [slideIndexRaw, setSlideIndexRaw] = createSignal(0);
  const [view, setView] = createSignal<SessionView>('normal');
  /** Slide Master view's outline: masters and layouts as slides. */
  const [pages, setPages] = createSignal<DeckOutline>();
  const [pageIndex, setPageIndex] = createSignal(0);
  /**
   * Slide outlines left stale in Slide Master view, where an edit can touch
   * every slide; they are read again on leaving it.
   */
  let slidesStale = false;
  const outline = () => (view() === 'master' ? pages() : deck());
  const slideIndex = () =>
    view() === 'master' ? pageIndex() : slideIndexRaw();
  const [history, setHistory] = createSignal<HistoryState>({
    canUndo: false,
    canRedo: false,
  });
  const [versions, setVersions] = createSignal<ReadonlyMap<number, number>>(
    new Map()
  );
  let disposed = false;

  const clampIndex = (index: number, shown = outline()) =>
    Math.max(0, Math.min(index, (shown?.slides.length ?? 1) - 1));

  const setSlideIndex = (index: number) =>
    view() === 'master'
      ? setPageIndex(clampIndex(index, pages()))
      : setSlideIndexRaw(clampIndex(index, deck()));

  /** Slide Master view's outline for `base`: its masters' and layouts' outlines. */
  async function loadPages(base: DeckOutline): Promise<DeckOutline> {
    const ids = masterPageIds(base);
    return masterDeck(
      base,
      await Promise.all(ids.map((id) => engine.slideOutline(id)))
    );
  }

  const bump = (ids: Iterable<number>) =>
    setVersions((previous) => {
      const next = new Map(previous);
      for (const id of ids) next.set(id, (next.get(id) ?? 0) + 1);
      return next;
    });

  async function refresh() {
    const fresh = await engine.outline();
    const freshPages = view() === 'master' ? await loadPages(fresh) : undefined;
    batch(() => {
      setOutline(fresh);
      setSlideIndexRaw((i) => clampIndex(i, fresh));
      if (freshPages) {
        setPages(freshPages);
        setPageIndex((i) => clampIndex(i, freshPages));
      }
    });
  }

  async function redraw() {
    await refresh();
    batch(() => {
      // The deck's slides, also while Slide Master view shows its pages.
      bump(deck()?.slides.map((s) => s.id) ?? []);
      bump(pages()?.slides.map((s) => s.id) ?? []);
    });
  }

  /** Brings the outlines up to date with an edit result. */
  async function absorb(result: EditResult) {
    const current = deck();
    if (!current) return;
    const inMaster = view() === 'master';
    if (result.structureChanged) {
      const fresh = await engine.outline();
      const freshPages = inMaster ? await loadPages(fresh) : undefined;
      batch(() => {
        setOutline(fresh);
        // Slide numbers and thumbnails may all have moved.
        bump(fresh.slides.map((s) => s.id));
        setSlideIndexRaw((i) => clampIndex(i, fresh));
        if (freshPages) {
          setPages(freshPages);
          bump(freshPages.slides.map((s) => s.id));
          setPageIndex((i) => clampIndex(i, freshPages));
        }
      });
      return;
    }
    const changedPages = result.changedLayouts ?? [];
    if (result.changedSlides.length === 0 && changedPages.length === 0) return;
    if (inMaster && result.changedSlides.length > 0) slidesStale = true;
    // Pixels first: the engine already holds the change, so renders can go
    // out now, ahead of the outline reads below, instead of after them.
    bump([...result.changedSlides, ...changedPages]);
    const shownPages = pages();
    const [updates, pageUpdates] = await Promise.all([
      inMaster
        ? []
        : Promise.all(
            result.changedSlides
              .map((id) => current.slides.findIndex((s) => s.id === id))
              .filter((i) => i >= 0)
              .map((i) => engine.slideOutline(i))
          ),
      inMaster && shownPages
        ? Promise.all(
            changedPages
              .filter((id) => shownPages.slides.some((s) => s.id === id))
              .map((id) => engine.slideOutline(id))
          )
        : [],
    ]);
    batch(() => {
      if (updates.length > 0)
        setOutline((d) => {
          if (!d) return d;
          const slides = d.slides.map(
            (s) => updates.find((u) => u.id === s.id) ?? s
          );
          return { ...d, slides };
        });
      if (pageUpdates.length > 0)
        setPages((d) => {
          if (!d) return d;
          const slides = d.slides.map((s) => {
            const u = pageUpdates.find((p) => p.id === s.id);
            return u ? { ...u, index: s.index } : s;
          });
          return { ...d, slides };
        });
    });
  }

  async function enterMasterView() {
    const base = deck();
    if (!base || view() === 'master') return;
    const shown = await loadPages(base);
    const layoutId = base.slides[slideIndexRaw()]?.layoutId;
    const at = shown.slides.findIndex((s) => s.id === layoutId);
    batch(() => {
      setPages(shown);
      setPageIndex(Math.max(0, at));
      setView('master');
    });
  }

  async function exitMasterView() {
    if (view() !== 'master') return;
    const fresh = slidesStale ? await engine.outline() : undefined;
    slidesStale = false;
    batch(() => {
      setView('normal');
      setPages(undefined);
      if (fresh) {
        setOutline(fresh);
        setSlideIndexRaw((i) => clampIndex(i, fresh));
      }
    });
  }

  const pendingFlushes = new Set<() => Promise<unknown>>();
  async function flushPending() {
    await Promise.allSettled([...pendingFlushes].map((flush) => flush()));
  }

  async function settle(outcome: EditOutcome): Promise<EditResult | null> {
    setHistory(outcome.history);
    const result = outcome.result;
    if (!result) return null;
    await absorb(result);
    return result;
  }

  async function run(
    action: () => Promise<EditOutcome>
  ): Promise<EditResult | null> {
    if (!options.canEdit()) return null;
    try {
      return await settle(await action());
    } catch (error) {
      options.notifyError(
        error instanceof Error ? error.message : 'The change could not be made.'
      );
      return null;
    }
  }

  // Other people's edits: re-render.
  const unsubscribeRemote = engine.onRemoteChange?.((result, state) => {
    if (disposed) return;
    setHistory(state);
    void absorb(result).catch((error: unknown) => {
      console.error('[pptx] could not show a change made elsewhere', error);
    });
  });

  onCleanup(() => {
    unsubscribeRemote?.();
    disposed = true;
  });

  return {
    outline,
    deck,
    view,
    enterMasterView,
    exitMasterView,
    slideIndex,
    setSlideIndex,
    currentSlide: () => outline()?.slides[slideIndex()],
    history,
    slideVersion: (id) => versions().get(id) ?? 0,
    apply: (ops, group) => run(() => engine.apply(ops, group)),
    applyStep: async (ops, group) => {
      // What the engine committed, kept even if refreshing the outline
      // afterwards fails: the step exists either way.
      const committed: { outcome?: EditOutcome } = {};
      await run(async () => {
        committed.outcome = await engine.apply(ops, group);
        return committed.outcome;
      });
      const result = committed.outcome?.result;
      // A batch that changed nothing made no step: the one on top is older.
      const changed =
        result &&
        (result.changedSlides.length > 0 ||
          (result.changedLayouts?.length ?? 0) > 0 ||
          result.structureChanged ||
          result.created.length > 0);
      return changed ? committed.outcome?.history.undoStep : undefined;
    },
    undo: async () => {
      await flushPending();
      return run(() => engine.undo());
    },
    redo: async () => {
      await flushPending();
      return run(() => engine.redo());
    },
    registerPending: (flush) => {
      pendingFlushes.add(flush);
      return () => pendingFlushes.delete(flush);
    },
    breakGroup: () => {
      void engine
        .breakGroup()
        .then((o) => setHistory(o.history))
        .catch(() => {});
    },
    refresh,
    redraw,
  };
}
