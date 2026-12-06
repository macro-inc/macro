/**
 * The slide list: numbered thumbnails, drag to reorder, and per-slide
 * actions. Shift-click and Cmd/Ctrl-click select several slides, which move,
 * duplicate, hide, and delete together. With `grid` it is the slide sorter.
 */

import type { SlideOutline } from '@core/pptx-engine/types';
import { onElementConnect } from '@core/util/onElementConnect';
import ChatIcon from '@icon/system/regular/chat.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import EyeSlashIcon from '@icon/system/regular/eye-slash.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { Button } from '@ui/components/Button';
import {
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import type { PresentationPeer } from '../context/pptx-editor-context';
import { createTouchReorder } from '../primitives/create-touch-reorder';
import { BitmapCanvas } from './bitmap-canvas';
import { MenuContent } from './menu';
import { SlidePeers } from './peer-presence';

/** The comment icon PowerPoint shows beside slides that have comments. */
function SlideCommentsBadge(props: { slide: SlideOutline }) {
  const count = () => props.slide.comments?.length ?? 0;
  return (
    <Show when={count() > 0}>
      <span
        title={count() === 1 ? '1 comment' : `${count()} comments`}
        aria-label={count() === 1 ? '1 comment' : `${count()} comments`}
        data-testid="pptx-thumbnail-comments"
      >
        <ChatIcon class="size-3" />
      </span>
    </Show>
  );
}

export interface SlideRailProps {
  slides: SlideOutline[];
  current: number;
  /** Ids of the selected slides (the current one among them). */
  selectedIds: number[];
  /** Lays slides out in a grid (the slide sorter) instead of a column. */
  grid?: boolean;
  /** Lays slides out in one scrolling row (the phone's filmstrip). */
  strip?: boolean;
  /** Slide aspect ratio (height / width). */
  aspect: number;
  thumbnail: (slide: SlideOutline) => ImageBitmap | undefined;
  /**
   * Told whether each slide's thumbnail is near the rail's viewport, or
   * `undefined` once the rail no longer shows the slide.
   */
  onThumbnailNear?: (slideId: number, near: boolean | undefined) => void;
  thumbnailPixels: number;
  readonly: boolean;
  onSelect: (index: number, mods: { shift: boolean; toggle: boolean }) => void;
  onSelectAll: () => void;
  /** Moves slides as a block before the slide now at `at`. */
  onMove: (slideIds: number[], at: number) => void;
  /** Double-click (the sorter opens the slide). */
  onOpen?: (index: number) => void;
  onAdd: () => void;
  onDuplicate: (slideId: number) => void;
  onDelete: (slideIds: number[]) => void;
  onToggleHidden: (slide: SlideOutline) => void;
  /** Other people on a slide (collaborative presentations). */
  peersOn?: (slideId: number) => PresentationPeer[];
  /** Right-click menu items for a slide (or the empty rail). */
  menu?: (slide: SlideOutline | undefined) => JSX.Element;
  onCopy?: (event: ClipboardEvent) => void;
  onCut?: (event: ClipboardEvent) => void;
  onPaste?: (event: ClipboardEvent) => void;
  /** Whether keyboard focus is in the rail (clipboard acts on slides then). */
  onFocusChange?: (focused: boolean) => void;
  /** Section header rows before the slide at `index` (the slide count: after the last). */
  sectionHeaders?: (index: () => number) => JSX.Element;
  /** Slides whose section is collapsed. */
  slideHidden?: (slideId: number) => boolean;
  /** Right-click menu items for a section header (`data-section-id`). */
  sectionMenu?: (sectionId: string) => JSX.Element;
}

/** How far beyond the visible rail thumbnails still count as near. */
const NEAR_MARGIN = '100%';

export function SlideRail(props: SlideRailProps) {
  let list!: HTMLDivElement;
  let observer: IntersectionObserver | undefined;
  /**
   * Each watched element's nearness, by slide id: a re-created row can
   * overlap the one it replaces, so a slide is near while any of its
   * elements is, and watched while it has any.
   */
  const watched = new Map<number, Map<Element, boolean>>();
  const report = (slideId: number) => {
    const els = watched.get(slideId);
    props.onThumbnailNear?.(
      slideId,
      els ? [...els.values()].some(Boolean) : undefined
    );
  };
  /** Reports a thumbnail's nearness to the viewport while it is in the rail. */
  const watchThumbnail = (el: HTMLElement, slideId: number) => {
    if (!props.onThumbnailNear || typeof IntersectionObserver === 'undefined')
      return;
    el.dataset.slideId = String(slideId);
    const els = watched.get(slideId) ?? new Map<Element, boolean>();
    els.set(el, false);
    watched.set(slideId, els);
    report(slideId);
    // Observed once in the document, when the rail's scroller (the root
    // the margin extends) exists.
    onElementConnect(el, () => {
      observer ??= new IntersectionObserver(
        (changes) => {
          for (const change of changes) {
            const id = Number((change.target as HTMLElement).dataset.slideId);
            watched.get(id)?.set(change.target, change.isIntersecting);
            report(id);
          }
        },
        { root: list, rootMargin: NEAR_MARGIN }
      );
      observer.observe(el);
    });
    onCleanup(() => {
      observer?.unobserve(el);
      els.delete(el);
      if (els.size === 0) watched.delete(slideId);
      report(slideId);
    });
  };
  onCleanup(() => observer?.disconnect());
  const [dragging, setDragging] = createSignal<number[] | null>(null);
  const [menuSlide, setMenuSlide] = createSignal<SlideOutline>();
  const [menuSection, setMenuSection] = createSignal<string>();
  const [dropAt, setDropAt] = createSignal<number | null>(null);
  const isSelected = (id: number) => props.selectedIds.includes(id);
  const shown = (i: number) => {
    const slide = props.slides[i];
    return !!slide && !props.slideHidden?.(slide.id);
  };
  /**
   * The thumbnail Tab and F6 land on: the current slide's, or the first one
   * shown when a collapsed section hides it (none: a section header takes
   * the keyboard).
   */
  const entry = createMemo(() => {
    if (shown(props.current)) return props.current;
    return props.slides.findIndex((_, i) => shown(i));
  });

  createTouchReorder({
    list: () => list,
    across: () => !!props.grid || !!props.strip,
    enabled: () => !props.readonly,
    start: (index) => {
      const slide = props.slides[index];
      if (!slide) return;
      setDragging(isSelected(slide.id) ? props.selectedIds : [slide.id]);
    },
    over: setDropAt,
    drop: () => {
      const ids = dragging();
      const at = dropAt();
      setDragging(null);
      setDropAt(null);
      if (ids !== null && at !== null) props.onMove(ids, at);
    },
    cancel: () => {
      setDragging(null);
      setDropAt(null);
    },
  });

  /** Thumbnails per row (1 in the rail). */
  const columns = () => {
    if (!props.grid) return 1;
    const items = [...list.querySelectorAll<HTMLElement>('[data-slide-index]')];
    const top = items[0]?.offsetTop;
    return Math.max(1, items.filter((el) => el.offsetTop === top).length);
  };

  /**
   * Keeps the keyboard on the current slide's thumbnail (the rail's one tab
   * stop) as the arrow keys and Home/End move through the slides.
   */
  const followCurrent = () =>
    queueMicrotask(() =>
      list
        .querySelector<HTMLElement>(
          '[data-testid="pptx-thumbnail"][aria-current="true"]'
        )
        ?.focus({ preventScroll: false })
    );

  const onKeyDown = (event: KeyboardEvent) => {
    const step: Record<string, number> = props.grid
      ? {
          ArrowLeft: -1,
          ArrowRight: 1,
          ArrowUp: -columns(),
          ArrowDown: columns(),
        }
      : props.strip
        ? { ArrowLeft: -1, ArrowRight: 1 }
        : { ArrowUp: -1, ArrowDown: 1 };
    const mod = event.metaKey || event.ctrlKey;
    if (
      event.key === 'ContextMenu' ||
      (event.shiftKey && event.key === 'F10')
    ) {
      // The menu key opens the current slide's menu (Hide, Duplicate, ...).
      setMenuSection(undefined);
      setMenuSlide(props.slides[props.current]);
    } else if (event.key in step && !mod && !event.altKey) {
      // Modified arrows are the editor's shortcuts (Ctrl+Up moves the slide).
      event.preventDefault();
      const to = Math.min(
        props.slides.length - 1,
        Math.max(0, props.current + step[event.key])
      );
      props.onSelect(to, { shift: event.shiftKey, toggle: false });
      followCurrent();
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault();
      props.onSelect(event.key === 'Home' ? 0 : props.slides.length - 1, {
        shift: event.shiftKey,
        toggle: false,
      });
      followCurrent();
    } else if (mod && event.key.toLowerCase() === 'a') {
      event.preventDefault();
      props.onSelectAll();
    } else if (mod && event.key.toLowerCase() === 'd' && !props.readonly) {
      event.preventDefault();
      const slide = props.slides[props.current];
      if (slide) props.onDuplicate(slide.id);
    } else if (event.key === 'Enter' && props.onOpen) {
      event.preventDefault();
      props.onOpen(props.current);
    } else if (
      (event.key === 'Delete' || event.key === 'Backspace') &&
      !props.readonly &&
      props.selectedIds.length < props.slides.length
    ) {
      event.preventDefault();
      props.onDelete(props.selectedIds);
    }
  };

  return (
    <nav
      aria-label="Slides"
      data-testid={props.grid ? 'pptx-slide-sorter' : 'pptx-slide-rail'}
      class="flex shrink-0 bg-panel"
      classList={{
        'h-full flex-col': !props.strip,
        'w-44 border-edge-muted border-r': !props.grid && !props.strip,
        'min-w-0 flex-1': !!props.grid,
        'w-full flex-row items-center border-edge-muted border-t':
          !!props.strip,
      }}
    >
      <ContextMenu>
        <ContextMenu.Trigger
          as="div"
          ref={list}
          class="min-h-0 flex-1 outline-none"
          classList={{
            'overflow-y-auto': !props.strip,
            'flex flex-col gap-2 p-2': !props.grid && !props.strip,
            'flex flex-row items-center gap-2 overflow-x-auto overscroll-x-contain px-3 py-2':
              !!props.strip,
            'grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] content-start gap-x-6 gap-y-4 p-6':
              !!props.grid,
          }}
          tabIndex={-1}
          data-testid="pptx-slide-list"
          data-pptx-region="slides"
          data-owns-arrow-keys
          onKeyDown={onKeyDown}
          onCopy={(e: ClipboardEvent) => props.onCopy?.(e)}
          onCut={(e: ClipboardEvent) => props.onCut?.(e)}
          onPaste={(e: ClipboardEvent) => props.onPaste?.(e)}
          onFocusIn={() => props.onFocusChange?.(true)}
          onFocusOut={(e: FocusEvent) => {
            const list = e.currentTarget as HTMLElement | null;
            if (!list?.contains(e.relatedTarget as Node | null))
              props.onFocusChange?.(false);
          }}
          // A right press picks the slide its menu is for (Kobalte's trigger
          // keeps onContextMenu to itself).
          onPointerDown={(e: PointerEvent) => {
            if (e.button !== 2) return;
            const header = (e.target as HTMLElement).closest<HTMLElement>(
              '[data-section-id]'
            );
            setMenuSection(header?.dataset.sectionId);
            if (header) return;
            const el = (e.target as HTMLElement).closest<HTMLElement>(
              '[data-slide-index]'
            );
            const index = el ? Number(el.dataset.slideIndex) : -1;
            const slide = props.slides[index];
            setMenuSlide(slide);
            // A right press on an unselected slide selects it alone.
            if (slide && !isSelected(slide.id))
              props.onSelect(index, { shift: false, toggle: false });
          }}
        >
          <For each={props.slides}>
            {(slide, i) => [
              props.sectionHeaders?.(i),
              <div
                class="group relative flex gap-1.5"
                classList={{ 'flex-col items-stretch': !!props.grid }}
                style={{
                  display: props.slideHidden?.(slide.id) ? 'none' : undefined,
                }}
                data-slide-index={i()}
                draggable={!props.readonly}
                onDragStart={(e) => {
                  // Dragging a selected slide moves the whole selection.
                  setDragging(
                    isSelected(slide.id) ? props.selectedIds : [slide.id]
                  );
                  e.dataTransfer?.setData('text/plain', String(slide.id));
                  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
                }}
                onDragOver={(e) => {
                  if (dragging() === null) return;
                  e.preventDefault();
                  const rect = e.currentTarget.getBoundingClientRect();
                  const before =
                    props.grid || props.strip
                      ? e.clientX < rect.left + rect.width / 2
                      : e.clientY < rect.top + rect.height / 2;
                  setDropAt(before ? i() : i() + 1);
                }}
                onDragEnd={() => {
                  setDragging(null);
                  setDropAt(null);
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  const ids = dragging();
                  const at = dropAt();
                  setDragging(null);
                  setDropAt(null);
                  if (ids !== null && at !== null) props.onMove(ids, at);
                }}
              >
                <Show when={dropAt() === i()}>
                  <div
                    class="absolute rounded bg-accent"
                    classList={{
                      '-top-1.5 right-0 left-5 h-0.5':
                        !props.grid && !props.strip,
                      '-left-3.5 top-0 bottom-6 w-0.5': !!props.grid,
                      '-left-1.5 top-0 bottom-0 w-0.5': !!props.strip,
                    }}
                  />
                </Show>
                <Show when={dropAt() === i() + 1 && props.grid}>
                  <div class="absolute top-0 bottom-6 -right-3.5 w-0.5 rounded bg-accent" />
                </Show>
                <Show when={dropAt() === i() + 1 && props.strip}>
                  <div class="absolute top-0 bottom-0 -right-1.5 w-0.5 rounded bg-accent" />
                </Show>
                <Show when={!props.grid && !props.strip}>
                  <span class="flex w-4 shrink-0 flex-col items-end gap-1 pt-0.5 text-ink-muted text-xs tabular-nums">
                    {i() + 1}
                    <SlideCommentsBadge slide={slide} />
                  </span>
                </Show>
                <button
                  ref={(el) => watchThumbnail(el, slide.id)}
                  type="button"
                  data-testid="pptx-thumbnail"
                  aria-label={`Slide ${i() + 1}${slide.title ? `: ${slide.title}` : ''}${slide.hidden ? ', hidden' : ''}${props.selectedIds.length > 1 && isSelected(slide.id) ? ', selected' : ''}`}
                  aria-current={i() === props.current ? 'true' : undefined}
                  tabIndex={i() === entry() ? 0 : -1}
                  data-pptx-region-focus={i() === entry() || undefined}
                  class="relative min-w-0 flex-1 overflow-hidden rounded-sm border-2 bg-page outline-none focus-visible:ring-2 focus-visible:ring-edge-focus"
                  classList={{
                    'h-14 flex-none': !!props.strip,
                    'opacity-40 scale-95': !!dragging()?.includes(slide.id),
                    'border-accent': i() === props.current,
                    'border-accent/50':
                      i() !== props.current && isSelected(slide.id),
                    'border-transparent':
                      i() !== props.current && !isSelected(slide.id),
                    'opacity-50': slide.hidden,
                  }}
                  style={{ 'aspect-ratio': `${1 / props.aspect}` }}
                  onClick={(e) =>
                    props.onSelect(i(), {
                      shift: e.shiftKey,
                      toggle: e.metaKey || e.ctrlKey,
                    })
                  }
                  onDblClick={() => props.onOpen?.(i())}
                >
                  <BitmapCanvas
                    class="absolute inset-0 size-full"
                    bitmap={props.thumbnail(slide)}
                    width={props.thumbnailPixels}
                    height={props.thumbnailPixels * props.aspect}
                  />
                  <SlidePeers peers={props.peersOn?.(slide.id) ?? []} />
                </button>
                <Show when={props.grid}>
                  <div class="flex items-center justify-between px-0.5 text-ink-muted text-xs">
                    <span class="flex items-center gap-1 tabular-nums">
                      {i() + 1}
                      <Show when={slide.hidden}> (hidden)</Show>
                      <SlideCommentsBadge slide={slide} />
                    </span>
                    <Show
                      when={
                        slide.transition && slide.transition.kind !== 'none'
                      }
                    >
                      <span title={`Transition: ${slide.transition?.kind}`}>
                        ★
                      </span>
                    </Show>
                  </div>
                </Show>
                <Show when={!props.readonly && !props.grid && !props.strip}>
                  <div class="absolute top-1 right-1 hidden flex-col gap-0.5 rounded-md bg-surface/90 p-0.5 shadow group-hover:flex group-focus-within:flex">
                    <Button
                      aria-label="Duplicate slide"
                      tabIndex={-1}
                      size="icon-xs"
                      variant="ghost"
                      tooltip="Duplicate slide"
                      onClick={() => props.onDuplicate(slide.id)}
                    >
                      <CopyIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                    </Button>
                    <Button
                      aria-label={slide.hidden ? 'Show slide' : 'Hide slide'}
                      tabIndex={-1}
                      size="icon-xs"
                      variant="ghost"
                      tooltip={slide.hidden ? 'Show slide' : 'Hide slide'}
                      onClick={() => props.onToggleHidden(slide)}
                    >
                      {slide.hidden ? (
                        <EyeIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                      ) : (
                        <EyeSlashIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                      )}
                    </Button>
                    <Show when={props.slides.length > 1}>
                      <Button
                        aria-label="Delete slide"
                        tabIndex={-1}
                        size="icon-xs"
                        variant="ghost"
                        tooltip="Delete slide"
                        onClick={() => props.onDelete([slide.id])}
                      >
                        <TrashIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                      </Button>
                    </Show>
                  </div>
                </Show>
              </div>,
            ]}
          </For>
          {props.sectionHeaders?.(() => props.slides.length)}
          <Show
            when={
              dropAt() === props.slides.length && !props.grid && !props.strip
            }
          >
            <div class="ml-5 h-0.5 rounded bg-accent" />
          </Show>
        </ContextMenu.Trigger>
        <Show when={props.menu}>
          <ContextMenu.Portal>
            <MenuContent>
              <Show when={menuSection()} fallback={props.menu!(menuSlide())}>
                {(id) => props.sectionMenu?.(id())}
              </Show>
            </MenuContent>
          </ContextMenu.Portal>
        </Show>
      </ContextMenu>
      <Show when={!props.readonly && !props.grid && !props.strip}>
        <div class="border-edge-muted border-t p-2">
          <Button
            aria-label="New slide"
            tooltip="New slide"
            size="sm"
            variant="secondary"
            class="w-full"
            onClick={props.onAdd}
          >
            <PlusIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
            New slide
          </Button>
        </div>
      </Show>
      <Show when={!props.readonly && props.strip}>
        <div class="shrink-0 pr-3">
          <Button
            aria-label="New slide"
            tooltip="New slide"
            size="icon-md"
            variant="secondary"
            onClick={props.onAdd}
          >
            <PlusIcon class="size-5 shrink-0 pointer-events-none" />
          </Button>
        </div>
      </Show>
    </nav>
  );
}
