/**
 * Slide show: the deck full screen, one slide at a time, with the slides'
 * transitions and PowerPoint's keyboard controls (see `createShow`); S shows
 * speaker notes. Links show a hand and their ScreenTip, and a click follows
 * them; a click on a video or audio clip plays it in place.
 */

import type { DeckOutline, LinkRegion } from '@core/pptx-engine/types';
import CaretLeft from '@icon/system/regular/caret-left.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import X from '@icon/system/regular/x.svg';
import { createSignal, For, onCleanup, onMount, Show } from 'solid-js';
import type { PresentationEngine } from '../context/pptx-editor-context';
import { linkLabel, regionAt } from '../core/links';
import { mediaShapes } from '../core/media';
import { createMediaUrls } from '../primitives/create-media-urls';
import { createSettledResource } from '../primitives/create-settled-resource';
import { createShow } from '../primitives/create-show';
import { MediaPlayer } from './media-player';
import { ShowCanvas } from './show-canvas';

export function SlideShow(props: {
  engine: PresentationEngine;
  deck: DeckOutline;
  /** Index to start at (hidden slides are skipped while advancing). */
  start: number;
  onExit: (index: number) => void;
}) {
  let root!: HTMLDivElement;
  const show = createShow({
    deck: () => props.deck,
    start: props.start,
    onExit: (index) => {
      if (document.fullscreenElement)
        void document.exitFullscreen().catch(() => {});
      props.onExit(index);
    },
  });
  const [notes, setNotes] = createSignal(false);
  const [chrome, setChrome] = createSignal(true);
  let chromeTimer: ReturnType<typeof setTimeout> | undefined;
  const [size, setSize] = createSignal({
    w: window.innerWidth,
    h: window.innerHeight,
  });

  // Links: a hand and the ScreenTip over them; a click follows one.
  const [regions] = createSettledResource(
    () => (props.engine.linkRegions ? show.index() : undefined),
    async (index) => (await props.engine.linkRegions?.(index)) ?? [],
    'pptx-slideshow'
  );
  const [overMedia, setOverMedia] = createSignal(false);
  const [hover, setHover] = createSignal<{
    region: LinkRegion;
    x: number;
    y: number;
  }>();
  /** Where the slide sits on screen: its scale and top-left corner. */
  const frame = () => {
    const { w, h } = size();
    const scale = Math.min(w / props.deck.width, h / props.deck.height);
    return {
      scale,
      x: (w - props.deck.width * scale) / 2,
      y: (h - props.deck.height * scale) / 2,
    };
  };
  /** A pointer event's position in slide points. */
  const slidePoint = (e: MouseEvent) => {
    const f = frame();
    return { x: (e.clientX - f.x) / f.scale, y: (e.clientY - f.y) / f.scale };
  };
  const showing = () => !show.ended() && show.screen() === 'slide';
  /** The link under a pointer event. */
  const regionAtEvent = (e: MouseEvent) => {
    const list = regions();
    if (!list?.length || !showing()) return;
    const p = slidePoint(e);
    return regionAt(list, p.x, p.y);
  };

  // Video and audio play where they sit when clicked.
  const mediaUrls = createMediaUrls(props.engine);
  const media = () => (showing() ? mediaShapes(show.slide()) : []);
  /** The clip playing, by slide index and shape id. */
  const [playing, setPlaying] = createSignal<{ index: number; id: number }>();
  const mediaAtEvent = (e: MouseEvent) => {
    const p = slidePoint(e);
    return media()
      .reverse()
      .find(
        ({ shape: s }) =>
          p.x >= s.x && p.x <= s.x + s.w && p.y >= s.y && p.y <= s.y + s.h
      );
  };
  const screenBox = (s: { x: number; y: number; w: number; h: number }) => {
    const f = frame();
    return {
      x: f.x + s.x * f.scale,
      y: f.y + s.y * f.scale,
      w: s.w * f.scale,
      h: s.h * f.scale,
    };
  };

  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (show.onKey(e)) {
      e.preventDefault();
      return;
    }
    if (e.key === 's' || e.key === 'S') setNotes((v) => !v);
  };

  // ---- touch: a swipe turns the slide and a tap shows or hides the
  // controls, as Google Slides and PowerPoint do on phones and tablets.
  let press: { x: number; y: number } | null = null;
  /** The click that follows a touch already handled as a swipe or a tap. */
  let swallowClick = false;
  const onTouchPointerDown = (e: PointerEvent) => {
    if (e.pointerType !== 'touch' || !e.isPrimary) return;
    press = { x: e.clientX, y: e.clientY };
  };
  const onTouchPointerUp = (e: PointerEvent) => {
    if (e.pointerType !== 'touch' || !press) return;
    const dx = e.clientX - press.x;
    const dy = e.clientY - press.y;
    press = null;
    const target = e.target as HTMLElement;
    if (target.closest('button') || target.closest('[data-media-player]'))
      return;
    if (Math.abs(dx) >= 50 && Math.abs(dx) > 1.5 * Math.abs(dy)) {
      swallowClick = true;
      show.go(dx < 0 ? 1 : -1);
      return;
    }
    // A tap on a link or a clip still follows or plays it.
    if (Math.hypot(dx, dy) < 10 && !regionAtEvent(e) && !mediaAtEvent(e)) {
      swallowClick = true;
      if (chrome()) hideChrome();
      else showChrome();
    }
  };

  const showChrome = () => {
    setChrome(true);
    clearTimeout(chromeTimer);
    chromeTimer = setTimeout(() => setChrome(false), 2500);
  };
  const hideChrome = () => {
    clearTimeout(chromeTimer);
    setChrome(false);
  };

  onMount(() => {
    root.focus();
    void root.requestFullscreen?.().catch(() => {});
    const onResize = () =>
      setSize({ w: window.innerWidth, h: window.innerHeight });
    const onFullscreen = () => {
      // Leaving full screen with the browser's own Esc ends the show. The
      // browser also leaves it when the show leaves the document, which is
      // no request to end it.
      if (!document.fullscreenElement && root.isConnected) show.exit();
    };
    window.addEventListener('resize', onResize);
    document.addEventListener('fullscreenchange', onFullscreen);
    showChrome();
    onCleanup(() => {
      window.removeEventListener('resize', onResize);
      document.removeEventListener('fullscreenchange', onFullscreen);
      clearTimeout(chromeTimer);
    });
  });

  return (
    <div
      ref={root}
      tabIndex={-1}
      role="dialog"
      aria-label="Slide show"
      data-testid="pptx-slideshow"
      class="fixed inset-0 z-modal flex touch-none items-center justify-center bg-[black] outline-none"
      classList={{ 'cursor-none': !chrome() && !hover() && !overMedia() }}
      style={{ cursor: hover() || overMedia() ? 'pointer' : undefined }}
      onKeyDown={onKeyDown}
      onPointerMove={(e) => {
        // A finger shows the controls by a tap, not by moving.
        if (e.pointerType !== 'touch') showChrome();
        const region = regionAtEvent(e);
        setHover(region ? { region, x: e.clientX, y: e.clientY } : undefined);
        setOverMedia(!region && !!mediaAtEvent(e));
      }}
      onPointerDown={onTouchPointerDown}
      onPointerUp={onTouchPointerUp}
      onPointerCancel={() => {
        press = null;
      }}
      onClick={(e) => {
        if (swallowClick) {
          swallowClick = false;
          return;
        }
        const target = e.target as HTMLElement;
        if (target.closest('button') || target.closest('[data-media-player]'))
          return;
        const clip = mediaAtEvent(e);
        if (clip) {
          setPlaying({ index: show.index(), id: clip.shape.id });
          return;
        }
        const region = regionAtEvent(e);
        if (region) {
          setHover(undefined);
          const url = show.follow(region.link);
          if (url) window.open(url, '_blank', 'noopener,noreferrer');
          return;
        }
        show.go(1);
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        show.go(-1);
      }}
    >
      <ShowCanvas
        engine={props.engine}
        deck={props.deck}
        index={show.index()}
        width={size().w}
        height={size().h}
        pixelRatio={window.devicePixelRatio || 1}
        screen={show.screen()}
        preload={show.nextSlide(1)}
        step={show.step()}
        onShown={show.shown}
        testId="pptx-slideshow-canvas"
      />
      <For each={media()}>
        {(clip) => (
          <Show
            when={
              playing()?.index === show.index() &&
              playing()?.id === clip.shape.id
            }
          >
            <MediaPlayer
              media={clip.media}
              box={screenBox(clip.shape)}
              urls={mediaUrls}
              testId="pptx-slideshow-media"
              onEnded={() => setPlaying(undefined)}
            />
          </Show>
        )}
      </For>
      <Show when={hover()}>
        {(h) => (
          <div
            class="pointer-events-none absolute max-w-80 rounded-sm border border-[#999] bg-[#ffffe1] px-1.5 py-0.5 text-[#000] text-xs shadow"
            style={{ left: `${h().x + 12}px`, top: `${h().y + 18}px` }}
            data-testid="pptx-slideshow-link-tip"
          >
            {h().region.tip ?? linkLabel(h().region.link, props.deck)}
          </div>
        )}
      </Show>
      <Show when={show.ended()}>
        <div class="absolute inset-0 flex items-start justify-center bg-[black] pt-8 text-[#ccc] text-sm">
          End of slide show, click to exit.
        </div>
      </Show>
      <Show when={notes() && show.slide()?.notes}>
        <div class="absolute inset-x-0 bottom-0 max-h-[30vh] overflow-y-auto bg-[black]/80 p-4 text-[white] text-base whitespace-pre-wrap">
          {show.slide()?.notes}
        </div>
      </Show>
      {/* The controls sit over the slide's left edge, under the slide when the
          band below it fits them and on its bottom edge otherwise, so they
          never straddle the slide and the black around it; the opaque fill
          and light ring read on both. */}
      <div
        class="absolute flex items-center gap-1 rounded-full bg-[#1f1f1f]/90 px-2 py-1 text-[white] text-xs shadow-lg ring-1 ring-[white]/25 transition-opacity"
        classList={{ 'opacity-0': !chrome(), 'opacity-100': chrome() }}
        style={(() => {
          const f = frame();
          const below = size().h - f.y - props.deck.height * f.scale;
          const left = `${Math.max(f.x, 0) + 16}px`;
          return below >= 64
            ? { left, top: `${size().h - below + 16}px` }
            : {
                left,
                bottom: `calc(${below + 16}px + env(safe-area-inset-bottom))`,
              };
        })()}
        data-testid="pptx-slideshow-controls"
        data-shown={chrome() || undefined}
        // Using the controls keeps them up.
        onPointerDown={showChrome}
      >
        <button
          type="button"
          aria-label="Previous slide"
          class="rounded-full p-1 hover:bg-[white]/20"
          onClick={() => show.go(-1)}
        >
          <CaretLeft class="size-4" />
        </button>
        <span class="tabular-nums" data-testid="pptx-slideshow-counter">
          {show.index() + 1} / {show.slides().length}
        </span>
        <button
          type="button"
          aria-label="Next slide"
          class="rounded-full p-1 hover:bg-[white]/20"
          onClick={() => show.go(1)}
        >
          <CaretRight class="size-4" />
        </button>
        <button
          type="button"
          aria-label="End show"
          class="ml-1 rounded-full p-1 hover:bg-[white]/20"
          onClick={show.exit}
        >
          <X class="size-4" />
        </button>
      </div>
    </div>
  );
}
