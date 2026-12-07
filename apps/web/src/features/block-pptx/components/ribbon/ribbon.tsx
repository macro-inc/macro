/**
 * PowerPoint's ribbon: the shared office ribbon (`OfficeRibbon`) with the
 * deck's tabs. What each control does comes from `RibbonEnv`.
 */

import type { PersistenceStorage } from '@app/lib/persistence';
import type { Swatch } from '@core/component/OfficeRibbon/controls';
import {
  OfficeRibbon,
  type RibbonTab,
} from '@core/component/OfficeRibbon/ribbon';
import type {
  DeckOutline,
  PresetPath,
  ShapeOutline,
  SlideOutline,
} from '@core/pptx-engine/types';
import { createContext, type JSX, useContext } from 'solid-js';
import type { PptxFontSource } from '../../core/font-source';
import type { DeckSetup } from '../../primitives/create-deck-setup';
import type { EditorCommands } from '../../primitives/create-editor-commands';
import type { EquationEditor } from '../../primitives/create-equation-editor';
import type { ViewOptionsState } from '../../primitives/create-view-options';
import { KeyTips } from './keytips';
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
  /** Whether the format pane is open (a phone shows it as a sheet). */
  formatPaneOpen: () => boolean;
  /** View ▸ Show: ruler, gridlines, guides, and grid snapping. */
  view: ViewOptionsState;
  /** The Selection Pane (Arrange ▸ Selection Pane, Alt+F10). */
  selectionPane: { open: () => boolean; toggle: () => void };
  /** Opens the Insert/Edit Link dialog for the text or shapes selected. */
  openLink: () => void;
  /** Starts the slide show; `presenter` opens Presenter View. */
  present: (fromCurrent: boolean, presenter?: boolean) => void;
  find: (replace: boolean) => void;
  /** The zoom the slide is drawn at, Fit included (1 = 100%). */
  zoomLevel: () => number;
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
  /** Where the Show tabs only choice is kept between visits. */
  tabsOnlyStorage?: PersistenceStorage<boolean>;
}) {
  return (
    <RibbonContext.Provider value={props.env}>
      <OfficeRibbon
        tabs={props.tabs}
        testIdPrefix="pptx"
        regionAttribute="data-pptx-region"
        keepFocus={props.keepFocus}
        refocus={() => props.env.refocus()}
        start={props.start}
        end={props.end}
        onTabChange={props.onTabChange}
        active={props.active}
        controller={props.controller}
        tabsOnlyStorage={props.tabsOnlyStorage}
        overlay={(ribbon) => <KeyTips ribbon={ribbon} />}
      />
    </RibbonContext.Provider>
  );
}
