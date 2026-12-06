/**
 * The ribbon: a strip of tabs (with contextual tabs for the selection) and
 * the active tab's controls on one line, as in PowerPoint's simplified
 * ribbon. What each control does comes from `RibbonEnv`.
 */

import type {
  DeckOutline,
  PresetPath,
  ShapeOutline,
  SlideOutline,
} from '@core/pptx-engine/types';
import { createLabelCollapse } from '@core/signal/create-label-collapse';
import {
  createContext,
  createEffect,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
  Show,
  untrack,
  useContext,
} from 'solid-js';
import type { PptxFontSource } from '../../core/font-source';
import type { Swatch } from '../../core/palette';
import type { DeckSetup } from '../../primitives/create-deck-setup';
import type { EditorCommands } from '../../primitives/create-editor-commands';
import type { EquationEditor } from '../../primitives/create-equation-editor';
import type { ViewOptionsState } from '../../primitives/create-view-options';
import { type RibbonLayout, RibbonLayoutContext } from './controls';
import type { ReviewEnv } from './review-tab';
import type { ShapeGeometryCommands } from './shape-geometry-menus';

export interface RibbonEnv {
  commands: EditorCommands;
  readonly: () => boolean;
  deck: () => DeckOutline | undefined;
  slide: () => SlideOutline | undefined;
  /** The selected shapes (the edited shape while typing). */
  selection: () => ShapeOutline[];
  editingText: () => boolean;
  themeGrid: () => Swatch[][];
  standardColors: Swatch[];
  presetPaths?: (
    names: string[],
    w: number,
    h: number
  ) => Promise<Record<string, PresetPath[]>>;
  history: () => { canUndo: boolean; canRedo: boolean };
  undo: () => void;
  redo: () => void;
  copy: () => void;
  cut: () => void;
  paste: () => void;
  formatPainter: {
    active: () => boolean;
    sticky: () => boolean;
    /** Copies the selection's formatting; `keep` paints until Escape. */
    arm: (keep: boolean) => Promise<void>;
    cancel: () => void;
  };
  /** Opens the format pane on a section. */
  openFormatPane: (
    section?: 'shape' | 'effects' | 'picture' | 'text' | 'size' | 'background'
  ) => void;
  /** View ▸ Show: ruler, gridlines, guides, and grid snapping. */
  view: ViewOptionsState;
  /** The Selection Pane (Arrange ▸ Selection Pane, Alt+F10). */
  selectionPane: { open: () => boolean; toggle: () => void };
  /** Opens the Insert/Edit Link dialog for the text or shapes selected. */
  openLink: () => void;
  /** Starts the slide show; `presenter` opens Presenter View. */
  present: (fromCurrent: boolean, presenter?: boolean) => void;
  find: (replace: boolean) => void;
  zoom: () => number | 'fit';
  setZoom: (zoom: number | 'fit') => void;
  /** The Animations tab and pane. */
  animation: {
    pane: () => boolean;
    togglePane: () => void;
    /** The animation picked in the pane (playback position). */
    picked: () => number | undefined;
    pick: (index?: number) => void;
    /** The animation the tab shows: the picked one, else the selection's first. */
    current: () => number | undefined;
    /** The animations timing and option edits apply to. */
    selected: () => number[];
    /** Plays the slide's animations in place. */
    preview: () => void;
  };
  /** Normal view or the slide sorter. */
  sorter: () => boolean;
  setSorter: (on: boolean) => void;
  notesVisible: () => boolean;
  toggleNotes: () => void;
  download: () => void;
  /** The fonts the font picker lists, beside the theme's. */
  fontSource: PptxFontSource;
  /** Gives the keyboard back to the text being edited, or else the slide. */
  refocus: () => void;
  /** Extra tabs (tables, charts) contributed by the view. */
  extraTabs?: () => RibbonTab[];
  /** Header & Footer, slide size, and sections (dialogs and section view state). */
  deckSetup?: DeckSetup;
  /** View ▸ Slide Master: opens Slide Master view (absent where unsupported). */
  openSlideMaster?: () => void;
  /** Review ▸ Comments and Spelling. */
  review?: ReviewEnv;
  /** Edit Points and Merge Shapes (Shape Format ▸ Insert Shapes). */
  shapeGeometry?: ShapeGeometryCommands;
  /** Insert ▸ Equation, when equations can be typeset here. */
  equation?: {
    editor: EquationEditor;
    /** Starts a new equation at the caret, or in a new text box. */
    start: () => void;
    /** Inserts a built-in equation at once. */
    insertBuiltIn: (latex: string) => void;
  };
}

const RibbonContext = createContext<RibbonEnv>();

/** Gives ribbon tab contents shown outside the ribbon (the phone's ribbon sheet) their env. */
export function RibbonProvider(props: {
  env: RibbonEnv;
  children: JSX.Element;
}) {
  return (
    <RibbonContext.Provider value={props.env}>
      {props.children}
    </RibbonContext.Provider>
  );
}

export function useRibbon(): RibbonEnv {
  const env = useContext(RibbonContext);
  if (!env) throw new Error('RibbonProvider is required');
  return env;
}

export interface RibbonTab {
  id: string;
  label: string;
  /** Shown only for the current selection, highlighted. */
  contextual?: boolean;
  content: () => JSX.Element;
}

/**
 * Fits the open tab on one line as PowerPoint does: groups drop their
 * captions to icons one at a time, rightmost first, until the row fits
 * (`createLabelCollapse`, as the app's headers do), and get them back as it
 * widens. Whatever still doesn't fit scrolls.
 */
interface RibbonGroupEntry {
  id: string;
  element: () => HTMLElement | undefined;
}

