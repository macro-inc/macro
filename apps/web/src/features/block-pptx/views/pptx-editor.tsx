/**
 * The presentation editor: ribbon, slide rail, the slide stage with
 * selection, in-place text, table, and SmartArt editing, right-click menus,
 * the format pane, speaker notes, find and replace, and the slide show.
 * Slide Master view edits masters and layouts with the same stage.
 */

import { useFlow, usePending } from '@app/observability/flow';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { MenuItem, MenuSeparator } from '@core/component/ContextMenu';
import { createOfficeImageDrop } from '@core/component/OfficeImageDrop/create-office-image-drop';
import { OfficeImageDropOverlay } from '@core/component/OfficeImageDrop/OfficeImageDropOverlay';
import {
  claimsOfficeDocumentClipboard,
  extractClipboardImageFiles,
  shouldPreferClipboardImages,
} from '@core/component/OfficeImageDrop/office-image-clipboard';
import { RibbonButton } from '@core/component/OfficeRibbon/controls';
import type { RibbonTab } from '@core/component/OfficeRibbon/ribbon';
import { toast } from '@core/component/Toast/Toast';
import { IS_MAC } from '@core/constant/isMac';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import type {
  CellRef,
  ChartDataRanges,
  ShapeOutline,
  SlideOutline,
  TextPos,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { isEditableInput } from '@core/util/isEditableInput';
import { lazy } from '@core/util/lazy';
import ArrowClockwise from '@icon/system/regular/arrow-clockwise.svg';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import ClipboardIcon from '@icon/system/regular/clipboard.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import CopySimple from '@icon/system/regular/copy-simple.svg';
import DownloadSimple from '@icon/system/regular/download-simple.svg';
import EyeSlash from '@icon/system/regular/eye-slash.svg';
import ImageSquare from '@icon/system/regular/image-square.svg';
import Layout from '@icon/system/regular/layout.svg';
import PaintBucket from '@icon/system/regular/paint-bucket.svg';
import PencilSimpleLine from '@icon/system/regular/pencil-simple-line.svg';
import Play from '@icon/system/regular/play.svg';
import Plus from '@icon/system/regular/plus.svg';
import Printer from '@icon/system/regular/printer.svg';
import Rectangle from '@icon/system/regular/rectangle.svg';
import Scissors from '@icon/system/regular/scissors.svg';
import SelectionAll from '@icon/system/regular/selection-all.svg';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import StackSimple from '@icon/system/regular/stack-simple.svg';
import Trash from '@icon/system/regular/trash.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { Telemetry } from '@macro-inc/observability';
import { Button } from '@ui/components/Button';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
  onMount,
  Show,
  untrack,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import {
  AnimationPane,
  AnimationPreview,
  AnimationTags,
} from '../components/animation-pane';
import { BackgroundDialog } from '../components/background-dialog';
import {
  CHART_CHOICES,
  ChartDataEditor,
  ChartDesignTab,
  ChartGallery,
  sampleChartData,
} from '../components/chart-controls';
import { CommentMarkers } from '../components/comment-markers';
import { CommentsPane } from '../components/comments-pane';
import { CropOverlay } from '../components/crop-overlay';
import { DeckSetupDialogs } from '../components/deck-setup-dialogs';
import { EditPointsOverlay } from '../components/edit-points-overlay';
import { EditorLayoutContext } from '../components/editor-layout';
import { EquationEditorPanel } from '../components/equation-editor';
import { ExportDialog } from '../components/export-dialog';
import { FindReplace } from '../components/find-replace';
import { FormatPane, type PaneSection } from '../components/format-pane';
import { GuidesOverlay } from '../components/guides';
import { LinkDialog } from '../components/link-dialog';
import { MasterRail } from '../components/master-rail';
import { MediaPlayButton, MediaPlayer } from '../components/media-player';
import { MenuContent, MenuSub, NoIcon } from '../components/menu';
import { NotesPanel } from '../components/notes-panel';
import { Collaborators, PeerSelections } from '../components/peer-presence';
import { PlaceholderOutlines } from '../components/placeholder-outlines';
import { PptxSkeleton } from '../components/pptx-skeleton';
import { PresenterView } from '../components/presenter-view';
import { PrintDialog } from '../components/print-dialog';
import { RenameLayoutDialog } from '../components/rename-layout-dialog';
import { AnimationsTab } from '../components/ribbon/animations-tab';
import { EquationTab } from '../components/ribbon/equation-tab';
import { HomeTab } from '../components/ribbon/home-tab';
import { InsertTab } from '../components/ribbon/insert-tab';
import {
  DesignTab,
  ShapeFormatTab,
  SlideShowTab,
  TransitionsTab,
  ViewTab,
} from '../components/ribbon/other-tabs';
import { PictureFormatTab } from '../components/ribbon/picture-format-tab';
import { ReviewTab } from '../components/ribbon/review-tab';
import { Ribbon, type RibbonEnv } from '../components/ribbon/ribbon';
import { SlideMasterTab } from '../components/ribbon/slide-master-tab';
import {
  TableDesignTab,
  TableLayoutTab,
} from '../components/ribbon/table-tabs';
import { Gridlines, Rulers } from '../components/rulers';
import { SectionHeaders, SectionMenuItems } from '../components/section-header';
import { SelectionOverlay } from '../components/selection-overlay';
import { SelectionPane } from '../components/selection-pane';
import { SlideRail } from '../components/slide-rail';
import { SlideStage } from '../components/slide-stage';
import { SlideShow } from '../components/slideshow';
import { SmartArtDialog } from '../components/smartart/smartart-dialog';
import { SmartArtMenuItems } from '../components/smartart/smartart-menu';
import { SmartArtStage } from '../components/smartart/smartart-stage';
import { SmartArtDesignTab } from '../components/smartart/smartart-tabs';
import { SpellSquiggles } from '../components/spell-squiggles';
import { SpellingPane } from '../components/spelling-pane';
import {
  type MenuTarget,
  StageMenuItems,
} from '../components/stage-context-menu';
import { TextTouchBar } from '../components/text-touch-bar';
import type { ChartSheetEdit } from '../context/chart-sheet-source';
import { usePptxEditorContext } from '../context/pptx-editor-context';
import { selectionAnnouncement, slideName } from '../core/announce';
import {
  caretSegment,
  comparePos,
  orderRange,
  positionAt,
  type SelectUnit,
  selectionQuads,
} from '../core/caret';
import {
  type ChartRangeRole,
  chartRangeRoles,
  sameRanges,
} from '../core/chart-sheet';
import { afterMove, type ClickRun, nextClick } from '../core/click-count';
import { ROTATE_CURSOR, resizeCursor } from '../core/cursors';
import {
  equationAt,
  equationOfSelection,
  equationSelection,
  insertedEquation,
  newEquation,
  sameEquation,
} from '../core/equations';
import { baseName } from '../core/export-images';
import {
  type Box,
  boxContains,
  boxOf,
  hitTest,
  type Point,
} from '../core/geometry';
import { linkAction, linkAt } from '../core/links';
import { deleteBlocker, type MasterPage } from '../core/master-view';
import { STANDARD_SWATCHES, themeGrid, themeSwatches } from '../core/palette';
import { type Rect, unionBounds } from '../core/selection';
import { clickSlide, type SlideSelection } from '../core/slide-selection';
import { nodeAt } from '../core/smartart';
import {
  anchorOf,
  boundaryAt,
  cellAt,
  cellBox,
  nextCell,
  rangeBox,
  tableGeometry,
} from '../core/table';
import { textBoxFromDrag } from '../core/text-box-tool';
import { changeCaseCommand, paragraphCommand } from '../core/text-commands';
import { createClipboard } from '../primitives/create-clipboard';
import { createComments } from '../primitives/create-comments';
import { createCropMode } from '../primitives/create-crop-mode';
import { createDeckSetup } from '../primitives/create-deck-setup';
import {
  canEditPoints,
  createEditPoints,
} from '../primitives/create-edit-points';
import {
  createEditorCommands,
  type LinkTarget,
} from '../primitives/create-editor-commands';
import { createEquationEditor } from '../primitives/create-equation-editor';
import { createFormatPainter } from '../primitives/create-format-painter';
import { createGuides } from '../primitives/create-guides';
import {
  createLatestSender,
  type LatestSender,
} from '../primitives/create-latest-sender';
import {
  createMasterView,
  pageAddressedEngine,
} from '../primitives/create-master-view';
import { createMediaUrls } from '../primitives/create-media-urls';
import { createPictureImages } from '../primitives/create-picture-images';
import { createPptxFontSource } from '../primitives/create-pptx-font-source';
import {
  createPptxShortcuts,
  type PptxShortcutHandlers,
} from '../primitives/create-pptx-shortcuts';
import { createPresentationSession } from '../primitives/create-presentation-session';
import { createRenderQueue } from '../primitives/create-render-queue';
import { createRightPane } from '../primitives/create-right-pane';
import {
  createSlideEditor,
  type DragState,
} from '../primitives/create-slide-editor';
import { createSmartArt } from '../primitives/create-smart-art';
import {
  createSpellCheck,
  type Squiggle,
} from '../primitives/create-spell-check';
import { createSpellingPane } from '../primitives/create-spelling-pane';
import { createStagePan, DOUBLE_TAP_MS } from '../primitives/create-stage-pan';
import { createThumbnails } from '../primitives/create-thumbnails';
import { createViewOptions } from '../primitives/create-view-options';
import { shapePicture } from '../primitives/export-pictures';
import { cycleRegion } from '../primitives/region-focus';
import { embeddedChartSheet } from '../queries/embedded-chart-sheet';

const STAGE_MARGIN = 32;

/** Pixel widths are rounded up so small resizes reuse renders. */
const quantize = (px: number) =>
  Math.min(4096, Math.max(256, Math.ceil(px / 64) * 64));

/** CSS pixels per point at 100% zoom (96 dpi). */
const PX_PER_PT = 96 / 72;

/** A cell being edited in a plain text field (when the engine can't lay it out). */
interface CellEdit {
  shape: ShapeOutline;
  row: number;
  col: number;
  text: string;
  rect: { x: number; y: number; w: number; h: number };
}

/** A cell range selected in a table. */
interface TableRange {
  shape: number;
  from: CellRef;
  to: CellRef;
}

/** A pointer gesture inside a table. */
type TableGesture =
  | { kind: 'cells'; shape: number; from: CellRef; at: Point; moved: boolean }
  /** Pressed on an unselected table: a drag moves it, a click edits the cell. */
  | { kind: 'frame'; shape: number; from: CellRef; at: Point }
  | {
      kind: 'border';
      shape: number;
      axis: 'col' | 'row';
      index: number;
      start: Point;
      current: Point;
    };

/** The format painter's pointer: an arrow with a brush, hot spot at the tip. */
const PAINT_CURSOR = `url("data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 28 28"><path d="M2 2v15l4-4 3 6 2-1-3-6h5z" fill="#fff" stroke="#000" stroke-width="1.2" stroke-linejoin="round"/><g transform="translate(12 10) scale(0.06)"><path d="M232,32a8,8,0,0,0-8-8c-44.08,0-89.31,49.71-114.43,82.63A60,60,0,0,0,32,164c0,30.88-19.54,44.73-20.47,45.37A8,8,0,0,0,16,224H92a60,60,0,0,0,57.37-77.57C182.3,121.31,232,76.08,232,32Z" fill="#fff" stroke="#000" stroke-width="18"/></g></svg>'
)}") 2 2, copy`;

/** The kinds of ranges a chart reads, in the colour key's order. */
function chartRoles(ranges: ChartDataRanges): ChartRangeRole[] {
  const present = new Set(chartRangeRoles(ranges).map((r) => r.role));
  const order: ChartRangeRole[] = [
    'name',
    'categories',
    'x',
    'values',
    'sizes',
  ];
  return order.filter((role) => present.has(role));
}

/** The Edit Data grid, loaded (with the spreadsheet grid and its
 * calculation engine) only when a chart's data opens. */
const ChartDataPanel = lazy(() => import('./chart-data-panel'));

export function PptxEditor() {
  const context = usePptxEditorContext();
  // The arrangement of the regions: desktop, or the phone's (chosen by the block's entry).
  const layout = useContext(EditorLayoutContext);
  const { engine } = context;
  /**
   * Viewing on a phone (its layout opens decks to view, with an Edit
   * button): nothing on the slide can be changed until Edit.
   */
  const [viewing, setViewing] = createSignal(!!layout.opensToView);
  const canEdit = () => context.canEdit() && !viewing();
  const readonly = () => !canEdit();

  const session = createPresentationSession({
    engine,
    persist: context.persist,
    storedVersion: context.storedVersion,
    canEdit,
    notifyError: context.notifyError,
    notifyInfo: context.notifyInfo,
    notifyWarning: context.notifyWarning,
    watchStoredFile: context.watchStoredFile,
    fetchLatest: context.fetchLatest,
    autosaveDelay: context.autosaveDelay,
  });
  const [loadError, setLoadError] = createSignal<string>();
  const flow = useFlow();
  const load = async () => {
    try {
      await flow.run(() => session.refresh());
    } catch (e) {
      setLoadError(e instanceof Error ? e.message : String(e));
    }
  };
  fireAndForget(load(), 'pptx-editor');

  const queue = createRenderQueue();
  const dpr = () =>
    typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1;

  // ---- stage geometry and zoom ---------------------------------------------

  let stageHost!: HTMLDivElement;
  const [hostSize, setHostSize] = createSignal({ w: 0, h: 0 });
  onMount(() => {
    const observer = new ResizeObserver(([entry]) => {
      const r = entry.contentRect;
      setHostSize({ w: r.width, h: r.height });
    });
    observer.observe(stageHost);
    onCleanup(() => observer.disconnect());
  });

  const slideW = () => session.outline()?.width ?? 960;
  const slideH = () => session.outline()?.height ?? 540;
  const [zoom, setZoomRaw] = createSignal<number | 'fit'>('fit');
  const fitScale = () => {
    const { w, h } = hostSize();
    if (w <= 0 || h <= 0) return 0;
    return Math.max(
      0.05,
      Math.min(
        (w - 2 * STAGE_MARGIN) / slideW(),
        (h - 2 * STAGE_MARGIN) / slideH()
      )
    );
  };
  /** CSS pixels per point. */
  const scale = () => {
    const z = zoom();
    if (hostSize().w <= 0) return 0;
    return z === 'fit' ? fitScale() : z * PX_PER_PT;
  };
  const setZoom = (z: number | 'fit') =>
    setZoomRaw(z === 'fit' ? 'fit' : Math.min(4, Math.max(0.1, z)));
  const zoomBy = (factor: number) => {
    const current = scale() / PX_PER_PT || 1;
    setZoom(current * factor);
  };
  const renderWidth = createMemo(() =>
    scale() > 0 ? quantize(slideW() * scale() * dpr()) : 0
  );
  const unit = () => 1 / Math.max(scale(), 0.01);

  const view = createViewOptions();
  /** View ▸ Guides: the deck's drawing guides over the slide. */
  const guides = createGuides({
    guides: () => session.outline()?.guides ?? [],
    layoutGuides: () => session.currentSlide()?.layoutGuides ?? [],
    slide: () => ({ w: slideW(), h: slideH() }),
    visible: () => view.options().drawingGuides,
    setVisible: (on) => view.set({ drawingGuides: on }),
    canEdit,
    apply: (list) => session.apply([{ op: 'setGuides', guides: list }]),
  });
  /** Whether Slide Master view is open (masters and layouts on the stage). */
  const masterActive = () => session.view() === 'master';
  /**
   * The engine the stage and its tools read through: in Slide Master view
   * their slide indexes address the masters and layouts shown.
   */
  const viewEngine = pageAddressedEngine(engine, () =>
    masterActive() ? session.outline()?.slides.map((s) => s.id) : undefined
  );
  const editor = createSlideEditor({
    engine: viewEngine,
    session,
    queue,
    canEdit,
    renderWidth,
    pointsPerPixel: unit,
    snap: () => ({
      guides: view.options().guides,
      grid: view.options().snapToGrid ? view.options().gridSpacing : undefined,
      drawingGuides: guides.snapLines(),
    }),
    trace: flow,
  });
  // Holds the view's flow until the first slide is on the stage (or the deck
  // turns out to have none, or loading failed).
  usePending('pptx.first_slide', () => {
    if (loadError() !== undefined) return false;
    const outline = session.outline();
    if (!outline) return true;
    return outline.slides.length > 0 && !editor.firstRenderSettled();
  });
  /**
   * Latches once the first slide has painted (or failed to), the deck failed
   * to open, or it has no slides; the skeleton covers the editor until then.
   */
  const painted = createMemo<boolean>(
    (done) =>
      done ||
      editor.baseSettled() ||
      !!loadError() ||
      session.outline()?.slides.length === 0,
    false
  );

  // ---- tables ----------------------------------------------------------------

  const [tableRange, setTableRange] = createSignal<TableRange | null>(null);
  let tableGesture: TableGesture | null = null;
  const [borderGuide, setBorderGuide] = createSignal<TableGesture | null>(null);
  /** The table the selection is in (one selected table shape). */
  const selectedTable = () => {
    const edit = editor.editing();
    const shape = edit ? editor.findShape(edit.shape) : editor.selectedShape();
    return shape?.kind === 'table' && shape.table ? shape : undefined;
  };
  /** The cells table commands act on: a range, the edited cell, or all. */
  const tableTarget = () => {
    const shape = selectedTable();
    if (!shape) return undefined;
    const range = tableRange();
    if (range && range.shape === shape.id)
      return { shape, from: range.from, to: range.to };
    const cell = editor.editing()?.cell;
    if (cell) return { shape, from: cell, to: cell };
    const rows = shape.table?.rowHeights.length ?? 1;
    const cols = shape.table?.columnWidths.length ?? 1;
    return {
      shape,
      from: { row: 0, col: 0 },
      to: { row: rows - 1, col: cols - 1 },
    };
  };
  const selectWholeRows = () => {
    const t = tableTarget();
    if (!t) return;
    const cols = t.shape.table?.columnWidths.length ?? 1;
    editor.stopEditing();
    setTableRange({
      shape: t.shape.id,
      from: { row: Math.min(t.from.row, t.to.row), col: 0 },
      to: { row: Math.max(t.from.row, t.to.row), col: cols - 1 },
    });
  };
  const selectWholeColumns = () => {
    const t = tableTarget();
    if (!t) return;
    const rows = t.shape.table?.rowHeights.length ?? 1;
    editor.stopEditing();
    setTableRange({
      shape: t.shape.id,
      from: { row: 0, col: Math.min(t.from.col, t.to.col) },
      to: { row: rows - 1, col: Math.max(t.from.col, t.to.col) },
    });
  };
  const selectWholeTable = () => {
    const shape = selectedTable();
    if (!shape) return;
    editor.stopEditing();
    setTableRange({
      shape: shape.id,
      from: { row: 0, col: 0 },
      to: {
        row: (shape.table?.rowHeights.length ?? 1) - 1,
        col: (shape.table?.columnWidths.length ?? 1) - 1,
      },
    });
  };

  // ---- presence (collaborative presentations) -----------------------------

  const collaboration = context.collaboration;
  /** Where this person is, as a stable key (keystrokes do not change it). */
  const whereabouts = createMemo(() => {
    const slide = session.currentSlide();
    const ids = editor.selectedIds();
    return slide
      ? `${slide.id}:${ids.join(',')}:${editor.editing() ? 1 : 0}`
      : '';
  });
  // Sharing it with the presence channel syncs an external system.
  createEffect(
    on(whereabouts, (key) => {
      if (!collaboration) return;
      const [slide, shapes, editing] = key.split(':');
      collaboration.setSelection(
        key
          ? {
              slide: Number(slide),
              shapes: shapes ? shapes.split(',').map(Number) : [],
              editing: editing === '1',
            }
          : undefined
      );
    })
  );
  onCleanup(() => collaboration?.setSelection(undefined));
  const peersOn = (slideId: number) =>
    collaboration?.peers().filter((p) => p.selection.slide === slideId) ?? [];

  /** CSS width thumbnails are drawn at: wider in the slide sorter. */
  const thumbnailWidth = () => (sorter() ? 280 : masterActive() ? 176 : 150);
  const thumbnails = createThumbnails({
    engine: viewEngine,
    session,
    queue,
    width: () => Math.round(thumbnailWidth() * dpr()),
  });

  // ---- focus ---------------------------------------------------------------

  let input!: HTMLTextAreaElement;
  let stage!: HTMLDivElement;
  const focusInput = () => input?.focus({ preventScroll: true });
  const focusStage = () => stage?.focus({ preventScroll: true });
  const refocus = () => (editor.editing() ? focusInput() : focusStage());
  /** The stage's accessible name: the slide (or layout) being edited. */
  const stageName = () =>
    slideName(
      session.slideIndex(),
      session.outline()?.slides.length ?? 0,
      session.currentSlide()?.title,
      masterActive() ? 'Layout' : 'Slide'
    );
  /**
   * Where focus goes once the slide's context menu has closed, when the
   * chosen item opened somewhere to type: the menu holds focus until then,
   * and would hand it back to the slide.
   */
  let focusAfterMenu: (() => void) | undefined;
  /**
   * The editor control focused last (the ribbon button, thumbnail or stage a
   * dialog or the show was opened from); closing them returns focus there.
   */
  let lastFocus: HTMLElement | null = null;
  const returnFocus = () => {
    const target = lastFocus;
    if (target?.isConnected && target !== stage && !stage?.contains(target))
      target.focus({ preventScroll: true });
    else refocus();
  };

  const startEditing = async (shape: number, at?: Point, unit?: SelectUnit) => {
    setTableRange(null);
    const started = editor.startEditing(shape, at, undefined, unit);
    // Editing begins at once; its text loads after. Keys pressed meanwhile
    // go to the text, whose commands wait for it and run in order.
    if (editor.editing()) focusInput();
    await started;
    focusInput();
  };
  const stopEditing = () => {
    editor.stopEditing();
    focusStage();
  };
  /** Keys typed until `start` begins editing go into that text, in order. */
  const expectText = (start: Promise<unknown>) => {
    editor.expectEditing(start);
    focusInput();
    // No edit began (a failed insert, a table gone): the keyboard goes back.
    fireAndForget(
      (async () => {
        try {
          await start;
        } finally {
          if (!editor.editing()) refocus();
        }
      })(),
      'pptx-editor'
    );
  };

  const toSlide = (e: { clientX: number; clientY: number }): Point => {
    const rect = stage.getBoundingClientRect();
    const s = scale() || 1;
    return { x: (e.clientX - rect.left) / s, y: (e.clientY - rect.top) / s };
  };

  // ---- equations -------------------------------------------------------------

  /**
   * Switches the ribbon to a tab. The ribbon replaces this once it is built;
   * a layout without one (phones) follows `ribbonTab` instead.
   */
  let showRibbonTab: (id: string) => void = (id) => setRibbonTab(id);
  /** The equation the text selection covers, as laid out. */
  const selectedEq = createMemo(
    () => {
      const slide = session.currentSlide();
      return slide
        ? equationOfSelection(slide.id, editor.editing())
        : undefined;
    },
    undefined,
    { equals: sameEquation }
  );
  const selectEquation = (e: { paragraph: number; index: number }) => {
    const range = equationSelection(e);
    editor.selectText(range.anchor, range.focus);
  };
  const equations = createEquationEditor({
    engine,
    registerPending: session.registerPending,
    selected: selectedEq,
    apply: async (ops, group) => {
      const result = await session.apply(ops, group);
      if (editor.editing()) await editor.refreshEditing();
      return result;
    },
    onInserted: async (where, result) => {
      if (where.kind === 'box') {
        const shape = result?.created.find((c) => c.shape != null)?.shape;
        if (shape == null) return;
        await startEditing(shape);
        selectEquation({ paragraph: 0, index: 0 });
      } else {
        const found = insertedEquation(editor.editing()?.layout, where.at);
        if (found) selectEquation(found);
      }
      showRibbonTab('equation');
    },
    onClose: () => refocus(),
  });
  /** Where a new equation goes: the caret (taking selected text), or a new box. */
  const equationPoint = () => {
    const slide = session.currentSlide();
    return slide && !readonly()
      ? newEquation(slide.id, editor.editing(), editor.selectedText())
      : undefined;
  };
  /** Insert ▸ Equation (Alt+=): a new equation, or the selected one's text. */
  const startEquation = () => {
    if (selectedEq()) {
      equations.reveal(true);
      showRibbonTab('equation');
      return;
    }
    const point = equationPoint();
    if (!point) return;
    equations.openNew(point.where, point.text, point.display);
    showRibbonTab('equation');
  };
  /** Inserts a built-in equation where a new one would go. */
  const insertBuiltInEquation = (latex: string) => {
    const point = equationPoint();
    if (!point) return;
    equations.openNew(point.where, latex, point.display);
    fireAndForget(equations.commit(), 'pptx-editor');
  };
  /** Selects the equation under a point of the text being edited. */
  const pickEquationAt = (at: Point, focusText = false): boolean => {
    const layout = editor.editing()?.layout;
    const found = layout && equationAt(layout, at);
    if (!found) return false;
    selectEquation(found);
    equations.reveal(focusText);
    return true;
  };

  // ---- slide selection (rail and sorter) -------------------------------------

  const [slideSelection, setSlideSelection] = createSignal<SlideSelection>({
    ids: [],
    anchor: -1,
  });
  /** Selected slide ids in deck order; the current slide alone by default. */
  const selectedSlideIds = createMemo(() => {
    const current = session.currentSlide();
    if (!current) return [];
    const ids = new Set(slideSelection().ids);
    const list = (session.outline()?.slides ?? [])
      .map((s) => s.id)
      .filter((id) => ids.has(id));
    return list.includes(current.id) ? list : [current.id];
  });
  const selectSlide = (
    index: number,
    mods: { shift: boolean; toggle: boolean }
  ) => {
    const slides = session.outline()?.slides ?? [];
    const id = slides[index]?.id;
    const current = session.currentSlide()?.id;
    if (id === undefined || current === undefined) return;
    const ids = selectedSlideIds();
    const anchor = ids.includes(slideSelection().anchor)
      ? slideSelection().anchor
      : current;
    const next = clickSlide(
      slides.map((s) => s.id),
      { ids, anchor },
      id,
      mods
    );
    setSlideSelection(next);
    const focus = next.ids.includes(id) ? id : next.ids[next.ids.length - 1];
    const at = slides.findIndex((s) => s.id === focus);
    if (at >= 0) editor.goToSlide(at);
  };
  const selectAllSlides = () => {
    const slides = session.outline()?.slides ?? [];
    setSlideSelection({
      ids: slides.map((s) => s.id),
      anchor: session.currentSlide()?.id ?? -1,
    });
  };
  /** Selects these slides (a section's); the first becomes current. */
  const selectSlides = (ids: number[]) => {
    const slides = session.outline()?.slides ?? [];
    const first = slides.findIndex((s) => ids.includes(s.id));
    if (first < 0) return;
    setSlideSelection({ ids, anchor: slides[first].id });
    editor.goToSlide(first);
  };

  // ---- commands -------------------------------------------------------------

  const commands = createEditorCommands({
    session,
    editor,
    context,
    readonly,
    slideSize: () => ({ w: slideW(), h: slideH() }),
    // A command refocuses once its change has applied, by which time the
    // user may have opened another menu; taking focus would close it. The
    // menu the command came from (a field still open in it) closes as before.
    refocusLater: () => {
      const menu = openRibbonMenu();
      return () => {
        const now = openRibbonMenu();
        if (!now || now === menu) refocus();
      };
    },
    startEditing: (id) => fireAndForget(startEditing(id), 'pptx-editor'),
    expectText,
    tableTarget,
    slideSelection: selectedSlideIds,
    collaborative: () => !!engine.collaborative,
  });

  const deckSetup = createDeckSetup({
    session,
    commands,
    canEdit,
    // Header & Footer applies to the slides, whatever view is open.
    selectedSlideIds: () =>
      session.view() === 'master'
        ? (session.deck()?.slides.map((s) => s.id) ?? [])
        : selectedSlideIds(),
    selectSlides,
  });

  // SmartArt: the selected graphic and node, the Text Pane, and its edits.
  const smartArt = createSmartArt({
    apply: (ops, group) => session.apply(ops, group),
    registerPending: session.registerPending,
    slide: session.currentSlide,
    selection: () => editor.selection(),
    select: (id) => editor.select(id),
    slideSize: () => ({ w: slideW(), h: slideH() }),
    themeColors: () => session.outline()?.themeColors ?? [],
    readonly,
    previews: engine.smartArtPreviews,
    catalog: engine.smartArtCatalog,
  });

  const [railFocused, setRailFocused] = createSignal(false);
  const clipboard = createClipboard({
    engine: viewEngine,
    session,
    editor,
    commands,
    notifyError: context.notifyError,
    railSelection: () => (railFocused() ? selectedSlideIds() : undefined),
  });

  const painter = createFormatPainter({ engine: viewEngine, session, editor });

  // Picture Format: the pictures' original images and crop mode.
  const pictureImages = createPictureImages({ engine: viewEngine, session });
  const crop = createCropMode({
    engine: viewEngine,
    session,
    editor,
    queue,
    canEdit,
    renderWidth,
    onExit: () => queueMicrotask(focusStage),
  });
  // Shape Format ▸ Edit Shape ▸ Edit Points.
  const editPoints = createEditPoints({
    engine,
    session,
    editor,
    canEdit,
    onExit: () => queueMicrotask(focusStage),
  });

  // ---- Slide Master view ------------------------------------------------------

  const master = createMasterView({
    session,
    editor,
    slideSize: () => ({ w: slideW(), h: slideH() }),
    notifyError: context.notifyError,
  });
  /** View ▸ Slide Master: the deck's masters and layouts on the stage. */
  const openSlideMaster = async () => {
    if (masterActive()) return;
    painter.cancel();
    setSorterRaw(false);
    setFind(null);
    rightPane.close('animations');
    setPreviewing(false);
    setCellEdit(null);
    setTableRange(null);
    setRibbonTab('slide-master');
    await master.enter();
    queueMicrotask(focusStage);
  };
  /** Close Master View: back to the slides, normal view state intact. */
  const closeSlideMaster = async () => {
    if (!masterActive()) return;
    painter.cancel();
    setCellEdit(null);
    setTableRange(null);
    await master.close();
    setRibbonTab('home');
    queueMicrotask(focusStage);
  };
  const masterView = { ...master, close: closeSlideMaster };
  /** The slide position deck-wide tools start from (the first in Slide Master view). */
  const slidePosition = () => (masterActive() ? 0 : session.slideIndex());

  // ---- table cell editing ---------------------------------------------------

  const [cellEdit, setCellEdit] = createSignal<CellEdit | null>(null);
  const commitCell = async (value: string) => {
    const edit = cellEdit();
    const slide = session.currentSlide();
    setCellEdit(null);
    if (!edit || !slide || value === edit.text) return;
    await session.apply([
      {
        op: 'setCellText',
        slide: slide.id,
        shape: edit.shape.id,
        row: edit.row,
        col: edit.col,
        text: value,
      },
    ]);
  };

  /** Puts the caret in a cell (in place when the engine lays cells out). */
  const editCell = async (
    shape: ShapeOutline,
    ref: CellRef,
    at?: Point,
    selectAll = false
  ) => {
    const g = tableGeometry(shape);
    if (!g || readonly()) return;
    const anchor = anchorOf(shape, ref);
    const bounds = cellBox(shape, g, anchor);
    setTableRange(null);
    const started = editor.startEditing(shape.id, at, {
      ref: anchor,
      bounds,
      selectAll,
    });
    // As in `startEditing`: keys pressed while the cell loads go to it.
    if (editor.editing()) focusInput();
    await started;
    if (editor.editing()?.layout) {
      focusInput();
      return;
    }
    // No cell layout from the engine: edit the cell's text in a field.
    editor.stopEditing();
    editor.select(shape.id);
    setCellEdit({
      shape,
      row: anchor.row,
      col: anchor.col,
      text: shape.table?.rows[anchor.row]?.[anchor.col] ?? '',
      rect: bounds,
    });
  };

  /**
   * Tab while editing text: the next cell in a table, else one outline level
   * in (Shift: back, out).
   */
  const tabKey = (back: boolean) =>
    editor.inTurn(async () => {
      if (editor.editing()?.cell) {
        await tabCell(back ? -1 : 1);
        return;
      }
      const level = commands.paragraphStyle()?.level ?? 0;
      await editor.formatWith((t, range) =>
        paragraphCommand(t, range ?? null, {
          level: Math.max(0, Math.min(8, level + (back ? -1 : 1))),
        })
      );
    });

  /** Tab/Shift+Tab between cells; Tab past the last cell adds a row. */
  const tabCell = async (direction: 1 | -1) => {
    const edit = editor.editing();
    const shape = edit && editor.findShape(edit.shape);
    if (!edit?.cell || !shape) return;
    const next = nextCell(shape, edit.cell, direction);
    if (next) {
      await editCell(shape, next, undefined, true);
      return;
    }
    if (direction < 0) return;
    const slide = session.currentSlide();
    if (!slide) return;
    const rows = shape.table?.rowHeights.length ?? 0;
    const adding = (async () => {
      editor.stopEditing();
      await session.apply([
        { op: 'insertTableRow', slide: slide.id, shape: shape.id, at: rows },
      ]);
      const updated = editor.findShape(shape.id);
      if (updated) await editCell(updated, { row: rows, col: 0 });
    })();
    // Keys typed while the row is added go into its first cell.
    expectText(adding);
    await adding;
  };

  /** The table (and cell) under a point, when a click should go to its cells. */
  const tableHit = (at: Point) => {
    const slide = session.currentSlide();
    const hit = slide ? hitTest(slide.shapes, at) : undefined;
    if (hit?.kind !== 'table' || !hit.table || hit.rotation) return undefined;
    const g = tableGeometry(hit);
    if (!g) return undefined;
    // The frame's edge moves the table; inside, clicks go to cells.
    const edge = 4 * unit();
    const nearEdge =
      at.x - g.xs[0] < edge ||
      g.xs[g.xs.length - 1] - at.x < edge ||
      at.y - g.ys[0] < edge ||
      g.ys[g.ys.length - 1] - at.y < edge;
    const cell = cellAt(g, at);
    if (!cell || nearEdge) return undefined;
    return { shape: hit, g, cell };
  };

  // ---- guides ----------------------------------------------------------------

  /**
   * The deck guide under the pointer (3 px), unless a selected shape or the
   * text being edited is there: those keep the click.
   */
  const guideUnder = (at: Point): number | undefined => {
    if (crop.active()) return undefined;
    const index = guides.hit(at, 3 * unit());
    if (index === undefined) return undefined;
    const edit = editor.editing();
    const shapeEdited = edit && editor.findShape(edit.shape);
    const edited = edit?.bounds ?? (shapeEdited && boxOf(shapeEdited));
    if (edited && boxContains(edited, at)) return undefined;
    const shape = hitTest(session.currentSlide()?.shapes ?? [], at, 0);
    if (shape && editor.selectedIds().includes(shape.id)) return undefined;
    return index;
  };
  /** The orientation of the guide under the pointer (for its cursor). */
  const [guideHover, setGuideHover] = createSignal<
    'horizontal' | 'vertical' | undefined
  >();
  /** Abandons the stage's pointer gesture (a drag, marquee or guide). */
  const cancelStageGesture = () => {
    draggedEnd = null;
    textBoxStart = null;
    setTextBoxPreview(null);
    guides.cancel();
    tableGesture = null;
    setBorderGuide(null);
    editor.cancelDrag();
  };
  /**
   * Zooms by `factor` keeping the slide point under the client point (x, y)
   * where it is. It reads the slide's own place before and after, so the
   * canvas margins and the centering at fit don't shift it.
   */
  const zoomAt = (factor: number, x: number, y: number) => {
    const before = scale();
    if (before <= 0) return;
    const from = stage.getBoundingClientRect();
    const slideX = (x - from.left) / before;
    const slideY = (y - from.top) / before;
    zoomBy(factor);
    const to = stage.getBoundingClientRect();
    stageHost.scrollLeft += to.left + slideX * scale() - x;
    stageHost.scrollTop += to.top + slideY * scale() - y;
  };
  const pan = createStagePan({
    host: () => stageHost,
    canHoldSpace: () => {
      if (presenting() !== null || editor.editing()) return false;
      // Only the stage itself: Space elsewhere keeps its page meaning.
      const active = document.activeElement;
      return active === stage || active === stageHost;
    },
    touch: {
      // The slide and the background around it, not the panels over it.
      ownsTarget: (target) =>
        target === stageHost ||
        (target instanceof Element &&
          !!target.closest('[data-stage-canvas]') &&
          !target.closest('[data-stage-panel]')),
      stage: () => stage,
      holdCanvas: () => setMenuTarget({ kind: 'canvas' }),
      onContent: (e) => {
        // A handle (or its finger target) is the stage's.
        if (e.target instanceof SVGElement && e.target.closest('svg'))
          return true;
        const slide = session.currentSlide();
        return !!slide && !!hitTest(slide.shapes, toSlide(e));
      },
      zoomed: () =>
        zoom() !== 'fit' &&
        (stageHost.scrollWidth > stageHost.clientWidth ||
          stageHost.scrollHeight > stageHost.clientHeight),
      zoomAt,
      fit: () => setZoom('fit'),
      holdText: (e) => {
        // A finger held in the text being edited selects the word there
        // (the slide's menu is for a press outside it). Handles and the
        // selection's knobs are dragged, not held.
        const edit = editor.editing();
        if (!edit?.layout || draggedEnd || e.target instanceof SVGElement)
          return false;
        const shape = editor.findShape(edit.shape);
        const box = edit.bounds ?? (shape && boxOf(shape));
        const at = toSlide(e);
        if (!box || !boxContains(box, at, 2)) return false;
        if (!positionAt(edit.layout, at)) return false;
        editor.pointerDown(at, { shift: false, clicks: 2 });
        fireAndForget(editor.pointerUp(), 'pptx-editor');
        return true;
      },
      settle: () => {
        if (zoom() !== 'fit' && scale() < fitScale()) setZoom('fit');
      },
      swipe: (direction) => {
        const count = session.outline()?.slides.length ?? 0;
        const to = session.slideIndex() + direction;
        if (to >= 0 && to < count) editor.goToSlide(to);
      },
    },
  });
  /** While a handle is dragged, the pointer keeps that handle's cursor. */
  const handleDragCursor = () => {
    const drag = editor.drag();
    if (drag?.kind === 'rotate') return ROTATE_CURSOR;
    if (drag?.kind === 'resize' && drag.handle)
      return resizeCursor(drag.handle, drag.origin.rotation);
    return undefined;
  };

  const guideCursor = () => {
    const orient = guides.drag()?.orient ?? guideHover();
    return orient === 'vertical'
      ? 'col-resize'
      : orient === 'horizontal'
        ? 'row-resize'
        : undefined;
  };

  // ---- pointer ---------------------------------------------------------------

  let clickRun: ClickRun | null = null;
  /**
   * A finger's press on the one selected text shape. Lifted without moving,
   * it edits the shape with the caret there, as PowerPoint does on touch; a
   * first tap only selects.
   */
  let tapToEdit: { id: number; at: Point; pointer: number } | null = null;
  /** The last finger tap on a shape, to tell a double tap from two taps. */
  let lastShapeTap: { id: number; time: number } | null = null;
  /** The shape a single tap just opened, which the double tap it starts may still select a word in. */
  let tapOpened: { id: number; time: number } | null = null;
  const shapeAt = (at: Point) => {
    const slide = session.currentSlide();
    return slide ? hitTest(slide.shapes, at) : undefined;
  };
  // A press anywhere off the slide (the Format button, a sheet) between two
  // taps on a shape makes the second a tap of its own, not a double tap.
  onMount(() => {
    const forgetShapeTap = (e: PointerEvent) => {
      if (!(e.target instanceof Node && stage?.contains(e.target)))
        lastShapeTap = null;
    };
    document.addEventListener('pointerdown', forgetShapeTap, true);
    onCleanup(() =>
      document.removeEventListener('pointerdown', forgetShapeTap, true)
    );
  });

  /** Where an armed Insert ▸ Text box press started, while it is held. */
  let textBoxStart: Point | null = null;
  const [textBoxPreview, setTextBoxPreview] = createSignal<Rect | null>(null);
  const slideSize = () => ({ w: slideW(), h: slideH() });

  const onPointerDown = (e: PointerEvent) => {
    tapToEdit = null;
    if (e.button !== 0) {
      clickRun = null;
      return;
    }
    if (e.pointerType === 'touch' && !readonly() && !editor.editing()) {
      const at = toSlide(e);
      const hit = shapeAt(at);
      const selected = editor.selection();
      if (
        hit?.textEditable &&
        !hit.smartArt &&
        hit.kind !== 'table' &&
        selected.length === 1 &&
        selected[0].id === hit.id
      )
        tapToEdit = { id: hit.id, at, pointer: e.pointerId };
    }
    if (cellEdit())
      fireAndForget(
        commitCell(
          (document.getElementById('pptx-cell-input') as HTMLTextAreaElement)
            ?.value ?? ''
        ),
        'pptx-editor'
      );
    const at = toSlide(e);
    if (painter.active() && paintAt(at)) {
      clickRun = null;
      e.preventDefault();
      return;
    }
    stage.setPointerCapture(e.pointerId);
    if (commands.textBoxTool.armed() && !readonly()) {
      e.preventDefault();
      if (editor.editing()) editor.stopEditing();
      clickRun = null;
      textBoxStart = at;
      setTextBoxPreview(textBoxFromDrag(at, at, slideSize()));
      return;
    }
    const toggle = e.metaKey || e.ctrlKey;
    // A click on the slide stops a clip playing over it.
    setPlaying(undefined);
    const guide = guideUnder(at);
    if (guide !== undefined) {
      // A click outside the text being edited ends editing; Ctrl+drag
      // copies the guide, as in PowerPoint.
      if (editor.editing()) editor.stopEditing();
      clickRun = null;
      guides.begin(guide, at, toggle);
      e.preventDefault();
      focusStage();
      return;
    }
    // Ctrl+click follows a link in the text being edited, as in PowerPoint.
    const editLayout = editor.editing()?.layout;
    if (toggle && editLayout) {
      const pos = positionAt(editLayout, at);
      const link = pos && linkAt(editLayout, pos);
      if (link) {
        clickRun = null;
        e.preventDefault();
        followLink(link);
        return;
      }
    }
    // Only presses that reach text count toward a double or triple click.
    clickRun = nextClick(clickRun, {
      x: e.clientX,
      y: e.clientY,
      time: e.timeStamp,
      button: e.button,
    });
    const clicks = clickRun.count;
    const t = !e.shiftKey && !toggle && !readonly() ? tableHit(at) : undefined;
    if (t) {
      const edit = editor.editing();
      const sameCell =
        edit?.shape === t.shape.id &&
        edit.cell &&
        anchorOf(t.shape, edit.cell).row === anchorOf(t.shape, t.cell).row &&
        anchorOf(t.shape, edit.cell).col === anchorOf(t.shape, t.cell).col;
      // A column or row border of the selected table resizes it.
      const border =
        editor.selectedShape()?.id === t.shape.id
          ? boundaryAt(t.g, at, 3 * unit())
          : undefined;
      if (border) {
        tableGesture = {
          kind: 'border',
          shape: t.shape.id,
          axis: border.kind,
          index: border.index,
          start: at,
          current: at,
        };
        setBorderGuide(tableGesture);
        e.preventDefault();
        return;
      }
      if (sameCell) {
        editor.pointerDown(at, { shift: false, clicks });
        e.preventDefault();
        focusInput();
        tableGesture = {
          kind: 'cells',
          shape: t.shape.id,
          from: t.cell,
          at,
          moved: false,
        };
        return;
      }
      // A table that isn't selected yet is grabbed whole: dragging moves it,
      // a click puts the caret in the cell. Once selected, drags pick cells.
      if (!editor.selectedIds().includes(t.shape.id)) {
        if (edit) editor.stopEditing();
        setTableRange(null);
        editor.pointerDown(at, { shift: false, clicks });
        tableGesture = { kind: 'frame', shape: t.shape.id, from: t.cell, at };
        e.preventDefault();
        focusStage();
        return;
      }
      if (edit) editor.stopEditing();
      editor.select(t.shape.id);
      setTableRange(null);
      tableGesture = {
        kind: 'cells',
        shape: t.shape.id,
        from: t.cell,
        at,
        moved: false,
      };
      e.preventDefault();
      focusStage();
      return;
    }
    tableGesture = null;
    setTableRange(null);
    // The second press of a double-click on text starts editing with the
    // word selected while still down, so a drag from it selects by words
    // instead of moving the shape. A finger's tap then drag moves the shape,
    // as on phones and tablets.
    const slide = session.currentSlide();
    const hit =
      clicks === 2 &&
      e.pointerType !== 'touch' &&
      !e.shiftKey &&
      !toggle &&
      !readonly() &&
      !editor.editing()
        ? slide && hitTest(slide.shapes, at)
        : undefined;
    if (
      hit?.textEditable &&
      hit.kind !== 'chart' &&
      hit.kind !== 'table' &&
      !hit.smartArt
    ) {
      e.preventDefault();
      fireAndForget(
        (async () => {
          await editor.startEditing(hit.id, at, undefined, 'word', true);
          pickEquationAt(at);
        })(),
        'pptx-editor'
      );
      focusInput();
      return;
    }
    // A click on a selected SmartArt graphic picks the node under it.
    if (!e.shiftKey && !toggle)
      smartArt.pointerDown(slide ? hitTest(slide.shapes, at) : undefined, at);
    editor.pointerDown(at, { shift: e.shiftKey, toggle, clicks });
    if (editor.editing()) {
      e.preventDefault();
      focusInput();
      // A click on an equation selects it whole (double-click edits its text).
      if (!e.shiftKey) pickEquationAt(at, clicks >= 2);
    } else {
      focusStage();
    }
  };

  /**
   * A click while the format painter is armed paints the shape under it
   * (text being edited is painted by selecting it instead). True when the
   * click was taken.
   */
  const paintAt = (at: Point): boolean => {
    const slide = session.currentSlide();
    const hit = slide ? hitTest(slide.shapes, at) : undefined;
    const edit = editor.editing();
    if (edit && hit?.id === edit.shape) return false;
    if (!hit) {
      painter.cancel();
      return false;
    }
    if (edit) editor.stopEditing();
    editor.select(hit.id);
    focusStage();
    fireAndForget(painter.paintShapes([hit]), 'pptx-editor');
    return true;
  };

  const onPointerMove = (e: PointerEvent) => {
    if (moveSelectionEnd(e)) return;
    const at = toSlide(e);
    if (!stage.hasPointerCapture(e.pointerId)) {
      const index = painter.active() ? undefined : guideUnder(at);
      setGuideHover(
        index === undefined
          ? undefined
          : session.outline()?.guides?.[index]?.orient
      );
      return;
    }
    clickRun = afterMove(clickRun, { x: e.clientX, y: e.clientY });
    if (textBoxStart) {
      setTextBoxPreview(textBoxFromDrag(textBoxStart, at, slideSize()));
      return;
    }
    if (guides.drag()) {
      guides.move(at, { copy: e.ctrlKey || e.metaKey, free: e.altKey });
      return;
    }
    const g = tableGesture;
    if (g?.kind === 'border') {
      g.current = at;
      setBorderGuide({ ...g });
      return;
    }
    if (g?.kind === 'frame') {
      editor.pointerMove(at, { shift: e.shiftKey, alt: e.altKey });
      return;
    }
    if (g?.kind === 'cells') {
      const shape = editor.findShape(g.shape);
      const geometry = shape && tableGeometry(shape);
      const cell = geometry && cellAt(geometry, at);
      if (!cell) return;
      if (cell.row !== g.from.row || cell.col !== g.from.col || g.moved) {
        if (!g.moved && editor.editing()) editor.stopEditing();
        g.moved = true;
        setTableRange({ shape: g.shape, from: g.from, to: cell });
      } else if (editor.editing()) {
        editor.pointerMove(at, { shift: e.shiftKey });
      }
      return;
    }
    editor.pointerMove(at, { shift: e.shiftKey, alt: e.altKey });
  };

  const onPointerUp = (e: PointerEvent) => {
    const tap =
      tapToEdit?.pointer === e.pointerId && !editor.drag()?.active
        ? tapToEdit
        : null;
    tapToEdit = null;
    if (stage.hasPointerCapture(e.pointerId))
      stage.releasePointerCapture(e.pointerId);
    if (draggedEnd) {
      draggedEnd = null;
      return;
    }
    if (textBoxStart) {
      const box = textBoxFromDrag(textBoxStart, toSlide(e), slideSize());
      textBoxStart = null;
      setTextBoxPreview(null);
      fireAndForget(commands.textBoxTool.place(box), 'pptx-editor');
      return;
    }
    if (guides.drag()) {
      fireAndForget(guides.end(), 'pptx-editor');
      return;
    }
    const g = tableGesture;
    tableGesture = null;
    if (g?.kind === 'border') {
      setBorderGuide(null);
      const delta =
        g.axis === 'col' ? g.current.x - g.start.x : g.current.y - g.start.y;
      if (Math.abs(delta) > 0.5)
        fireAndForget(
          commands.resizeGrid?.(g.shape, g.axis, g.index, delta),
          'pptx-editor'
        );
      return;
    }
    if (g?.kind === 'frame') {
      const moved = !!editor.drag()?.active;
      const released = (async () => {
        await editor.pointerUp();
        if (moved) return;
        const shape = editor.findShape(g.shape);
        if (shape) await editCell(shape, g.from, g.at);
      })();
      // A click puts the caret in the cell: keys typed meanwhile go there.
      if (!moved) expectText(released);
      fireAndForget(released, 'pptx-editor');
      return;
    }
    if (g?.kind === 'cells') {
      fireAndForget(editor.pointerUp(), 'pptx-editor');
      if (!g.moved && !editor.editing()?.cell) {
        const shape = editor.findShape(g.shape);
        // `editCell` takes the keyboard as soon as it starts.
        if (shape) fireAndForget(editCell(shape, g.from, g.at), 'pptx-editor');
      }
      return;
    }
    fireAndForget(editor.pointerUp(), 'pptx-editor');
    if (painter.active() && editor.editing())
      fireAndForget(painter.paintSelection(), 'pptx-editor');
    if (e.pointerType !== 'touch') return;
    const previous = lastShapeTap;
    const hit = shapeAt(toSlide(e));
    lastShapeTap = hit ? { id: hit.id, time: e.timeStamp } : null;
    // The second tap of a double tap leaves the word to the double-click.
    const double =
      !!previous &&
      previous.id === tap?.id &&
      e.timeStamp - previous.time < DOUBLE_TAP_MS;
    if (tap && !double) {
      tapOpened = { id: tap.id, time: e.timeStamp };
      fireAndForget(startEditing(tap.id, tap.at), 'pptx-editor');
    }
  };

  const onDoubleClick = (e: MouseEvent) => {
    if (readonly()) return;
    const at = toSlide(e);
    const slide = session.currentSlide();
    const hit = slide ? hitTest(slide.shapes, at) : undefined;
    // A double tap whose first tap opened the shape still selects a word.
    const reopen =
      tapOpened?.id === hit?.id &&
      e.timeStamp - (tapOpened?.time ?? 0) < 2 * DOUBLE_TAP_MS;
    tapOpened = null;
    if (!hit || (editor.editing() && !reopen)) return;
    if (hit.kind === 'table') return;
    if (hit.kind === 'chart') {
      chartEditor(hit);
      return;
    }
    if (hit.smartArt) {
      const node = smartArt.frame()?.id === hit.id && nodeAt(hit, at);
      if (node) smartArt.startEditing(node.id);
      return;
    }
    // A double-click on text starts editing with the word under it
    // selected, as in PowerPoint and Google Slides.
    if (hit.textEditable)
      fireAndForget(
        (async () => {
          const slideId = session.currentSlide()?.id;
          await startEditing(hit.id, at, 'word');
          // The slide changed while the text box opened: nothing to pick or
          // zoom to on this one.
          if (session.currentSlide()?.id !== slideId) return;
          pickEquationAt(at);
          // Opened by a finger: a box small on screen is zoomed in on.
          if (pan.touching()) zoomToText(boxOf(hit));
        })(),
        'pptx-editor'
      );
  };

  // ---- right-click -------------------------------------------------------

  const [menuTarget, setMenuTarget] = createSignal<MenuTarget>({
    kind: 'canvas',
  });
  /** Selects what was right-clicked (keeping a selection it is part of). */
  const onContextMenu = (e: MouseEvent) => {
    const at = toSlide(e);
    const guide = guideUnder(at);
    if (guide !== undefined) {
      setSpellHit(undefined);
      setMenuTarget({ kind: 'guide', index: guide });
      return;
    }
    const misspelled = readonly() ? undefined : spell.at(at);
    setSpellHit(misspelled);
    // Right-clicking a misspelled word puts the caret in it, as in PowerPoint.
    if (misspelled && !misspelled.cell && !editor.editing()) {
      setTableRange(null);
      fireAndForget(editor.startEditing(misspelled.shape, at), 'pptx-editor');
      setMenuTarget({ kind: 'text' });
      return;
    }
    const edit = editor.editing();
    if (edit) {
      const shape = editor.findShape(edit.shape);
      const box = edit.bounds ?? (shape && boxOf(shape));
      if (
        box &&
        at.x >= box.x &&
        at.x <= box.x + box.w &&
        at.y >= box.y &&
        at.y <= box.y + box.h
      ) {
        setMenuTarget({ kind: edit.cell ? 'table' : 'text' });
        return;
      }
      editor.stopEditing();
    }
    const t = tableHit(at);
    if (t) {
      const range = tableRange();
      const inRange =
        range?.shape === t.shape.id &&
        t.cell.row >= Math.min(range.from.row, range.to.row) &&
        t.cell.row <= Math.max(range.from.row, range.to.row) &&
        t.cell.col >= Math.min(range.from.col, range.to.col) &&
        t.cell.col <= Math.max(range.from.col, range.to.col);
      editor.select(t.shape.id);
      if (!inRange)
        setTableRange({ shape: t.shape.id, from: t.cell, to: t.cell });
      setMenuTarget({ kind: 'table' });
      return;
    }
    const slide = session.currentSlide();
    const hit = slide ? hitTest(slide.shapes, at) : undefined;
    if (!hit) {
      editor.setSelection([]);
      setMenuTarget({ kind: 'canvas' });
      return;
    }
    smartArt.pointerDown(hit, at);
    if (!editor.selectedIds().includes(hit.id)) editor.select(hit.id);
    setTableRange(null);
    setMenuTarget({
      kind:
        hit.smartArt && editor.selection().length === 1
          ? 'smartArt'
          : hit.kind === 'chart' && editor.selection().length === 1
            ? 'chart'
            : hit.kind === 'table' && editor.selection().length === 1
              ? 'table'
              : 'shapes',
    });
  };

  // ---- keyboard ----------------------------------------------------------

  const isMod = (e: KeyboardEvent) => e.metaKey || e.ctrlKey;

  // Undo while editing text stays in the text when the step only changed
  // that text, as in PowerPoint; any other step ends editing first. Steps
  // run one after another, so a quick second Ctrl+Z sees what the first did.
  let lastStep: Promise<unknown> = Promise.resolve();
  const step = async (redoing: boolean) => {
    if (editor.editing() && (await editor.undoText(redoing))) {
      focusInput();
      return;
    }
    if (editor.editing()) editor.stopEditing();
    await (redoing ? session.redo() : session.undo());
  };
  const queueStep = (redoing: boolean) => {
    // In turn with text commands: keys typed before the undo apply first.
    const next = lastStep.then(() => editor.inTurn(() => step(redoing)));
    lastStep = next.catch(() => {});
    return next;
  };
  const undo = () => queueStep(false);
  const redo = () => queueStep(true);

  /** Runs `fn` and takes the key. */
  const take = (fn: () => unknown) => {
    fn();
    return true;
  };
  /** The same, for edits (a read-only viewer's key goes on). */
  const takeEdit = (fn: () => unknown) => !readonly() && take(fn);
  const editingText = () => editor.editing() !== null;
  /** Shapes selected on the slide, not typing in one. */
  const shapesPicked = () => !editingText() && editor.selection().length > 0;
  /** Neither typing nor any shape selected: keys act on the slide. */
  const slidePicked = () => !editingText() && editor.selection().length === 0;
  /** Text a format applies to: the text being edited or the selected shapes. */
  const textTarget = () => !readonly() && (editingText() || shapesPicked());

  /**
   * Cmd+] and [ step the font a point; on a Mac, while typing, they promote
   * and demote the paragraph instead, as PowerPoint for Mac does.
   */
  const onePointTarget = () => textTarget() && !(IS_MAC && editingText());
  /** Moves the selected slides so they land before the slide now at `at`. */
  const moveSelectedSlides = (at: (first: number, last: number) => number) => {
    if (readonly() || masterActive() || !(railFocused() || slidePicked()))
      return false;
    const order = (session.outline()?.slides ?? []).map((s) => s.id);
    const ids = selectedSlideIds();
    const first = order.indexOf(ids[0]);
    const last = order.indexOf(ids[ids.length - 1]);
    if (first < 0 || last < 0) return false;
    const to = Math.max(0, Math.min(order.length, at(first, last)));
    return take(() =>
      fireAndForget(commands.moveSlides(ids, to), 'pptx-editor')
    );
  };
  /** Nudges or grows the selected shapes; false while typing or with none. */
  const onShapes = (fn: () => unknown) =>
    !readonly() && !railFocused() && shapesPicked() && take(fn);
  /** Ctrl+Enter: the next title or body placeholder, or a new slide after the last. */
  const nextPlaceholder = () => {
    if (readonly()) return false;
    const shapes = session.currentSlide()?.shapes ?? [];
    const current = editor.editing()?.shape ?? editor.selected();
    const at = shapes.findIndex((s) => s.id === current);
    const next = shapes
      .slice(at + 1)
      .find((s) => s.placeholder !== undefined && s.textEditable);
    if (next)
      return take(() => fireAndForget(startEditing(next.id), 'pptx-editor'));
    return take(() => {
      stopEditing();
      fireAndForget(commands.addSlide(), 'pptx-editor');
    });
  };
  /**
   * Runs shortcut edits that read the deck one after another, so a held key
   * (Alt+Right turning a shape) builds on the last turn instead of the
   * outline from before it.
   */
  let shortcutEdits: Promise<void> = Promise.resolve();
  let queuedEdits = 0;
  const inTurn = (work: () => Promise<unknown>) => {
    // A held key repeats faster than edits land; drop presses past a couple
    // waiting, so nothing runs on after the key is let go.
    if (queuedEdits >= 2) return;
    queuedEdits++;
    const previous = shortcutEdits;
    shortcutEdits = (async () => {
      await previous;
      try {
        await work();
      } catch (error) {
        Telemetry.error(error, { surface: 'pptx-editor' });
      } finally {
        queuedEdits--;
      }
    })();
  };
  /** Shift+F3: the selected text's next case, kept selected to press again. */
  const changeCase = () => editor.editSelection(changeCaseCommand);
  const setParagraphLevel = (delta: 1 | -1) => {
    const level = commands.paragraphStyle()?.level ?? 0;
    fireAndForget(
      editor.formatWith((t, range) =>
        paragraphCommand(t, range ?? null, {
          level: Math.max(0, Math.min(8, level + delta)),
        })
      ),
      'pptx-editor'
    );
  };

  /** What each shortcut in `core/shortcuts.ts` does. */
  const shortcutHandlers: PptxShortcutHandlers = {
    newSlide: () =>
      takeEdit(() =>
        fireAndForget(
          masterActive() ? master.insertLayout() : commands.addSlide(),
          'pptx-editor'
        )
      ),
    duplicateSlide: () =>
      !masterActive() &&
      takeEdit(() => fireAndForget(commands.duplicateSlide(), 'pptx-editor')),
    nextSlide: () =>
      !editingText() && take(() => editor.goToSlide(session.slideIndex() + 1)),
    previousSlide: () =>
      !editingText() && take(() => editor.goToSlide(session.slideIndex() - 1)),
    moveSlideUp: () => moveSelectedSlides((first) => first - 1),
    moveSlideDown: () => moveSelectedSlides((_, last) => last + 2),
    moveSlideToStart: () => moveSelectedSlides(() => 0),
    moveSlideToEnd: () => moveSelectedSlides(() => Number.MAX_SAFE_INTEGER),
    save: () => take(() => fireAndForget(session.save(), 'pptx-editor')),
    saveAs: () => take(() => fireAndForget(download(), 'pptx-editor')),
    print: () => take(() => setPrinting(true)),
    undo: () => take(() => fireAndForget(undo(), 'pptx-editor')),
    redo: () => take(() => fireAndForget(redo(), 'pptx-editor')),
    // Master view has no Find; the key still stays off the browser's.
    find: () => take(() => masterActive() || setFind({ replace: false })),
    replace: () => take(() => masterActive() || setFind({ replace: true })),
    present: () => take(() => present(false)),
    presentFromCurrent: () => take(() => present(true)),
    presenterView: () => take(() => present(false, true)),
    presenterViewFromCurrent: () => take(() => present(true, true)),
    zoomIn: () => (readonly() || slidePicked()) && take(() => zoomBy(1.25)),
    zoomOut: () => take(() => zoomBy(1 / 1.25)),
    zoomFit: () => take(() => setZoom('fit')),
    guides: () =>
      take(() => view.set({ drawingGuides: !view.options().drawingGuides })),
    gridlines: () =>
      take(() => view.set({ gridlines: !view.options().gridlines })),
    selectionPane: () => take(toggleSelectionPane),
    spelling: () => take(openSpelling),
    comment: () => take(() => comments.newComment()),
    // With nothing to link, Cmd+K stays the app's Command K.
    link: () =>
      textTarget() &&
      take(() => fireAndForget(openLinkDialog(), 'pptx-editor')),
    equation: () => takeEdit(startEquation),
    formatPane: () =>
      editor.selection().length > 0 && take(() => setPane('shape')),
    formatBackground: () => take(() => setBackgroundDialog(true)),
    // The slide rail selects all slides itself.
    selectAll: () =>
      !railFocused() &&
      take(() =>
        editingText()
          ? fireAndForget(
              editor.inTurn(async () => editor.selectAllText()),
              'pptx-editor'
            )
          : editor.selectAll()
      ),
    duplicate: () => {
      if (readonly() || editingText()) return false;
      if (railFocused())
        return take(() =>
          fireAndForget(commands.duplicateSlide(), 'pptx-editor')
        );
      return onShapes(() =>
        fireAndForget(editor.duplicateSelected(), 'pptx-editor')
      );
    },
    group: () => onShapes(() => fireAndForget(commands.group(), 'pptx-editor')),
    ungroup: () =>
      onShapes(() => fireAndForget(commands.ungroup(), 'pptx-editor')),
    bringForward: () => onShapes(() => commands.arrange('forward')),
    sendBackward: () => onShapes(() => commands.arrange('backward')),
    rotateRight: () => onShapes(() => inTurn(() => commands.rotateBy(15))),
    rotateLeft: () => onShapes(() => inTurn(() => commands.rotateBy(-15))),
    nudgeLeft: () =>
      onShapes(() => fireAndForget(editor.nudge(-0.5, 0), 'pptx-editor')),
    nudgeRight: () =>
      onShapes(() => fireAndForget(editor.nudge(0.5, 0), 'pptx-editor')),
    nudgeUp: () =>
      onShapes(() => fireAndForget(editor.nudge(0, -0.5), 'pptx-editor')),
    nudgeDown: () =>
      onShapes(() => fireAndForget(editor.nudge(0, 0.5), 'pptx-editor')),
    nudgeFarLeft: () =>
      onShapes(() => fireAndForget(editor.nudge(-10, 0), 'pptx-editor')),
    nudgeFarRight: () =>
      onShapes(() => fireAndForget(editor.nudge(10, 0), 'pptx-editor')),
    nudgeFarUp: () =>
      onShapes(() => fireAndForget(editor.nudge(0, -10), 'pptx-editor')),
    nudgeFarDown: () =>
      onShapes(() => fireAndForget(editor.nudge(0, 10), 'pptx-editor')),
    growWidth: () =>
      onShapes(() => inTurn(() => commands.grow({ w: 1, h: 0 }))),
    shrinkWidth: () =>
      onShapes(() => inTurn(() => commands.grow({ w: -1, h: 0 }))),
    growHeight: () =>
      onShapes(() => inTurn(() => commands.grow({ w: 0, h: 1 }))),
    shrinkHeight: () =>
      onShapes(() => inTurn(() => commands.grow({ w: 0, h: -1 }))),
    nextPlaceholder,
    copyFormat: () => take(() => fireAndForget(painter.copy(), 'pptx-editor')),
    pasteFormat: () =>
      takeEdit(() => fireAndForget(painter.pasteToSelection(), 'pptx-editor')),
    bold: () =>
      takeEdit(() => fireAndForget(commands.toggle('bold'), 'pptx-editor')),
    italic: () =>
      takeEdit(() => fireAndForget(commands.toggle('italic'), 'pptx-editor')),
    underline: () =>
      takeEdit(() =>
        fireAndForget(commands.toggle('underline'), 'pptx-editor')
      ),
    subscript: () =>
      textTarget() &&
      take(() => fireAndForget(commands.toggleBaseline('sub'), 'pptx-editor')),
    superscript: () =>
      textTarget() &&
      take(() =>
        fireAndForget(commands.toggleBaseline('super'), 'pptx-editor')
      ),
    clearFormatting: () =>
      textTarget() &&
      take(() => fireAndForget(commands.clearFormatting(), 'pptx-editor')),
    changeCase: () =>
      !readonly() && editingText() && take(() => inTurn(changeCase)),
    fontBox: () =>
      take(() => {
        showRibbonTab('home');
        queueMicrotask(() =>
          root
            .querySelector<HTMLElement>('[data-testid="pptx-font-family"]')
            ?.focus()
        );
      }),
    growFont: () =>
      textTarget() &&
      take(() => fireAndForget(commands.stepSize(1), 'pptx-editor')),
    shrinkFont: () =>
      textTarget() &&
      take(() => fireAndForget(commands.stepSize(-1), 'pptx-editor')),
    growFontOnePoint: () =>
      onePointTarget() &&
      take(() =>
        fireAndForget(
          commands.setFontSize((commands.format().size ?? 18) + 1),
          'pptx-editor'
        )
      ),
    shrinkFontOnePoint: () =>
      onePointTarget() &&
      take(() =>
        fireAndForget(
          commands.setFontSize((commands.format().size ?? 18) - 1),
          'pptx-editor'
        )
      ),
    alignLeft: () =>
      takeEdit(() => fireAndForget(commands.align('left'), 'pptx-editor')),
    alignCenter: () =>
      takeEdit(() => fireAndForget(commands.align('center'), 'pptx-editor')),
    alignRight: () =>
      takeEdit(() => fireAndForget(commands.align('right'), 'pptx-editor')),
    justify: () =>
      takeEdit(() => fireAndForget(commands.align('justify'), 'pptx-editor')),
    promoteParagraph: () =>
      !readonly() && editingText() && take(() => setParagraphLevel(-1)),
    demoteParagraph: () =>
      !readonly() && editingText() && take(() => setParagraphLevel(1)),
  };

  /**
   * Whether the editor takes a shortcut now: not during a slide show, and
   * not from another field, menu, or dialog (its own text input is fine).
   */
  /** Keys Edit Points and crop mode take for themselves (their own listeners). */
  const modeOwnsKey = (e: KeyboardEvent) => {
    const arrow = e.key.startsWith('Arrow');
    const mod = e.ctrlKey || e.metaKey;
    if (editPoints.active())
      return arrow || (mod && ['z', 'y'].includes(e.key.toLowerCase()));
    return crop.active() && arrow && !mod;
  };
  const shortcutsAllowed = (e?: KeyboardEvent) => {
    if (presenting() !== null || (e && modeOwnsKey(e))) return false;
    const active = document.activeElement;
    if (active === input) return true;
    if (isEditableInput(active)) return false;
    if (active instanceof HTMLElement && active.isContentEditable) return false;
    return !active?.closest('[role="menu"],[role="dialog"]');
  };
  const [attachShortcutScope, shortcutScope] = useHotkeyDOMScope('pptx-editor');
  const shortcuts = createPptxShortcuts({
    scopeId: shortcutScope,
    handlers: shortcutHandlers,
    allowed: shortcutsAllowed,
  });

  const onStageKeyDown = (e: KeyboardEvent) => {
    if (e.target === input) return;
    const key = e.key;
    if (key === 'Escape' && painter.active()) {
      e.preventDefault();
      painter.cancel();
      return;
    }
    if (key === 'Escape' && commands.textBoxTool.armed()) {
      e.preventDefault();
      commands.textBoxTool.cancel();
      return;
    }
    if (shortcuts.dispatch(e)) {
      e.preventDefault();
      return;
    }
    // Other modified keys are the browser's or a shortcut's that did not apply.
    if (isMod(e)) return;
    if (key === 'Tab') {
      // Tab walks through the shapes on the slide, as in PowerPoint; past the
      // last one (or before the first) it leaves the stage.
      const shapes = session.currentSlide()?.shapes ?? [];
      const at = shapes.findIndex((s) => s.id === editor.selected());
      const leaving =
        shapes.length === 0 ||
        (at >= 0 && (e.shiftKey ? at === 0 : at === shapes.length - 1));
      if (leaving) {
        editor.setSelection([]);
        return;
      }
      e.preventDefault();
      const next = (at + (e.shiftKey ? -1 : 1) + shapes.length) % shapes.length;
      editor.select(shapes[at < 0 && e.shiftKey ? shapes.length - 1 : next].id);
      return;
    }
    if (key === 'Escape' && find()) {
      e.preventDefault();
      setFind(null);
      return;
    }
    const list = editor.selection();
    if (list.length === 0 && !tableRange()) return;
    if (smartArtKey(e)) return;
    if (key === 'Escape') {
      e.preventDefault();
      if (tableRange()) setTableRange(null);
      else editor.setSelection([]);
    } else if (readonly()) {
      return;
    } else if (key === 'Delete' || key === 'Backspace') {
      e.preventDefault();
      const range = tableRange();
      const t = tableTarget();
      if (range && t) {
        // Clears the selected cells' text, as PowerPoint does.
        fireAndForget(
          commands.tableOp((slideId, target) =>
            commands.cellsOf(target).map((cell) => ({
              op: 'setText' as const,
              slide: slideId,
              shape: target.shape.id,
              cell,
              text: '',
            }))
          ),
          'pptx-editor'
        );
      } else {
        fireAndForget(editor.deleteSelected(), 'pptx-editor');
      }
    } else if (key.startsWith('Arrow') && !e.shiftKey && !e.altKey) {
      // Modified arrows are shortcuts (resize, rotate, fine nudge).
      e.preventDefault();
      const step = 1;
      const dx = key === 'ArrowLeft' ? -step : key === 'ArrowRight' ? step : 0;
      const dy = key === 'ArrowUp' ? -step : key === 'ArrowDown' ? step : 0;
      fireAndForget(editor.nudge(dx, dy), 'pptx-editor');
    } else if (key === 'Enter' || key === 'F2') {
      const shape = editor.selectedShape();
      if (shape?.kind === 'table') {
        e.preventDefault();
        fireAndForget(
          editCell(shape, tableRange()?.from ?? { row: 0, col: 0 }),
          'pptx-editor'
        );
      } else if (shape?.textEditable) {
        e.preventDefault();
        fireAndForget(startEditing(shape.id), 'pptx-editor');
      }
    } else if (
      key.length === 1 &&
      !e.altKey &&
      list.length === 1 &&
      list[0].textEditable
    ) {
      // Typing on a selected shape replaces its text, as in PowerPoint.
      e.preventDefault();
      const id = list[0].id;
      fireAndForget(startEditing(id), 'pptx-editor');
      // Queued now, ahead of any key pressed while editing starts.
      fireAndForget(editor.typeText(key), 'pptx-editor');
    }
  };

  /**
   * Keys on a picked SmartArt node: typing replaces its text, Enter or F2
   * edits it, Delete removes it, and Escape goes back to the graphic.
   */
  const smartArtKey = (e: KeyboardEvent): boolean => {
    const node = smartArt.activeNode();
    if (!node || !smartArt.frame()) return false;
    const key = e.key;
    if (key === 'Escape') {
      e.preventDefault();
      smartArt.setActiveNode(undefined);
      return true;
    }
    if (readonly()) return false;
    if (key === 'Enter' || key === 'F2') {
      e.preventDefault();
      smartArt.startEditing(node);
      return true;
    }
    if (key === 'Delete' || key === 'Backspace') {
      e.preventDefault();
      // Layouts the engine can't lay out say so (the edit is refused).
      fireAndForget(
        (async () => {
          if (await smartArt.deleteNode(node))
            smartArt.setActiveNode(undefined);
        })(),
        'pptx-editor'
      );
      return true;
    }
    if (key.length === 1 && !e.altKey) {
      e.preventDefault();
      smartArt.startEditing(node, key);
      return true;
    }
    return false;
  };

  let root!: HTMLDivElement;
  /** The button of the open ribbon menu or popover (focus may still be on it). */
  const openRibbonMenu = () =>
    root.querySelector('[aria-haspopup][aria-expanded="true"]');
  // Shortcuts work wherever focus is in the editor (a ribbon button, the
  // page itself after a menu closed), not only on the slide.
  onMount(() => {
    attachShortcutScope(root);
    const onDocumentKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || presenting() !== null) return;
      const active = document.activeElement as HTMLElement | null;
      const inField =
        active instanceof HTMLInputElement ||
        active instanceof HTMLTextAreaElement ||
        active instanceof HTMLSelectElement ||
        !!active?.isContentEditable;
      if (inField) return;
      const inEditor =
        !active || active === document.body || root.contains(active);
      if (!inEditor || active === stage) return;
      if (active?.closest('[role="menu"],[role="dialog"],[data-owns-keyboard]'))
        return;
      // An open ribbon menu takes Escape even before focus moves into it
      // (the selection stays).
      if (e.key === 'Escape' && openRibbonMenu()) return;
      // Buttons keep their own Enter, Space, and Tab behavior, and Tab from
      // the page moves focus: only the focused stage walks the shapes.
      if (e.key === 'Tab') return;
      const onControl = active && active !== document.body;
      if (onControl && ['Enter', ' '].includes(e.key)) return;
      onStageKeyDown(e);
    };
    document.addEventListener('keydown', onDocumentKeyDown);
    onCleanup(() => document.removeEventListener('keydown', onDocumentKeyDown));
    const onFocusIn = (e: FocusEvent) => {
      // Dialogs and the show are what focus returns from, not to.
      if (
        e.target instanceof HTMLElement &&
        !e.target.closest('[role="dialog"],[role="menu"]')
      )
        lastFocus = e.target;
    };
    root.addEventListener('focusin', onFocusIn);
    onCleanup(() => root.removeEventListener('focusin', onFocusIn));
    // F6 moves between the ribbon, rail, stage, notes and status bar.
    const onRegionKey = (e: KeyboardEvent) => {
      if (e.key !== 'F6' || presenting() !== null) return;
      const active = document.activeElement;
      const inEditor =
        !active || active === document.body || root.contains(active);
      if (!inEditor) return;
      e.preventDefault();
      cycleRegion(root, e.shiftKey);
    };
    document.addEventListener('keydown', onRegionKey);
    onCleanup(() => document.removeEventListener('keydown', onRegionKey));
  });

  const onInputKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    const key = e.key;
    const handled = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (shortcuts.dispatch(e)) {
      handled();
    } else if (key === 'Escape' && painter.active()) {
      handled();
      painter.cancel();
    } else if (key === 'Escape') {
      handled();
      // After the keys before it, as they would have run a moment later.
      fireAndForget(
        editor.inTurn(async () => {
          const edit = editor.editing();
          stopEditing();
          if (edit) editor.select(edit.shape);
        }),
        'pptx-editor'
      );
    } else if (key === 'Tab') {
      handled();
      // Decided once editing has started: a key can arrive before it has.
      fireAndForget(tabKey(e.shiftKey), 'pptx-editor');
    } else if (key === 'Enter') {
      handled();
      fireAndForget(
        editor.typeText(e.shiftKey ? '\u000b' : '\n'),
        'pptx-editor'
      );
    } else if (key === 'Backspace' || key === 'Delete') {
      handled();
      const unit = e.metaKey ? 'line' : e.altKey || e.ctrlKey ? 'word' : 'char';
      fireAndForget(
        editor.deleteText(key === 'Backspace' ? -1 : 1, unit),
        'pptx-editor'
      );
    } else if (key.startsWith('Arrow') || key === 'Home' || key === 'End') {
      handled();
      const dir = {
        ArrowLeft: 'left',
        ArrowRight: 'right',
        ArrowUp: 'up',
        ArrowDown: 'down',
        Home: 'home',
        End: 'end',
      } as const;
      fireAndForget(
        editor.moveCaret(dir[key as keyof typeof dir], {
          extend: e.shiftKey,
          word: e.altKey || e.ctrlKey,
          line: e.metaKey,
        }),
        'pptx-editor'
      );
    }
  };

  const onBeforeInput = (e: InputEvent) => {
    if (e.isComposing || e.inputType === 'insertCompositionText') return;
    e.preventDefault();
    const text = e.data ?? e.dataTransfer?.getData('text/plain') ?? '';
    if (e.inputType.startsWith('insert') && text)
      fireAndForget(editor.typeText(text), 'pptx-editor');
  };

  const onCompositionEnd = (e: CompositionEvent) => {
    if (e.data) fireAndForget(editor.typeText(e.data), 'pptx-editor');
    input.value = '';
  };

  // Text clipboard while typing.
  const onTextCopy = (e: ClipboardEvent) => {
    e.preventDefault();
    e.clipboardData?.setData('text/plain', editor.selectedText());
  };
  const onTextCut = (e: ClipboardEvent) => {
    onTextCopy(e);
    // A collapsed caret has nothing to cut; deleting would eat a character.
    if (editor.selectedText())
      fireAndForget(editor.deleteText(-1), 'pptx-editor');
  };
  let editorDisposed = false;
  onCleanup(() => {
    editorDisposed = true;
  });

  const splitPanel = useSplitPanel();

  const onTextPaste = (e: ClipboardEvent) => {
    e.preventDefault();
    if (
      !readonly() &&
      shouldPreferClipboardImages(e.clipboardData, { ignoreHtmlTables: true })
    ) {
      const images = extractClipboardImageFiles(e.clipboardData);
      if (images.length > 0) {
        const targetSlideId = session.currentSlide()?.id;
        fireAndForget(
          (async () => {
            for (let i = 0; i < images.length; i++) {
              if (
                editorDisposed ||
                readonly() ||
                (targetSlideId !== undefined &&
                  session.currentSlide()?.id !== targetSlideId)
              ) {
                return;
              }
              const image = images[i];
              await commands.insertImage(
                image,
                image.name || 'Picture',
                undefined,
                i
              );
            }
          })(),
          'pptx-editor'
        );
        return;
      }
    }
    const text = e.clipboardData?.getData('text/plain');
    if (text) fireAndForget(editor.typeText(text), 'pptx-editor');
  };

  // Shape and slide clipboard.
  const onStageCopy = (e: ClipboardEvent) => {
    if (e.target === input) return;
    if (clipboard.copy(e.clipboardData)) e.preventDefault();
  };
  const onStageCut = (e: ClipboardEvent) => {
    if (e.target === input || readonly()) return;
    e.preventDefault();
    fireAndForget(clipboard.cut(e.clipboardData), 'pptx-editor');
  };
  const onStagePaste = (e: ClipboardEvent) => {
    if (e.target === input || readonly()) return;
    e.preventDefault();
    fireAndForget(clipboard.pasteEvent(e.clipboardData), 'pptx-editor');
  };

  // Focus often rests on the gray stage host, ribbon, or editor wrapper when
  // the user presses Cmd+C / Cmd+V (e.g. right after opening a deck or
  // clicking outside the slide); handle document clipboard events scoped to
  // this editor while leaving inputs, dialogs, inline previews, inactive
  // splits, slide shows, and text selections native.
  onMount(() => {
    const claimsClipboard = (e: ClipboardEvent) => {
      if (e.defaultPrevented || presenting() !== null) return false;
      const target = e.target;
      if (target instanceof Node && stage?.contains(target)) return false;
      if (
        !claimsOfficeDocumentClipboard(target, {
          root,
          splitPanel,
          excludeSelector: '[role="menu"], [role="listbox"]',
        })
      ) {
        return false;
      }
      if (!e.type.endsWith('paste')) {
        const sel = document.getSelection();
        if (sel && !sel.isCollapsed) return false;
      }
      return true;
    };
    const onDocumentClipboard = (e: ClipboardEvent) => {
      if (!claimsClipboard(e)) return;
      if (e.type === 'copy') onStageCopy(e);
      else if (e.type === 'cut') onStageCut(e);
      else if (e.type === 'paste') onStagePaste(e);
      else if (e.type === 'beforecopy') e.preventDefault();
      else if (!readonly()) e.preventDefault();
    };
    const events = [
      'beforecopy',
      'beforecut',
      'beforepaste',
      'copy',
      'cut',
      'paste',
    ] as const;
    for (const type of events) {
      document.addEventListener(type, onDocumentClipboard as EventListener);
    }
    onCleanup(() => {
      for (const type of events) {
        document.removeEventListener(
          type,
          onDocumentClipboard as EventListener
        );
      }
    });
  });
  const copyCommand = () => {
    if (editor.editing()) {
      document.execCommand('copy');
      return;
    }
    clipboard.copy();
  };
  const cutCommand = () => {
    if (editor.editing()) {
      document.execCommand('cut');
      return;
    }
    fireAndForget(clipboard.cut(), 'pptx-editor');
  };
  const pasteCommand = () =>
    fireAndForget(clipboard.pasteCommand(), 'pptx-editor');

  // ---- panes, find, slide show -----------------------------------------------

  const [notesVisible, setNotesVisible] = createSignal(true);
  /**
   * Speaker notes typing: each keystroke is applied at once (the latest
   * value while one is in flight), one undo step per burst.
   */
  const notesSenders = new Map<number, LatestSender<string>>();
  const notesTyping = {
    type: (slideId: number, text: string) => {
      let sender = notesSenders.get(slideId);
      if (!sender) {
        sender = createLatestSender(
          async (value: string) => {
            const current = session
              .outline()
              ?.slides.find((s) => s.id === slideId);
            if ((current?.notes ?? '') === value) return;
            await session.apply(
              [{ op: 'setNotes', slide: slideId, text: value }],
              `notes:${slideId}`
            );
          },
          (error) => Telemetry.error(error, { surface: 'pptx-notes' })
        );
        notesSenders.set(slideId, sender);
      }
      sender.push(text);
    },
    flush: () => Promise.all([...notesSenders.values()].map((s) => s.flush())),
    done: async () => {
      await notesTyping.flush();
      notesSenders.clear();
      session.breakGroup();
    },
  };
  session.registerPending(notesTyping.flush);
  /** The one pane right of the slide: Format, Animation, Selection, Comments or Spelling. */
  const rightPane = createRightPane();
  const pane = rightPane.format;
  const setPane = (section: PaneSection | null) =>
    section === null
      ? rightPane.close('format')
      : rightPane.show({ kind: 'format', section });
  const [backgroundDialog, setBackgroundDialog] = createSignal(false);
  /** Opens a Format pane tab, or the Format Background dialog. */
  const openFormatPane = (section?: PaneSection | 'background') => {
    if (section === 'background') setBackgroundDialog(true);
    else setPane(section ?? 'shape');
  };
  const [find, setFind] = createSignal<{ replace: boolean } | null>(null);
  // ---- animations -----------------------------------------------------------

  const [ribbonTab, setRibbonTab] = createSignal('home');
  const animationPane = () => rightPane.is('animations');
  const selectionPane = () => rightPane.is('selection');
  // ---- video and audio ------------------------------------------------------
  const mediaUrls = createMediaUrls(engine);
  /** The media shape playing over the stage. */
  const [playing, setPlaying] = createSignal<number>();
  /** The one selected video or audio shape, outside text editing. */
  const selectedMedia = () => {
    const shape = editor.selectedShape();
    return shape?.media && !editor.editing() ? shape : undefined;
  };
  const toggleSelectionPane = () => rightPane.toggle('selection');
  const [previewing, setPreviewing] = createSignal(false);
  /** The animation picked in the pane, on its slide. */
  const [pickedAnimation, setPickedAnimation] = createSignal<{
    slide: number;
    index: number;
  } | null>(null);
  const slideAnimations = () => session.currentSlide()?.animations ?? [];
  const picked = () => {
    const p = pickedAnimation();
    return p &&
      p.slide === session.currentSlide()?.id &&
      p.index < slideAnimations().length
      ? p.index
      : undefined;
  };
  /** Animations of the selected shapes (a group's members count). */
  const selectionAnimations = () => {
    const ids = new Set<number>();
    const add = (s: ShapeOutline) => {
      ids.add(s.id);
      for (const c of s.children ?? []) add(c);
    };
    for (const s of ribbonSelection()) add(s);
    return slideAnimations()
      .map((a, i) => (ids.has(a.shapeId) ? i : -1))
      .filter((i) => i >= 0);
  };
  const animationEnv = {
    pane: animationPane,
    togglePane: () => rightPane.toggle('animations'),
    picked,
    pick: (index?: number) => {
      const slide = session.currentSlide();
      setPickedAnimation(
        index === undefined || !slide ? null : { slide: slide.id, index }
      );
    },
    current: () => picked() ?? selectionAnimations()[0],
    selected: () => {
      const p = picked();
      return p !== undefined ? [p] : selectionAnimations();
    },
    preview: () => {
      editor.stopEditing();
      setPreviewing(true);
    },
  };
  const showAnimationTags = () =>
    (ribbonTab() === 'animations' || animationPane()) &&
    slideAnimations().length > 0;

  const [printing, setPrinting] = createSignal(false);
  const [exporting, setExporting] = createSignal(false);
  /** Right-click ▸ Save as Picture: the selected shape alone, as a PNG. */
  const saveShapePicture = async () => {
    const shape = editor.selectedShape();
    if (!shape) return;
    try {
      const bytes = await shapePicture(
        viewEngine,
        session.slideIndex(),
        slideW(),
        shape
      );
      context.download(bytes, `${baseName(shape.name)}.png`, 'image/png');
    } catch {
      context.notifyError('That shape could not be saved as a picture.');
    }
  };
  /** What the Insert/Edit Link dialog links, while it is open. */
  const [linkEdit, setLinkEdit] = createSignal<LinkTarget>();
  async function openLinkDialog() {
    if (readonly()) return;
    // The dialog starts from the text as it is once typing has landed.
    await editor.textSettled();
    const target = commands.linkTarget();
    if (target) setLinkEdit(target);
  }
  /** Follows a link from the editor: a web page in a new tab, or a slide. */
  const followLink = (link: string) => {
    const deck = session.outline();
    if (!deck) return;
    const action = linkAction(link, deck, session.slideIndex());
    if (action.kind === 'slide') editor.goToSlide(action.index);
    else if (action.kind === 'open')
      window.open(action.url, '_blank', 'noopener,noreferrer');
  };
  /** The link of what was right-clicked (the text at the caret, or the shape). */
  const menuLink = () => {
    const target = menuTarget();
    if (target.kind === 'canvas') return undefined;
    return commands.linkTarget()?.link;
  };
  const [sorter, setSorterRaw] = createSignal(false);
  const setSorter = (on: boolean) => {
    if (on) {
      editor.stopEditing();
      editor.setSelection([]);
    }
    setSorterRaw(on);
    queueMicrotask(() =>
      on
        ? document
            .querySelector<HTMLElement>(
              '[data-testid="pptx-slide-sorter"] [data-testid="pptx-slide-list"]'
            )
            ?.focus()
        : focusStage()
    );
  };
  /** Double-click in the sorter: back to Normal view on that slide. */
  const openFromSorter = (index: number) => {
    setSorter(false);
    editor.goToSlide(index);
  };
  const [presenting, setPresenting] = createSignal<{
    start: number;
    presenter: boolean;
  } | null>(null);
  const present = (fromCurrent: boolean, presenter = false) => {
    editor.stopEditing();
    setPresenting({
      start: fromCurrent ? slidePosition() : 0,
      presenter,
    });
  };

  // ---- review: comments and spelling ------------------------------------

  const comments = createComments({
    session,
    editor,
    canEdit,
    author: () => context.currentUser?.() ?? { name: 'Author' },
    pane: rightPane.slot('comments'),
  });
  const spell = createSpellCheck({
    engine,
    session,
    editor,
    canEdit,
    visible: () =>
      canEdit() && !sorter() && presenting() === null && !previewing(),
  });
  const spellingPane = createSpellingPane({
    pane: rightPane.slot('spelling'),
    session,
    spell,
    showWord: async (m) => {
      if (session.slideIndex() !== m.slideIndex) editor.goToSlide(m.slideIndex);
      const shape = editor.findShape(m.shape);
      if (!shape) return;
      if (m.cell) await editCell(shape, m.cell);
      else await editor.startEditing(m.shape);
      editor.selectText(
        { paragraph: m.paragraph, offset: m.start },
        { paragraph: m.paragraph, offset: m.end }
      );
    },
  });
  /** The comment being written on this slide, for its marker. */
  const commentDraft = () => {
    const d = comments.draft();
    return d && d.slide === session.currentSlide()?.id ? d : undefined;
  };
  const startSpelling = async () => {
    // A pane opened while the dictionary loads keeps the slot, and Done
    // (back to viewing) meanwhile cancels it.
    const before = rightPane.pane();
    try {
      await spellingPane.start(() => canEdit() && rightPane.pane() === before);
    } catch (error) {
      Telemetry.error(error, { surface: 'pptx-spelling' });
      // The pane opens once the dictionary has loaded.
      if (!spellingPane.open())
        context.notifyError('Spelling could not be checked.');
    }
  };
  /** Review ▸ Spelling (F7). */
  const openSpelling = () => {
    if (readonly()) return;
    fireAndForget(startSpelling(), 'pptx-spelling');
  };
  /** The misspelled word right-clicked, for the menu's corrections. */
  const [spellHit, setSpellHit] = createSignal<Squiggle>();
  const spellMenu = () => {
    const hit = spellHit();
    if (!hit) return undefined;
    return {
      word: hit.word,
      suggestions: spell.suggest(hit.word),
      readonly: readonly(),
      replace: (suggestion: string) =>
        fireAndForget(spell.replace([hit], suggestion), 'pptx-spelling'),
      ignoreAll: () => spell.ignoreAll(hit.word),
      addToDictionary: () => spell.addToDictionary(hit.word),
    };
  };
  const [recentFonts, setRecentFonts] = createSignal<string[]>([]);
  const fontSource = createPptxFontSource({
    fonts: engine.fonts,
    google: context.googleFonts,
    recentFamilies: recentFonts,
    onFontsAdded: () => session.redraw(),
  });
  fireAndForget(fontSource.loadDeckFonts(), 'pptx-fonts');
  session.onReplaced(() =>
    fireAndForget(fontSource.loadDeckFonts(), 'pptx-fonts')
  );
  const setFont = commands.setFont;
  commands.setFont = (font: string) => {
    if (!font.startsWith('+'))
      setRecentFonts((list) =>
        [font, ...list.filter((f) => f !== font)].slice(0, 5)
      );
    return setFont(font);
  };

  /** The chart whose data editor is open, on its slide: a new value per
   * open, so the same id on another slide (or reopened) is read anew. */
  const [chartDataShape, setChartDataShape] = createSignal<{
    slideId: number;
    id: number;
  } | null>(null);
  const openChartData = (id: number) => {
    const slideId = session.currentSlide()?.id;
    setChartDataShape(slideId === undefined ? null : { slideId, id });
  };
  const chartShape = (open: { slideId: number; id: number }) => {
    const slide = session.outline()?.slides.find((s) => s.id === open.slideId);
    const walk = (list: ShapeOutline[]): ShapeOutline | undefined => {
      for (const s of list) {
        if (s.id === open.id) return s;
        const child = s.children && walk(s.children);
        if (child) return child;
      }
      return undefined;
    };
    return slide && walk(slide.shapes);
  };
  /** The open chart, when its data lives in its workbook's cells: the grid
   * edits those (else the simple data dialog edits the chart's own data). */
  // Read once per opened chart: the grid's own edits change the outline's
  // ranges, which must not reopen it.
  const chartDataSource = createMemo(
    on(chartDataShape, (open) =>
      untrack(() => {
        if (!open) return;
        const data = chartShape(open)?.chart?.data;
        const embeddedBytes = context.engine.embeddedBytes;
        if (!data || !embeddedBytes) return;
        return { ...open, data, embeddedBytes };
      })
    )
  );
  // The open chart as the grid's last commit left it. Anything else that
  // changes it (Undo, Redo, another editor) opens the grid again on what
  // the chart holds now, so the grid never commits over it.
  let gridCommits = 0;
  let acknowledged: string | undefined;
  // The chart's states while a grid commit runs: one other than the state
  // the commit ends in came from elsewhere.
  const duringCommits = new Set<string | undefined>();
  const chartKey = (open: { slideId: number; id: number }) => {
    const chart = chartShape(open)?.chart;
    return (
      chart &&
      JSON.stringify([chart.categories, chart.series, chart.data?.ranges])
    );
  };
  createEffect(
    on(chartDataSource, (open) => {
      acknowledged = open && untrack(() => chartKey(open));
    })
  );
  createEffect(
    on(
      () => {
        const open = chartDataSource();
        return open && chartKey(open);
      },
      (key) => {
        const open = untrack(chartDataSource);
        if (!open || key === acknowledged) return;
        if (gridCommits > 0) {
          duringCommits.add(key);
          return;
        }
        setChartDataShape(
          key === undefined ? null : { slideId: open.slideId, id: open.id }
        );
      },
      { defer: true }
    )
  );
  const commitChartCells = async (
    open: { slideId: number; id: number },
    edit: ChartSheetEdit
  ) => {
    const before = acknowledged;
    let changedHere = false;
    structureRedo = undefined;
    gridCommits++;
    try {
      const result = await commands.setChartCells(open.slideId, open.id, edit);
      if (!result) throw new Error('The chart did not update.');
      changedHere = result.changedSlides.includes(open.slideId);
    } finally {
      gridCommits--;
      const now = chartKey(open);
      acknowledged = now;
      if (gridCommits === 0) {
        // A state the commit didn't end in, or a change it didn't make, came
        // from elsewhere: open the grid again on what the chart holds now.
        const foreign =
          [...duringCommits].some((key) => key !== now) ||
          (!changedHere && now !== before);
        duringCommits.clear();
        if (foreign) setChartDataShape({ slideId: open.slideId, id: open.id });
      }
    }
  };
  // A row or column change the grid undid through the presentation's
  // history: redoable from the grid while nothing else changed the chart.
  let structureRedo:
    | { slideId: number; id: number; steps: number; key: string | undefined }
    | undefined;
  const readsRanges = (
    open: { slideId: number; id: number },
    ranges: ChartDataRanges
  ) => {
    const current = chartShape(open)?.chart?.data?.ranges;
    // Ranges match by their cells; series identities are the grid's own.
    const cellsOf = (r: ChartDataRanges) => ({
      ...r,
      series: r.series.map(({ name, values, x, sizes }) => ({
        name,
        values,
        x,
        sizes,
      })),
    });
    return !!current && sameRanges(cellsOf(current), cellsOf(ranges));
  };
  // The structural undo running now: a redo pressed meanwhile waits for it.
  let structureUndo: Promise<void> | undefined;
  const undoChartStructure = (
    open: { slideId: number; id: number },
    before: ChartDataRanges,
    steps: number
  ) => {
    const running = stepBackStructure(open, before, steps);
    structureUndo = running;
    return running;
  };
  const stepBackStructure = async (
    open: { slideId: number; id: number },
    before: ChartDataRanges,
    steps: number
  ) => {
    let undone = 0;
    while (
      !readsRanges(open, before) &&
      undone < steps &&
      session.history().canUndo
    ) {
      await session.undo();
      undone++;
    }
    const restored = readsRanges(open, before);
    structureRedo =
      restored && undone > 0
        ? { ...open, steps: undone, key: chartKey(open) }
        : undefined;
    if (!restored)
      toast.failure(
        "That change can't be undone from the grid; use Undo on the slide."
      );
    setChartDataShape({ slideId: open.slideId, id: open.id });
  };
  const redoChartStructure = async (open: { slideId: number; id: number }) => {
    await structureUndo;
    const redo = structureRedo;
    structureRedo = undefined;
    if (
      !redo ||
      redo.slideId !== open.slideId ||
      redo.id !== open.id ||
      redo.key !== chartKey(open)
    )
      return false;
    for (let i = 0; i < redo.steps && session.history().canRedo; i++)
      await session.redo();
    setChartDataShape({ slideId: open.slideId, id: open.id });
    return true;
  };
  const chartEditor = (shape: ShapeOutline) => openChartData(shape.id);

  let replacePictureInput!: HTMLInputElement;
  const replacePicture = (file: File) => commands.replaceImage(file);

  const download = async () => {
    try {
      context.download(await engine.save(), context.fileName());
    } catch {
      context.notifyError('The presentation could not be exported.');
    }
  };

  // ---- overlay geometry --------------------------------------------------

  /** A single shape moving with its rendered layer: it is drawn where it goes. */
  const liveMove = (d: DragState | null): d is DragState =>
    !!d?.active &&
    d.kind === 'move' &&
    d.shape !== undefined &&
    !!editor.images().layer;

  /** The selection's box: it follows a shape that moves with the pointer. */
  const selectionBox = (): Box | undefined => {
    const edit = editor.editing();
    if (edit?.bounds) return edit.bounds;
    const d = editor.drag();
    const list = editor.selection();
    if (list.length > 1) {
      // The group's box turns with the pointer while it is dragged.
      if (d?.active && d.kind === 'rotate') return editor.dragPreview(d);
      return { ...unionBounds(list.map(boxOf)), rotation: 0 } as Box;
    }
    if (liveMove(d)) return editor.dragPreview(d);
    return list[0] ? boxOf(list[0]) : undefined;
  };

  const overlay = () => {
    const edit = editor.editing();
    const d = editor.drag();
    const list = editor.selection();
    const multiple = list.length > 1;
    const range = tableRange();
    const rangeShape = range && editor.findShape(range.shape);
    const g = rangeShape && tableGeometry(rangeShape);
    const guide = borderGuide();
    const guideShape = guide && editor.findShape(guide.shape);
    const guideGeometry = guideShape && tableGeometry(guideShape);
    return {
      selection: selectionBox(),
      outlines: multiple ? list.map(boxOf) : undefined,
      rotatable: list.length > 0,
      previews:
        d?.active && d.kind !== 'marquee'
          ? liveMove(d)
            ? []
            : editor.dragBoxes(d).map((b) => b.box)
          : [],
      marquee: textBoxPreview() ?? editor.marquee(),
      cellRange:
        range && rangeShape && g
          ? rangeBox(rangeShape, g, range.from, range.to)
          : undefined,
      guide:
        guide?.kind === 'border' && guideGeometry
          ? guide.axis === 'col'
            ? {
                x1:
                  guideGeometry.xs[guide.index + 1] +
                  guide.current.x -
                  guide.start.x,
                x2:
                  guideGeometry.xs[guide.index + 1] +
                  guide.current.x -
                  guide.start.x,
                y1: guideGeometry.ys[0],
                y2: guideGeometry.ys[guideGeometry.ys.length - 1],
              }
            : {
                x1: guideGeometry.xs[0],
                x2: guideGeometry.xs[guideGeometry.xs.length - 1],
                y1:
                  guideGeometry.ys[guide.index + 1] +
                  guide.current.y -
                  guide.start.y,
                y2:
                  guideGeometry.ys[guide.index + 1] +
                  guide.current.y -
                  guide.start.y,
              }
          : undefined,
      caret:
        edit?.layout &&
        edit.selection.anchor.paragraph === edit.selection.focus.paragraph &&
        edit.selection.anchor.offset === edit.selection.focus.offset
          ? (caretSegment(edit.layout, edit.selection.focus) ?? undefined)
          : undefined,
      textSelection: edit?.layout
        ? selectionQuads(
            edit.layout,
            edit.selection.anchor,
            edit.selection.focus
          )
        : undefined,
      selectionEnds: touchSelectionEnds(),
    };
  };

  // ---- text on touch ---------------------------------------------------------

  /** The selected text's two ends, for the knobs a finger drags (touch only). */
  const touchSelectionEnds = () => {
    const edit = editor.editing();
    if (!pan.touching() || !edit?.layout) return undefined;
    const { anchor, focus } = edit.selection;
    if (comparePos(anchor, focus) === 0) return undefined;
    const [from, to] = orderRange(anchor, focus);
    const start = caretSegment(edit.layout, from);
    const end = caretSegment(edit.layout, to);
    return start && end ? { start, end } : undefined;
  };
  /** The end of the selected text a finger is dragging, and the other end. */
  let draggedEnd: {
    fixed: TextPos;
    /**
     * From the finger to the middle of the dragged end's line (slide points):
     * the knob sits above or below its line, so the finger is off it.
     */
    offsetY: number;
  } | null = null;
  const onSelectionEndDown = (which: 'start' | 'end', e: PointerEvent) => {
    const edit = editor.editing();
    if (!edit) return;
    e.stopPropagation();
    e.preventDefault();
    const { anchor, focus } = edit.selection;
    const [from, to] = orderRange(anchor, focus);
    const line =
      edit.layout && caretSegment(edit.layout, which === 'start' ? from : to);
    draggedEnd = {
      fixed: which === 'start' ? to : from,
      offsetY: line ? (line[0].y + line[1].y) / 2 - toSlide(e).y : 0,
    };
    stage.setPointerCapture(e.pointerId);
  };
  /** Moves the dragged end of the selection; returns whether one is dragged. */
  const moveSelectionEnd = (e: PointerEvent) => {
    if (!draggedEnd) return false;
    const layout = editor.editing()?.layout;
    if (!layout) {
      draggedEnd = null;
      return false;
    }
    const at = toSlide(e);
    const pos = positionAt(layout, { x: at.x, y: at.y + draggedEnd.offsetY });
    if (pos) editor.selectText(draggedEnd.fixed, pos);
    return true;
  };
  /** Zooms in on a text box opened by touch while it shows small on screen. */
  const zoomToText = (box: Box) => {
    if (!stageHost) return;
    const host = stageHost;
    const wanted = Math.min(
      (host.clientWidth * 0.9) / box.w,
      fitScale() * 3,
      4 * PX_PER_PT
    );
    if (scale() * box.w >= host.clientWidth * 0.6 || wanted <= scale()) return;
    setZoom(wanted / PX_PER_PT);
    const s = scale();
    host.scrollLeft =
      STAGE_MARGIN + (box.x + box.w / 2) * s - host.clientWidth / 2;
    host.scrollTop = STAGE_MARGIN + box.y * s - host.clientHeight * 0.25;
  };

  /** The height the on-screen keyboard covers of the stage (CSS px). */
  const [keyboardInset, setKeyboardInset] = createSignal(0);
  /**
   * When the on-screen keyboard (or anything else) shrinks the visible area
   * while text is edited by touch, scrolls the caret back into view.
   */
  const keepCaretInView = () => {
    if (!stageHost || !stage) return;
    const hostBox = stageHost.getBoundingClientRect();
    const viewport = window.visualViewport;
    const bottom = Math.min(
      hostBox.bottom,
      viewport ? viewport.offsetTop + viewport.height : window.innerHeight
    );
    // The keyboard covers the host's lower part without shrinking it (the
    // page resizes only the visual viewport): room as tall as it covers lets
    // even a slide at fit scroll the caret above it.
    setKeyboardInset(
      pan.touching() && editor.editing()
        ? Math.max(0, hostBox.bottom - bottom)
        : 0
    );
    const caret = overlay().caret ?? touchSelectionEnds()?.end;
    if (!pan.touching() || !caret) return;
    const stageBox = stage.getBoundingClientRect();
    const y = stageBox.top + caret[1].y * scale();
    const margin = 24;
    if (y > bottom - margin) stageHost.scrollTop += y - (bottom - margin);
    else if (y < hostBox.top + margin)
      stageHost.scrollTop -= hostBox.top + margin - y;
  };
  onMount(() => {
    const viewport = window.visualViewport;
    viewport?.addEventListener('resize', keepCaretInView);
    window.addEventListener('resize', keepCaretInView);
    onCleanup(() => {
      viewport?.removeEventListener('resize', keepCaretInView);
      window.removeEventListener('resize', keepCaretInView);
    });
  });

  // Keep the hidden input next to the caret so IME candidate windows appear there.
  const inputPosition = () => {
    const caret = overlay().caret;
    const s = scale();
    return caret
      ? { left: `${caret[0].x * s}px`, top: `${caret[0].y * s}px` }
      : { left: '0px', top: '0px' };
  };

  // Leaving a slide ends text editing, cell ranges, and the cell editor.
  createEffect(
    on(
      session.slideIndex,
      () => {
        setCellEdit(null);
        setTableRange(null);
      },
      { defer: true }
    )
  );

  const themeColors = () => session.outline()?.themeColors ?? [];
  const swatches = () => [
    ...themeSwatches(themeColors()),
    ...STANDARD_SWATCHES,
  ];

  // ---- ribbon --------------------------------------------------------------

  const ribbonSelection = () => {
    const edit = editor.editing();
    const shape = edit && editor.findShape(edit.shape);
    return shape ? [shape] : editor.selection();
  };
  const env: RibbonEnv = {
    commands,
    readonly,
    deck: session.outline,
    slide: session.currentSlide,
    selection: ribbonSelection,
    editingText: () => !!editor.editing(),
    themeGrid: () => themeGrid(themeColors()),
    standardColors: STANDARD_SWATCHES,
    presetPaths: engine.presetPaths,
    history: session.history,
    undo: () => fireAndForget(undo(), 'pptx-editor'),
    redo: () => fireAndForget(redo(), 'pptx-editor'),
    copy: copyCommand,
    cut: cutCommand,
    paste: pasteCommand,
    formatPainter: painter,
    openFormatPane,
    formatPaneOpen: () => pane() !== null,
    openLink: () => fireAndForget(openLinkDialog(), 'pptx-editor'),
    selectionPane: { open: selectionPane, toggle: toggleSelectionPane },
    view,
    present,
    find: (replace) => setFind({ replace }),
    // Fit's zoom is the drawn scale; a set zoom is read as set, since the
    // stage measures 0 while Slide Sorter hides it.
    zoomLevel: () => {
      const z = zoom();
      return z === 'fit' ? scale() / PX_PER_PT : z;
    },
    setZoom,
    sorter,
    setSorter,
    animation: animationEnv,
    notesVisible,
    toggleNotes: () => setNotesVisible((v) => !v),
    download: () => fireAndForget(download(), 'pptx-download'),
    fontSource,
    // A menu closing hands focus back, unless another one opened meanwhile.
    refocus: () => {
      if (!openRibbonMenu()) refocus();
    },
    deckSetup,
    openSlideMaster: () => fireAndForget(openSlideMaster(), 'pptx-editor'),
    review: { comments, spelling: openSpelling },
    shapeGeometry: {
      toggleEditPoints: () => fireAndForget(editPoints.toggle(), 'pptx-editor'),
      editingPoints: editPoints.active,
      merge: (mode) => fireAndForget(commands.mergeShapes(mode), 'pptx-editor'),
    },
    ...(engine.renderEquation
      ? {
          equation: {
            editor: equations,
            start: startEquation,
            insertBuiltIn: insertBuiltInEquation,
          },
        }
      : {}),
  };

  const tableTabProps = () => {
    const table = selectedTable();
    return table
      ? {
          table,
          styles: session.outline()?.tableStyles ?? [],
          selectRows: selectWholeRows,
          selectColumns: selectWholeColumns,
          selectTable: selectWholeTable,
        }
      : undefined;
  };

  const chartInsertMenu = (close: () => void) => (
    <ChartGallery
      groups={CHART_CHOICES}
      onPick={(choice) => {
        close();
        fireAndForget(
          (async () => {
            const id = await commands.insertChart(
              choice.kind,
              choice.grouping,
              sampleChartData()
            );
            if (id !== undefined) openChartData(id);
          })(),
          'pptx-editor'
        );
      }}
    />
  );
  const chartTab: RibbonTab = {
    id: 'chart-design',
    label: 'Chart Design',
    contextual: true,
    content: () => (
      <Show
        when={
          editor.selectedShape()?.kind === 'chart'
            ? editor.selectedShape()
            : undefined
        }
      >
        {(shape) => (
          <ChartDesignTab
            shape={shape()}
            onEditData={() => openChartData(shape().id)}
          />
        )}
      </Show>
    ),
  };
  const equationTab: RibbonTab = {
    id: 'equation',
    label: 'Equation',
    contextual: true,
    content: () => <EquationTab editor={equations} readonly={readonly()} />,
  };
  const transitionsTab: RibbonTab = {
    id: 'transitions',
    label: 'Transitions',
    content: () => <TransitionsTab />,
  };

  const tabs = createMemo((): RibbonTab[] => {
    const list = ribbonSelection();
    const table = !!selectedTable();
    const drawable = list.some(
      (s) => s.kind !== 'table' && s.kind !== 'chart' && s.kind !== 'picture'
    );
    const pictures = list.some((s) => s.kind === 'picture');
    // Slide Master view has no slides to add or arrange (PowerPoint
    // disables Home and Insert ▸ Slides there).
    const slideTools = (tab: () => JSX.Element) => () => (
      <div
        class="contents"
        classList={{
          '[&_[role=group][aria-label=Slides]]:hidden': masterActive(),
        }}
      >
        {tab()}
      </div>
    );
    const home: RibbonTab = {
      id: 'home',
      label: 'Home',
      content: slideTools(() => <HomeTab />),
    };
    const insert: RibbonTab = {
      id: 'insert',
      label: 'Insert',
      content: slideTools(() => (
        <InsertTab
          chartMenu={chartInsertMenu}
          onSmartArt={() => smartArt.dialog.setOpen(true)}
        />
      )),
    };
    const viewTab: RibbonTab = {
      id: 'view',
      label: 'View',
      content: () => <ViewTab />,
    };
    // Slide Master view: its tab first, and no slide-only tabs.
    const main: RibbonTab[] = masterActive()
      ? [
          {
            id: 'slide-master',
            label: 'Slide Master',
            contextual: true,
            content: () => <SlideMasterTab master={masterView} />,
          },
          home,
          insert,
          viewTab,
        ]
      : [
          home,
          insert,
          { id: 'design', label: 'Design', content: () => <DesignTab /> },
          transitionsTab,
          {
            id: 'animations',
            label: 'Animations',
            content: () => <AnimationsTab />,
          },
          {
            id: 'slideshow',
            label: 'Slide Show',
            content: () => <SlideShowTab />,
          },
          { id: 'review', label: 'Review', content: () => <ReviewTab /> },
          viewTab,
        ];
    return [
      ...main,
      ...(drawable && !readonly()
        ? [
            {
              id: 'shape-format',
              label: 'Shape Format',
              contextual: true,
              content: () => <ShapeFormatTab />,
            },
          ]
        : []),
      ...(pictures && !readonly()
        ? [
            {
              id: 'picture-format',
              label: 'Picture Format',
              contextual: true,
              content: () => (
                <PictureFormatTab
                  images={pictureImages}
                  crop={crop}
                  onChangePicture={() => replacePictureInput.click()}
                />
              ),
            },
          ]
        : []),
      ...(table && !readonly()
        ? [
            {
              id: 'table-design',
              label: 'Table Design',
              contextual: true,
              content: () => (
                <Show when={tableTabProps()}>
                  {(p) => <TableDesignTab {...p()} />}
                </Show>
              ),
            },
            {
              id: 'table-layout',
              label: 'Layout',
              contextual: true,
              content: () => (
                <Show when={tableTabProps()}>
                  {(p) => <TableLayoutTab {...p()} />}
                </Show>
              ),
            },
          ]
        : []),
      ...(list.length === 1 && list[0].kind === 'chart' && !readonly()
        ? [chartTab]
        : []),
      ...((selectedEq() || equations.target()) && !readonly()
        ? [equationTab]
        : []),
      ...(list.length === 1 && list[0].smartArt && !readonly()
        ? [
            {
              id: 'smartart-design',
              label: 'SmartArt Design',
              contextual: true,
              content: () => <SmartArtDesignTab smartArt={smartArt} />,
            },
          ]
        : []),
    ];
  });

  const saveLabel = () =>
    ({
      saved: 'Saved',
      dirty: 'Unsaved changes',
      saving: 'Saving…',
      error: 'Save failed',
    })[session.saveState()];

  // ---- slide rail menu -----------------------------------------------------

  /** The slide rail, or with `grid` the slide sorter. */
  const Slides = (props: { grid?: boolean; strip?: boolean }) => (
    <>
      <Show when={session.outline()}>
        {(deck) => (
          <SlideRail
            slides={deck().slides}
            current={session.slideIndex()}
            aspect={slideH() / slideW()}
            thumbnail={thumbnails.thumbnail}
            onThumbnailNear={thumbnails.setNearView}
            thumbnailPixels={Math.round(thumbnailWidth() * dpr())}
            readonly={readonly()}
            selectedIds={selectedSlideIds()}
            grid={props.grid}
            strip={props.strip}
            onSelect={selectSlide}
            onSelectAll={selectAllSlides}
            onOpen={props.grid ? openFromSorter : undefined}
            onMove={(ids, at) =>
              fireAndForget(commands.moveSlides(ids, at), 'pptx-editor')
            }
            onAdd={() => fireAndForget(commands.addSlide(), 'pptx-editor')}
            onDuplicate={(id) =>
              fireAndForget(commands.duplicateSlide(id), 'pptx-editor')
            }
            onDelete={(ids) =>
              fireAndForget(commands.deleteSlides(ids), 'pptx-editor')
            }
            onToggleHidden={(s) =>
              fireAndForget(commands.toggleHidden(s), 'pptx-editor')
            }
            peersOn={collaboration ? peersOn : undefined}
            menu={railMenu}
            onCopy={(e) => {
              if (clipboard.copy(e.clipboardData)) e.preventDefault();
            }}
            onCut={(e) => {
              if (readonly()) return;
              e.preventDefault();
              fireAndForget(clipboard.cut(e.clipboardData), 'pptx-editor');
            }}
            onPaste={(e) => {
              if (readonly()) return;
              e.preventDefault();
              fireAndForget(
                clipboard.pasteEvent(e.clipboardData),
                'pptx-editor'
              );
            }}
            onFocusChange={setRailFocused}
            sectionHeaders={(index) => (
              <SectionHeaders
                setup={deckSetup}
                before={index()}
                grid={props.grid}
                readonly={readonly()}
              />
            )}
            slideHidden={deckSetup.sections.hidden}
            sectionMenu={(id) => (
              <SectionMenuItems
                setup={deckSetup}
                id={id}
                readonly={readonly()}
              />
            )}
          />
        )}
      </Show>
    </>
  );

  const many = () => selectedSlideIds().length > 1;
  const railMenu = (slide: SlideOutline | undefined) => (
    <>
      <Show when={slide}>
        <MenuItem
          text="Cut"
          icon={Scissors}
          shortcut="cmd+x"
          disabled={readonly() || (session.outline()?.slides.length ?? 0) <= 1}
          onClick={() => {
            setRailFocused(true);
            cutCommand();
          }}
        />
        <MenuItem
          text="Copy"
          icon={CopyIcon}
          shortcut="cmd+c"
          onClick={() => {
            setRailFocused(true);
            copyCommand();
          }}
        />
      </Show>
      <MenuItem
        text="Paste"
        icon={ClipboardIcon}
        shortcut="cmd+v"
        disabled={readonly()}
        onClick={pasteCommand}
      />
      <MenuSeparator />
      <MenuItem
        text="New slide"
        icon={Plus}
        shortcut="cmd+m"
        disabled={readonly()}
        onClick={() =>
          fireAndForget(commands.addSlide(undefined, slide?.id), 'pptx-editor')
        }
      />
      <Show when={slide}>
        {(s) => (
          <>
            <MenuItem
              text={many() ? 'Duplicate slides' : 'Duplicate slide'}
              icon={CopySimple}
              disabled={readonly()}
              onClick={() =>
                fireAndForget(commands.duplicateSlide(s().id), 'pptx-editor')
              }
            />
            <MenuItem
              text={many() ? 'Delete slides' : 'Delete slide'}
              icon={Trash}
              disabled={
                readonly() ||
                selectedSlideIds().length >=
                  (session.outline()?.slides.length ?? 0)
              }
              onClick={() =>
                fireAndForget(
                  commands.deleteSlides(selectedSlideIds()),
                  'pptx-editor'
                )
              }
            />
            <MenuItem
              text="Add Section"
              icon={StackSimple}
              disabled={readonly()}
              onClick={() =>
                fireAndForget(deckSetup.sections.add(s().id), 'pptx-editor')
              }
            />
            <MenuSeparator />
            <MenuSub
              text="Layout"
              icon={<Layout class="size-4" />}
              disabled={readonly()}
            >
              <For each={session.outline()?.layouts ?? []}>
                {(layout) => (
                  <MenuItem
                    text={layout.name}
                    icon={layout.name === s().layout ? CheckIcon : NoIcon}
                    disabled={readonly()}
                    onClick={() =>
                      fireAndForget(
                        commands.setLayout(layout.name),
                        'pptx-editor'
                      )
                    }
                  />
                )}
              </For>
            </MenuSub>
            <MenuItem
              text="Format background…"
              icon={PaintBucket}
              disabled={readonly()}
              onClick={() => setBackgroundDialog(true)}
            />
            <MenuItem
              text={
                (s().hidden ? 'Unhide slide' : 'Hide slide') +
                (many() ? 's' : '')
              }
              icon={EyeSlash}
              disabled={readonly()}
              onClick={() =>
                fireAndForget(commands.toggleHidden(s()), 'pptx-editor')
              }
            />
          </>
        )}
      </Show>
    </>
  );

  /** Right-click menu of a master or layout in Slide Master view's pane. */
  const masterMenu = (page: MasterPage | undefined) => {
    const deck = session.deck();
    const blocked = () => (page && deck ? deleteBlocker(deck, page) : 'none');
    const what = () => (page?.layout ? 'Layout' : 'Master');
    return (
      <>
        <MenuItem
          text="Insert Layout"
          icon={Layout}
          disabled={readonly()}
          onClick={() =>
            fireAndForget(master.insertLayout(page), 'pptx-editor')
          }
        />
        <Show when={page?.layout}>
          <MenuItem
            text="Duplicate Layout"
            icon={CopySimple}
            disabled={readonly()}
            onClick={() =>
              fireAndForget(master.duplicateLayout(page), 'pptx-editor')
            }
          />
        </Show>
        <Show when={page}>
          <MenuItem
            text={`Delete ${what()}`}
            icon={Trash}
            disabled={readonly() || !!blocked()}
            onClick={() =>
              fireAndForget(master.deletePage(page), 'pptx-editor')
            }
          />
          <MenuItem
            text={`Rename ${what()}`}
            icon={PencilSimpleLine}
            disabled={readonly()}
            onClick={() => master.startRename(page)}
          />
        </Show>
        <MenuSeparator />
        <MenuItem
          text="Format background…"
          icon={PaintBucket}
          disabled={readonly()}
          onClick={() => setBackgroundDialog(true)}
        />
      </>
    );
  };

  const imageDrop = createOfficeImageDrop({
    canEdit: () => !readonly(),
    enabled: () => !sorter() && !!session.outline(),
    scopeKey: () => session.currentSlide()?.id,
    onInsertImages: async (files, point) => {
      if (editorDisposed || readonly()) return;
      const targetSlideId = session.currentSlide()?.id;
      let at: { x: number; y: number } | undefined;
      if (point && stage && scale() > 0) {
        const rect = stage.getBoundingClientRect();
        if (
          point.clientX >= rect.left &&
          point.clientX <= rect.right &&
          point.clientY >= rect.top &&
          point.clientY <= rect.bottom
        ) {
          at = {
            x: (point.clientX - rect.left) / scale(),
            y: (point.clientY - rect.top) / scale(),
          };
        }
      }
      for (let i = 0; i < files.length; i++) {
        if (
          editorDisposed ||
          readonly() ||
          (targetSlideId !== undefined &&
            session.currentSlide()?.id !== targetSlideId)
        ) {
          return;
        }
        const file = files[i];
        await commands.insertImage(file, file.name || 'Picture', at, i);
      }
      if (
        !editorDisposed &&
        !readonly() &&
        (targetSlideId === undefined ||
          session.currentSlide()?.id === targetSlideId)
      ) {
        focusStage();
      }
    },
    onError: (message) => context.notifyError(message),
  });

  return (
    <div
      ref={(el) => {
        root = el;
        imageDrop.guardRef(el);
      }}
      class="relative flex size-full min-h-0 flex-col bg-page"
      data-testid="pptx-editor"
    >
      <Show when={!painted()}>
        <div class="absolute inset-0 z-30 bg-page" data-testid="pptx-loading">
          <PptxSkeleton
            aspect={session.outline() ? slideH() / slideW() : undefined}
          />
        </div>
      </Show>
      <Dynamic
        component={layout}
        env={env}
        tabs={tabs()}
        readonly={readonly()}
        sorterActive={sorter()}
        canUndo={session.history().canUndo}
        canRedo={session.history().canRedo}
        onUndo={() => fireAndForget(undo(), 'pptx-editor')}
        canEdit={context.canEdit()}
        viewing={viewing()}
        onViewing={(on) => {
          if (on) {
            // Done leaves no mode running: what was being edited stays.
            painter.cancel();
            if (crop.active()) fireAndForget(crop.commit(), 'pptx-editor');
            if (editPoints.active()) editPoints.exit();
            setCellEdit(null);
            setTableRange(null);
            if (editor.editing()) editor.stopEditing();
            editor.select(null);
          }
          setViewing(on);
        }}
        activeTab={ribbonTab()}
        onTabChange={setRibbonTab}
        masterActive={!!masterActive()}
        keepFocus={!!editor.editing()}
        onNewSlide={() =>
          fireAndForget(
            masterActive() ? master.insertLayout() : commands.addSlide(),
            'pptx-editor'
          )
        }
        saveLabel={saveLabel()}
        saveFailed={session.saveState() === 'error'}
        onSave={() => {
          session.save().catch(() => {});
        }}
        onPrint={() => setPrinting(true)}
        onExport={() => setExporting(true)}
        onDownload={() => fireAndForget(download(), 'pptx-download')}
        onRedo={() => fireAndForget(redo(), 'pptx-editor')}
        ribbon={
          <Ribbon
            env={env}
            tabs={tabs()}
            active={ribbonTab()}
            keepFocus={!!editor.editing()}
            tabsOnlyStorage={context.ribbonTabsOnly}
            onTabChange={setRibbonTab}
            controller={(set) => {
              showRibbonTab = set;
            }}
            start={
              <Show when={!readonly()}>
                <RibbonButton
                  aria-label="Undo"
                  tooltip="Undo (⌘Z)"
                  disabled={!session.history().canUndo}
                  onClick={() => fireAndForget(undo(), 'pptx-editor')}
                >
                  <ArrowCounterClockwise />
                </RibbonButton>
                <RibbonButton
                  aria-label="Redo"
                  tooltip="Redo (⇧⌘Z)"
                  disabled={!session.history().canRedo}
                  onClick={() => fireAndForget(redo(), 'pptx-editor')}
                >
                  <ArrowClockwise />
                </RibbonButton>
                <div class="mx-1 h-4 w-px bg-edge-muted" />
              </Show>
            }
            end={
              <div class="flex items-center gap-1">
                {/* Saving is automatic and silent; only a failed save shows,
                    as a way to try again. */}
                <Show when={!readonly() && session.saveState() === 'error'}>
                  <button
                    type="button"
                    class="flex items-center gap-1 rounded-md px-1.5 py-1 text-failure text-xs hover:bg-ink/5"
                    data-testid="pptx-save-state"
                    aria-label="Save failed: try again"
                    title="Save failed: try again (⌘S)"
                    onClick={() => {
                      session.save().catch(() => {});
                    }}
                  >
                    <WarningIcon class="size-3.5" />
                    Save failed
                  </button>
                </Show>
                <RibbonButton
                  aria-label="Print"
                  tooltip="Print or save as PDF (⌘P)"
                  data-testid="pptx-print-open"
                  onClick={() => setPrinting(true)}
                >
                  <Printer />
                </RibbonButton>
                <RibbonButton
                  aria-label="Export"
                  tooltip="Export slides as pictures"
                  data-testid="pptx-export-open"
                  onClick={() => setExporting(true)}
                >
                  <ImageSquare />
                </RibbonButton>
                <RibbonButton
                  aria-label="Download"
                  tooltip="Download .pptx"
                  onClick={() => fireAndForget(download(), 'pptx-download')}
                >
                  <DownloadSimple />
                </RibbonButton>
                <Button
                  aria-label="Present"
                  size="sm"
                  variant="primary"
                  class="h-6 gap-1 px-2 text-xs"
                  tooltip="Present from current slide (⇧F5)"
                  data-testid="pptx-present"
                  onClick={() => present(true)}
                >
                  <Play class="size-3" />
                  Present
                </Button>
              </div>
            }
          />
        }
        rail={
          <Show
            when={masterActive() && session.deck()}
            fallback={
              <Show when={!sorter()}>
                <Slides />
              </Show>
            }
          >
            {(deck) => (
              <MasterRail
                deck={deck()}
                pages={session.outline()?.slides ?? []}
                current={session.slideIndex()}
                aspect={slideH() / slideW()}
                thumbnail={thumbnails.thumbnail}
                thumbnailPixels={Math.round(thumbnailWidth() * dpr())}
                readonly={readonly()}
                onSelect={(index) => editor.goToSlide(index)}
                onDelete={(page) =>
                  fireAndForget(master.deletePage(page), 'pptx-editor')
                }
                menu={masterMenu}
              />
            )}
          </Show>
        }
        strip={<Slides strip />}
        sorter={
          <Show when={sorter()}>
            <Slides grid />
          </Show>
        }
        stage={
          <>
            <Show
              when={previewing() && session.outline() && session.currentSlide()}
            >
              <AnimationPreview
                engine={engine}
                deck={session.outline()!}
                index={session.slideIndex()}
                width={hostSize().w - 2 * STAGE_MARGIN}
                height={hostSize().h - 2 * STAGE_MARGIN}
                onDone={() => setPreviewing(false)}
              />
            </Show>
            <div class="relative flex min-h-0 min-w-0 flex-1">
              <div
                ref={(el) => {
                  stageHost = el;
                  imageDrop.ref(el);
                }}
                data-testid="pptx-stage-host"
                class="relative min-h-0 min-w-0 flex-1 touch-none overflow-auto bg-inset"
                style={{ cursor: pan.cursor() }}
                onWheel={(e) => {
                  if (!e.ctrlKey && !e.metaKey) return;
                  e.preventDefault();
                  zoomBy(e.deltaY < 0 ? 1.1 : 1 / 1.1);
                }}
              >
                <Show when={collaboration}>
                  {(c) => (
                    <Collaborators peers={c().peers()} status={c().status()} />
                  )}
                </Show>
                <Show when={equations.target()}>
                  <EquationEditorPanel
                    editor={equations}
                    readonly={readonly()}
                  />
                </Show>
                <Show when={find()}>
                  {(f) => (
                    <FindReplace
                      replace={f().replace}
                      readonly={readonly()}
                      session={session}
                      editor={editor}
                      commands={commands}
                      onReplaceMode={(replace) => setFind({ replace })}
                      onClose={() => {
                        setFind(null);
                        refocus();
                      }}
                    />
                  )}
                </Show>
                <div
                  data-stage-canvas
                  class="flex min-h-full min-w-full items-center justify-center"
                  style={{
                    // Scroll room under the slide for the keyboard; the slide
                    // stays centered in the part above it.
                    'padding-bottom': keyboardInset()
                      ? `${keyboardInset()}px`
                      : undefined,
                    'min-height': keyboardInset()
                      ? `calc(100% + ${keyboardInset()}px)`
                      : undefined,
                    width:
                      zoom() === 'fit'
                        ? undefined
                        : `${slideW() * scale() + 2 * STAGE_MARGIN}px`,
                    height:
                      zoom() === 'fit'
                        ? undefined
                        : `${slideH() * scale() + 2 * STAGE_MARGIN}px`,
                  }}
                >
                  <Show
                    when={session.outline() && scale() > 0}
                    fallback={
                      <Show when={loadError()}>
                        {(error) => (
                          <span class="text-ink-muted text-sm">
                            This presentation could not be opened: {error()}
                          </span>
                        )}
                      </Show>
                    }
                  >
                    <SlideStage
                      images={editor.images()}
                      cssWidth={slideW() * scale()}
                      cssHeight={slideH() * scale()}
                      pixelWidth={renderWidth()}
                      pixelsPerPoint={renderWidth() / slideW()}
                    >
                      <ContextMenu
                        onOpenChange={(open) => {
                          if (!open)
                            queueMicrotask(() => {
                              if (!focusAfterMenu) refocus();
                            });
                        }}
                      >
                        <ContextMenu.Trigger
                          as="div"
                          ref={stage}
                          tabIndex={0}
                          data-testid="pptx-stage"
                          data-pptx-region="stage"
                          role="application"
                          aria-roledescription="slide"
                          aria-label={stageName()}
                          data-owns-arrow-keys
                          class="absolute inset-0 outline-none"
                          classList={{
                            'cursor-text':
                              !!editor.editing() && !painter.active(),
                          }}
                          style={{
                            cursor:
                              pan.cursor() ??
                              (painter.active()
                                ? PAINT_CURSOR
                                : commands.textBoxTool.armed()
                                  ? 'crosshair'
                                  : (handleDragCursor() ?? guideCursor())),
                          }}
                          data-format-painter={painter.active() || undefined}
                          onPointerDown={onPointerDown}
                          onPointerMove={onPointerMove}
                          onPointerUp={onPointerUp}
                          onPointerCancel={cancelStageGesture}
                          onDblClick={onDoubleClick}
                          onKeyDown={onStageKeyDown}
                          // Kobalte's trigger does not call onContextMenu; capture runs first.
                          oncapture:contextmenu={onContextMenu}
                          onCopy={onStageCopy}
                          onCut={onStageCut}
                          onPaste={onStagePaste}
                        >
                          <Show when={collaboration && session.currentSlide()}>
                            {(slide) => (
                              <PeerSelections
                                peers={collaboration?.peers() ?? []}
                                slide={slide()}
                                width={slideW()}
                                height={slideH()}
                                unit={unit()}
                              />
                            )}
                          </Show>
                          <Show when={masterActive() && session.currentSlide()}>
                            {(page) => (
                              <PlaceholderOutlines
                                page={page()}
                                width={slideW()}
                                height={slideH()}
                                unit={unit()}
                              />
                            )}
                          </Show>
                          <Show
                            when={showAnimationTags() && session.currentSlide()}
                          >
                            {(slide) => (
                              <AnimationTags
                                slide={slide()}
                                width={slideW()}
                                height={slideH()}
                                unit={unit()}
                                picked={picked()}
                              />
                            )}
                          </Show>
                          <SpellSquiggles
                            squiggles={spell.squiggles()}
                            width={slideW()}
                            height={slideH()}
                            unit={unit()}
                          />
                          <SelectionOverlay
                            width={slideW()}
                            height={slideH()}
                            unit={unit()}
                            // Edit Points draws the outline instead.
                            selection={
                              editPoints.active()
                                ? undefined
                                : overlay().selection
                            }
                            outlines={overlay().outlines}
                            showHandles={!readonly()}
                            touch={pan.touching()}
                            rotatable={overlay().rotatable}
                            previews={overlay().previews}
                            marquee={overlay().marquee}
                            cellRange={overlay().cellRange}
                            guide={overlay().guide}
                            smartGuides={editor.guides() ?? undefined}
                            caret={overlay().caret}
                            textSelection={overlay().textSelection}
                            selectionEnds={overlay().selectionEnds}
                            onSelectionEndDown={onSelectionEndDown}
                            editing={!!editor.editing()}
                            onHandleDown={(kind, handle, e) => {
                              e.stopPropagation();
                              stage.setPointerCapture(e.pointerId);
                              editor.handleDown(kind, handle, toSlide(e));
                            }}
                          />
                          <Show when={overlay().selectionEnds}>
                            {(ends) => (
                              <TextTouchBar
                                // Kept on the slide: about half the bar's width in.
                                x={Math.min(
                                  Math.max(
                                    ((ends().start[0].x + ends().end[1].x) /
                                      2) *
                                      scale(),
                                    130
                                  ),
                                  Math.max(130, slideW() * scale() - 130)
                                )}
                                // Below the top edge, with room for the bar.
                                y={Math.max(
                                  Math.min(ends().start[0].y, ends().end[0].y) *
                                    scale(),
                                  56
                                )}
                                readonly={readonly()}
                                onCut={cutCommand}
                                onCopy={copyCommand}
                                onPaste={() =>
                                  fireAndForget(
                                    clipboard.pasteText(),
                                    'pptx-editor'
                                  )
                                }
                                onSelectAll={() => editor.selectAllText()}
                              />
                            )}
                          </Show>
                          <textarea
                            ref={input}
                            data-testid="pptx-text-input"
                            tabIndex={-1}
                            aria-label="Slide text"
                            class="pointer-events-none absolute h-4 w-px resize-none overflow-hidden border-0 bg-transparent p-0 text-transparent caret-transparent opacity-0 outline-none"
                            style={inputPosition()}
                            autocomplete="off"
                            spellcheck={false}
                            onKeyDown={onInputKeyDown}
                            onBeforeInput={onBeforeInput}
                            onCompositionEnd={onCompositionEnd}
                            onCopy={onTextCopy}
                            onCut={onTextCut}
                            onPaste={onTextPaste}
                          />
                          <Show when={cellEdit()}>
                            {(cell) => (
                              <textarea
                                id="pptx-cell-input"
                                data-testid="pptx-cell-input"
                                class="absolute z-10 resize-none rounded-sm border-2 border-accent bg-surface p-1 text-ink text-sm shadow-lg outline-none"
                                style={{
                                  left: `${cell().rect.x * scale()}px`,
                                  top: `${cell().rect.y * scale()}px`,
                                  width: `${Math.max(80, cell().rect.w * scale())}px`,
                                  height: `${Math.max(32, cell().rect.h * scale())}px`,
                                }}
                                value={cell().text}
                                ref={(el) => queueMicrotask(() => el.focus())}
                                onPointerDown={(e) => e.stopPropagation()}
                                onKeyDown={(e) => {
                                  e.stopPropagation();
                                  if (e.key === 'Enter' && !e.shiftKey) {
                                    e.preventDefault();
                                    fireAndForget(
                                      commitCell(e.currentTarget.value),
                                      'pptx-editor'
                                    );
                                  } else if (e.key === 'Escape') {
                                    e.preventDefault();
                                    setCellEdit(null);
                                  }
                                }}
                                onBlur={(e) =>
                                  fireAndForget(
                                    commitCell(e.currentTarget.value),
                                    'pptx-editor'
                                  )
                                }
                              />
                            )}
                          </Show>
                        </ContextMenu.Trigger>
                        <ContextMenu.Portal>
                          <MenuContent
                            onCloseAutoFocus={(e) => {
                              const focus = focusAfterMenu;
                              if (!focus) return;
                              focusAfterMenu = undefined;
                              e.preventDefault();
                              focus();
                            }}
                          >
                            <Show
                              when={
                                masterActive() && menuTarget().kind === 'canvas'
                              }
                            >
                              <MenuItem
                                text="Select all"
                                icon={SelectionAll}
                                shortcut="cmd+a"
                                onClick={() => editor.selectAll()}
                              />
                              {masterMenu(master.page())}
                            </Show>
                            <Show
                              when={
                                !masterActive() ||
                                menuTarget().kind !== 'canvas'
                              }
                            >
                              <StageMenuItems
                                target={menuTarget()}
                                a={{
                                  commands,
                                  readonly: readonly(),
                                  copy: copyCommand,
                                  cut: cutCommand,
                                  paste: pasteCommand,
                                  canPaste: true,
                                  editText: () => {
                                    const s = editor.selectedShape();
                                    if (s)
                                      fireAndForget(
                                        startEditing(s.id),
                                        'pptx-editor'
                                      );
                                  },
                                  openFormatPane,
                                  replacePicture: () =>
                                    replacePictureInput.click(),
                                  crop: () =>
                                    fireAndForget(crop.enter(), 'pptx-editor'),
                                  editPoints: canEditPoints(
                                    editor.selectedShape()
                                  )
                                    ? () =>
                                        fireAndForget(
                                          editPoints.enter(),
                                          'pptx-editor'
                                        )
                                    : undefined,
                                  editChartData: () => {
                                    const s = editor.selectedShape();
                                    if (s) chartEditor(s);
                                  },
                                  changeChartType: () => {
                                    const s = editor.selectedShape();
                                    if (s) chartEditor(s);
                                  },
                                  smartArt: () => (
                                    <SmartArtMenuItems
                                      smartArt={smartArt}
                                      readonly={readonly()}
                                    />
                                  ),
                                  selectRows: selectWholeRows,
                                  selectColumns: selectWholeColumns,
                                  selectTable: selectWholeTable,
                                  layouts: (
                                    session.outline()?.layouts ?? []
                                  ).map((l) => l.name),
                                  currentLayout: session.currentSlide()?.layout,
                                  swatches: swatches(),
                                  newSlide: () =>
                                    fireAndForget(
                                      commands.addSlide(),
                                      'pptx-editor'
                                    ),
                                  hideSlide: () => {
                                    const s = session.currentSlide();
                                    if (s)
                                      fireAndForget(
                                        commands.toggleHidden(s),
                                        'pptx-editor'
                                      );
                                  },
                                  slideHidden: !!session.currentSlide()?.hidden,
                                  isPicture:
                                    editor.selectedShape()?.kind === 'picture',
                                  isGroup: editor
                                    .selection()
                                    .some((s) => s.kind === 'group'),
                                  selectionCount: editor.selection().length,
                                  textShape:
                                    !!editor.selectedShape()?.textEditable,
                                  savePicture: () =>
                                    fireAndForget(
                                      saveShapePicture(),
                                      'pptx-editor'
                                    ),
                                  link: menuLink(),
                                  editLink: () =>
                                    fireAndForget(
                                      openLinkDialog(),
                                      'pptx-editor'
                                    ),
                                  openLink: followLink,
                                  guides: {
                                    shown: view.options().drawingGuides,
                                    toggle: () =>
                                      view.set({
                                        drawingGuides:
                                          !view.options().drawingGuides,
                                      }),
                                    gridlines: view.options().gridlines,
                                    toggleGridlines: () =>
                                      view.set({
                                        gridlines: !view.options().gridlines,
                                      }),
                                    smartGuides: view.options().guides,
                                    toggleSmartGuides: () =>
                                      view.set({
                                        guides: !view.options().guides,
                                      }),
                                    add: (orient) =>
                                      fireAndForget(
                                        guides.add(orient),
                                        'pptx-editor'
                                      ),
                                    remove: (index) =>
                                      fireAndForget(
                                        guides.remove(index),
                                        'pptx-editor'
                                      ),
                                    recolor: (index, color) =>
                                      fireAndForget(
                                        guides.recolor(index, color),
                                        'pptx-editor'
                                      ),
                                  },
                                  removeLink: () => {
                                    const target = commands.linkTarget();
                                    if (target)
                                      fireAndForget(
                                        commands.applyLink(target, ''),
                                        'pptx-editor'
                                      );
                                  },
                                  newComment: readonly()
                                    ? undefined
                                    : () => {
                                        focusAfterMenu = () =>
                                          root
                                            .querySelector<HTMLElement>(
                                              '[data-comment-draft] textarea'
                                            )
                                            ?.focus();
                                        comments.newComment();
                                      },
                                  spelling: spellMenu(),
                                }}
                              />
                            </Show>
                          </MenuContent>
                        </ContextMenu.Portal>
                      </ContextMenu>
                      <SmartArtStage
                        smartArt={smartArt}
                        shapes={session.currentSlide()?.shapes ?? []}
                        scale={scale()}
                        slideWidth={slideW()}
                        room={() => {
                          hostSize();
                          const host = stageHost.getBoundingClientRect();
                          const slide = stage.getBoundingClientRect();
                          return {
                            left: slide.left - host.left,
                            right: host.right - slide.right,
                          };
                        }}
                        readonly={readonly()}
                        onDone={focusStage}
                      />
                      <Show when={view.options().drawingGuides}>
                        <GuidesOverlay
                          width={slideW()}
                          height={slideH()}
                          scale={scale()}
                          guides={session.outline()?.guides ?? []}
                          layoutGuides={
                            session.currentSlide()?.layoutGuides ?? []
                          }
                          drag={guides.drag()}
                          themeColors={themeColors()}
                        />
                      </Show>
                      <Show when={view.options().gridlines}>
                        <Gridlines
                          width={slideW()}
                          height={slideH()}
                          scale={scale()}
                          spacing={view.options().gridSpacing}
                        />
                      </Show>
                      <Show when={view.options().ruler}>
                        <Rulers
                          width={slideW()}
                          height={slideH()}
                          scale={scale()}
                          selection={unionBounds(editor.selection().map(boxOf))}
                        />
                      </Show>
                      <Show when={selectedMedia()}>
                        {(shape) => {
                          const box = () => ({
                            x: shape().x * scale(),
                            y: shape().y * scale(),
                            w: shape().w * scale(),
                            h: shape().h * scale(),
                          });
                          return (
                            <Show
                              when={playing() === shape().id && shape().media}
                              fallback={
                                <MediaPlayButton
                                  box={box()}
                                  kind={
                                    shape().media?.kind === 'audio'
                                      ? 'audio'
                                      : 'video'
                                  }
                                  onPlay={() => setPlaying(shape().id)}
                                />
                              }
                            >
                              {(media) => (
                                <MediaPlayer
                                  media={media()}
                                  box={box()}
                                  urls={mediaUrls}
                                  onEnded={() => setPlaying(undefined)}
                                />
                              )}
                            </Show>
                          );
                        }}
                      </Show>
                      <Show when={editPoints.active()}>
                        <EditPointsOverlay
                          points={editPoints}
                          scale={scale()}
                        />
                      </Show>
                      <Show when={crop.active()}>
                        <CropOverlay
                          crop={crop}
                          images={pictureImages}
                          themeColors={themeColors()}
                          scale={scale()}
                        />
                      </Show>
                      <Show
                        when={
                          comments.markup() &&
                          (comments.threads().length > 0 || commentDraft())
                        }
                      >
                        <CommentMarkers
                          threads={comments.threads()}
                          draft={commentDraft()}
                          scale={scale()}
                          width={slideW() * scale()}
                          height={slideH() * scale()}
                          findShape={editor.findShape}
                          selected={comments.selected()}
                          onPick={(id) => comments.select(id)}
                        />
                      </Show>
                    </SlideStage>
                  </Show>
                </div>
              </div>
              <OfficeImageDropOverlay active={imageDrop.isDraggingOver()} />
            </div>
          </>
        }
        panes={
          <>
            <Show when={spellingPane.open()}>
              <SpellingPane
                pane={spellingPane}
                readonly={readonly()}
                onClose={() => {
                  spellingPane.close();
                  refocus();
                }}
              />
            </Show>
            <Show when={comments.paneOpen() && session.currentSlide()}>
              {(slide) => (
                <CommentsPane
                  comments={comments}
                  slideId={slide().id}
                  readonly={readonly()}
                  onClose={() => {
                    comments.setPaneOpen(false);
                    refocus();
                  }}
                />
              )}
            </Show>
            <Show when={selectionPane() && session.currentSlide()}>
              {(slide) => (
                <SelectionPane
                  slide={slide()}
                  selectedIds={editor.selectedIds()}
                  readonly={readonly()}
                  onSelect={(id, toggle) =>
                    toggle ? editor.toggleSelected(id) : editor.select(id)
                  }
                  onRename={(id, name) =>
                    fireAndForget(commands.renameShape(id, name), 'pptx-editor')
                  }
                  onHide={(ids, hidden) =>
                    fireAndForget(
                      commands.setShapesHidden(ids, hidden),
                      'pptx-editor'
                    )
                  }
                  onMove={(id, steps) =>
                    fireAndForget(
                      commands.moveInZOrder(id, steps),
                      'pptx-editor'
                    )
                  }
                  onClose={() => {
                    rightPane.close('selection');
                    refocus();
                  }}
                />
              )}
            </Show>
            <Show when={animationPane()}>
              <AnimationPane
                env={env}
                onSelectShape={(id) => {
                  const top = session
                    .currentSlide()
                    ?.shapes.find(
                      (s) =>
                        s.id === id ||
                        (s.children ?? []).some((c) => c.id === id)
                    );
                  if (top) editor.select(top.id);
                }}
                onClose={() => {
                  rightPane.close('animations');
                  refocus();
                }}
              />
            </Show>
            <Show when={pane()}>
              {(section) => (
                <FormatPane
                  section={section()}
                  onSection={setPane}
                  onClose={() => {
                    setPane(null);
                    refocus();
                  }}
                  env={env}
                />
              )}
            </Show>
          </>
        }
        dataPanel={
          <Show when={chartDataSource()} keyed>
            {(open) => (
              <ChartDataPanel
                title={chartShape(open)?.name ?? 'Chart'}
                roles={chartRoles(open.data.ranges)}
                readonly={readonly()}
                source={embeddedChartSheet({
                  data: open.data,
                  embeddedBytes: open.embeddedBytes,
                  commit: (edit) => commitChartCells(open, edit),
                  finish: () => session.breakGroup(),
                  undoStructure: (before, steps) =>
                    undoChartStructure(open, before, steps),
                  redoStructure: () => redoChartStructure(open),
                })}
                onClose={() => {
                  setChartDataShape(null);
                  queueMicrotask(focusStage);
                }}
              />
            )}
          </Show>
        }
        notes={
          <Show
            when={
              notesVisible() &&
              !sorter() &&
              !masterActive() &&
              session.currentSlide()
            }
          >
            {(slide) => (
              <NotesPanel
                slideId={slide().id}
                notes={slide().notes ?? ''}
                readonly={readonly()}
                onType={notesTyping.type}
                onDone={notesTyping.done}
              />
            )}
          </Show>
        }
        status={
          <div
            class="flex h-6 shrink-0 items-center gap-3 border-edge-muted border-t bg-panel px-3 text-ink-muted text-xs"
            data-testid="pptx-status-bar"
            data-pptx-region="status"
          >
            <span data-testid="pptx-status-slide">
              <Show
                when={!masterActive()}
                fallback={
                  <span data-testid="pptx-status-master">Slide Master</span>
                }
              >
                Slide {session.slideIndex() + 1} of{' '}
                {session.outline()?.slides.length ?? 0}
              </Show>
            </span>
            <Show when={selectedSlideIds().length > 1}>
              <span data-testid="pptx-status-selected">
                {selectedSlideIds().length} slides selected
              </span>
            </Show>
            <span class="flex-1" />
            <button
              type="button"
              class="inline-flex h-6 items-center hover:text-ink"
              aria-pressed={notesVisible()}
              onClick={() => setNotesVisible((v) => !v)}
            >
              Notes
            </button>
            <button
              type="button"
              class="inline-flex h-6 min-w-6 items-center justify-center hover:text-ink"
              classList={{ 'text-ink': !sorter() && !masterActive() }}
              aria-pressed={!sorter() && !masterActive()}
              aria-label="Normal view"
              data-testid="pptx-view-normal"
              onClick={() => {
                if (masterActive())
                  fireAndForget(closeSlideMaster(), 'pptx-editor');
                else setSorter(false);
              }}
            >
              <Rectangle class="size-3.5" />
            </button>
            <button
              type="button"
              class="inline-flex h-6 min-w-6 items-center justify-center hover:text-ink"
              classList={{ 'text-ink': sorter() }}
              aria-pressed={sorter()}
              aria-label="Slide sorter"
              data-testid="pptx-view-sorter"
              onClick={() => {
                if (masterActive())
                  fireAndForget(
                    closeSlideMaster().then(() => setSorter(true)),
                    'pptx-editor'
                  );
                else setSorter(true);
              }}
            >
              <SquaresFour class="size-3.5" />
            </button>
            <Show when={!sorter()}>
              <button
                type="button"
                class="inline-flex h-6 min-w-6 items-center justify-center hover:text-ink"
                aria-label="Zoom out"
                onClick={() => zoomBy(1 / 1.25)}
              >
                −
              </button>
              <input
                type="range"
                aria-label="Zoom"
                min={10}
                max={400}
                value={Math.round((scale() / PX_PER_PT) * 100)}
                class="w-24 accent-accent"
                onInput={(e) => setZoom(Number(e.currentTarget.value) / 100)}
              />
              <button
                type="button"
                class="inline-flex h-6 min-w-6 items-center justify-center hover:text-ink"
                aria-label="Zoom in"
                onClick={() => zoomBy(1.25)}
              >
                +
              </button>
              <button
                type="button"
                class="inline-flex h-6 w-10 items-center justify-end tabular-nums hover:text-ink"
                aria-label={`${Math.round((scale() / PX_PER_PT) * 100)}%, fit slide to window`}
                data-testid="pptx-zoom"
                onClick={() => setZoom('fit')}
              >
                {Math.round((scale() / PX_PER_PT) * 100)}%
              </button>
            </Show>
          </div>
        }
      />
      {/* Screen readers hear the selection, or the slide with none; outside
          the layout, so the slide sorter (which hides the stage) keeps it. */}
      <div
        class="sr-only"
        role="status"
        aria-live="polite"
        data-testid="pptx-announcer"
      >
        {selectionAnnouncement(editor.selection(), stageName())}
      </div>
      <input
        ref={replacePictureInput}
        type="file"
        accept="image/png,image/jpeg,image/gif"
        class="hidden"
        onChange={(e) => {
          const file = e.currentTarget.files?.[0];
          e.currentTarget.value = '';
          if (file) fireAndForget(replacePicture(file), 'pptx-editor');
        }}
      />
      <Show
        when={
          chartDataShape() && !chartDataSource()
            ? chartShape(chartDataShape()!)
            : undefined
        }
      >
        {(shape) => (
          <ChartDataEditor
            shape={shape()}
            readonly={readonly()}
            onApply={(data) => commands.setChartData(shape().id, data)}
            onClose={() => {
              setChartDataShape(null);
              queueMicrotask(focusStage);
            }}
          />
        )}
      </Show>
      <Show when={smartArt.dialog.open()}>
        <SmartArtDialog
          catalog={smartArt.catalog()}
          preview={smartArt.preview}
          onInsert={(layout) =>
            fireAndForget(smartArt.insert(layout), 'pptx-editor')
          }
          onClose={() => {
            smartArt.dialog.setOpen(false);
            queueMicrotask(returnFocus);
          }}
        />
      </Show>
      <Show when={linkEdit() && session.outline()}>
        {(deck) => (
          <LinkDialog
            engine={engine}
            deck={deck()}
            current={session.slideIndex()}
            target={linkEdit()!}
            onApply={(link, tip, text) => {
              const target = linkEdit();
              if (target)
                fireAndForget(
                  commands.applyLink(target, link, tip, text),
                  'pptx-editor'
                );
            }}
            onClose={() => {
              setLinkEdit(undefined);
              queueMicrotask(refocus);
            }}
          />
        )}
      </Show>
      <Show when={exporting() && session.deck()}>
        {(deck) => (
          <ExportDialog
            engine={engine}
            deck={deck()}
            current={slidePosition()}
            selected={deck()
              .slides.map((s, i) =>
                selectedSlideIds().includes(s.id) ? i : -1
              )
              .filter((i) => i >= 0)}
            fileName={context.fileName()}
            download={context.download}
            notifyError={context.notifyError}
            onClose={() => {
              setExporting(false);
              queueMicrotask(refocus);
            }}
          />
        )}
      </Show>
      <Show when={printing() && session.deck()}>
        {(deck) => (
          <PrintDialog
            engine={engine}
            deck={deck()}
            current={slidePosition()}
            fileName={context.fileName()}
            download={context.download}
            notifyError={context.notifyError}
            onClose={() => {
              setPrinting(false);
              queueMicrotask(refocus);
            }}
          />
        )}
      </Show>
      <Show when={master.renaming()}>
        {(page) => (
          <RenameLayoutDialog
            master={!page().layout}
            name={page().layout?.name ?? page().master.name}
            onRename={(name) =>
              fireAndForget(master.rename(page(), name), 'pptx-editor')
            }
            onClose={() => {
              master.stopRename();
              queueMicrotask(refocus);
            }}
          />
        )}
      </Show>
      <Show when={backgroundDialog()}>
        <BackgroundDialog
          env={env}
          onClose={() => {
            setBackgroundDialog(false);
            refocus();
          }}
        />
      </Show>
      <DeckSetupDialogs
        setup={deckSetup}
        deck={session.outline()}
        slide={session.currentSlide()}
        selectedCount={selectedSlideIds().length}
        readonly={readonly()}
        onClosed={() => queueMicrotask(returnFocus)}
      />
      <Show when={presenting() && session.deck()}>
        {(deck) => {
          const onExit = (index: number) => {
            setPresenting(null);
            if (!masterActive()) editor.goToSlide(index);
            queueMicrotask(returnFocus);
          };
          return (
            <Show
              when={presenting()?.presenter}
              fallback={
                <SlideShow
                  engine={engine}
                  deck={deck()}
                  start={presenting()?.start ?? 0}
                  onExit={onExit}
                />
              }
            >
              <PresenterView
                engine={engine}
                deck={deck()}
                start={presenting()?.start ?? 0}
                onExit={onExit}
              />
            </Show>
          );
        }}
      </Show>
    </div>
  );
}