/** Left to right on screen; a group not yet in the page goes last. */
function byPosition(a: RibbonGroupEntry, b: RibbonGroupEntry): number {
  const left = a.element();
  const right = b.element();
  if (!left || !right) return left ? -1 : right ? 1 : 0;
  return left.compareDocumentPosition(right) & Node.DOCUMENT_POSITION_FOLLOWING
    ? -1
    : 1;
}

function createRibbonFit() {
  const [row, setRow] = createSignal<HTMLDivElement>();
  const [groups, setGroups] = createSignal<readonly RibbonGroupEntry[]>([]);
  let next = 0;
  // Read when measuring, after the groups have their elements.
  const rightmostFirst = () =>
    [...groups()]
      .sort(byPosition)
      .reverse()
      .map((group) => group.id);
  const collapsed = createLabelCollapse(row, rightmostFirst, {
    watchContent: true,
  });
  const layout: RibbonLayout = {
    register(label, element) {
      const group = { id: `${label}#${next++}`, element };
      setGroups((all) => [...all, group]);
      onCleanup(() => setGroups((all) => all.filter((g) => g !== group)));
      return group.id;
    },
    collapsed,
  };
  return { setRow, layout };
}

export function Ribbon(props: {
  env: RibbonEnv;
  tabs: RibbonTab[];
  /** Kept in place while clicking, so typing continues afterwards. */
  keepFocus: boolean;
  start?: JSX.Element;
  end?: JSX.Element;
  /** Called with the id of the tab chosen. */
  onTabChange?: (id: string) => void;
  /**
   * The tab shown, when the view picks it (it then follows `onTabChange`
   * with the tab chosen).
   */
  active?: string;
  /** Receives a function that switches tabs (to show a contextual tab). */
  controller?: (setActive: (id: string) => void) => void;
}) {
  const [active, setActiveRaw] = createSignal('home');
  const [tablist, setTablist] = createSignal<HTMLDivElement>();
  const setActive = (id: string) => {
    setActiveRaw(id);
    props.onTabChange?.(id);
  };
  props.controller?.(setActive);
  const current = () =>
    props.tabs.find((t) => t.id === (props.active ?? active())) ??
    props.tabs[0];
  const { setRow, layout } = createRibbonFit();
  // A narrow strip scrolls: keep the open tab in view, however it was chosen
  // (a contextual tab opens for the selection). Only the strip scrolls.
  createEffect(
    on(
      () => [tablist(), current()?.id] as const,
      ([strip, id]) => {
        const tab = strip?.querySelector<HTMLElement>(
          `[data-testid="pptx-tab-${id}"]`
        );
        if (!strip || !tab) return;
        const start =
          tab.getBoundingClientRect().left -
          strip.getBoundingClientRect().left +
          strip.scrollLeft;
        const end = start + tab.offsetWidth;
        if (start < strip.scrollLeft) strip.scrollLeft = start;
        else if (end > strip.scrollLeft + strip.clientWidth)
          strip.scrollLeft = end - strip.clientWidth;
      }
    )
  );
  // Clicks must not move focus out of the text being edited.
  const holdFocus = (e: Event) => {
    const target = e.target as HTMLElement;
    if (
      props.keepFocus &&
      !(target instanceof HTMLInputElement) &&
      !(target instanceof HTMLSelectElement)
    )
      e.preventDefault();
  };
  return (
    <RibbonContext.Provider value={props.env}>
      <div
        class="flex shrink-0 flex-col border-edge-muted border-b bg-panel"
        data-testid="pptx-toolbar"
        data-pptx-region="ribbon"
        onPointerDown={holdFocus}
        onMouseDown={holdFocus}
      >
        <div class="flex h-8 items-center gap-1 px-2">
          <div class="flex shrink-0 items-center">{props.start}</div>
          <div
            ref={setTablist}
            role="tablist"
            aria-label="Ribbon"
            class="flex min-w-0 items-center overflow-x-auto [scrollbar-width:none]"
          >
            <For each={props.tabs}>
              {(tab) => (
                <button
                  type="button"
                  role="tab"
                  aria-selected={current()?.id === tab.id}
                  data-pptx-region-focus={current()?.id === tab.id || undefined}
                  data-testid={`pptx-tab-${tab.id}`}
                  class="relative h-8 shrink-0 whitespace-nowrap px-2.5 font-medium text-xs"
                  classList={{
                    'text-ink': current()?.id === tab.id,
                    'text-ink-muted hover:text-ink':
                      current()?.id !== tab.id && !tab.contextual,
                    'text-accent': !!tab.contextual,
                  }}
                  onClick={() => setActive(tab.id)}
                >
                  {tab.label}
                  <Show when={current()?.id === tab.id}>
                    <span class="absolute inset-x-2 bottom-0 h-0.5 rounded-full bg-accent" />
                  </Show>
                </button>
              )}
            </For>
          </div>
          <div class="min-w-0 flex-1" />
          <div class="flex shrink-0 items-center">{props.end}</div>
        </div>
        <div
          ref={setRow}
          role="toolbar"
          aria-label={current()?.label}
          data-testid="pptx-ribbon-row"
          class="flex h-10 items-center overflow-x-auto overflow-y-hidden px-1.5 [scrollbar-width:thin]"
        >
          <RibbonLayoutContext.Provider value={layout}>
            {/* Keyed by id: tab lists rebuilt for a new selection must not
                remount the open tab (and lose a field being typed in). */}
            <Show when={current()?.id} keyed>
              {(_id) => untrack(() => current()?.content())}
            </Show>
          </RibbonLayoutContext.Provider>
        </div>
      </div>
    </RibbonContext.Provider>
  );
}
