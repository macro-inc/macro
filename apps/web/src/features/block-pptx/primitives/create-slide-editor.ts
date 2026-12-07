/**
 * Interaction state for the slide on screen: rendering, shape selection,
 * move/resize/rotate drags, nudging, and in-place text editing.
 *
 * The engine renders; this primitive decides what to ask for. While a shape
 * is dragged or typed into, the stage shows two layers (everything else, and
 * the shape alone, with the shapes above it on top) so feedback never waits
 * for a full-slide render.
 */

import type { RenderTrace } from '@core/pptx-engine/telemetry';
import type {
  CellRef,
  EditOp,
  ShapeOutline,
  SlideOutline,
  TextLayoutInfo,
  TextPos,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import {
  type Accessor,
  batch,
  createEffect,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import type { PresentationEngine } from '../context/pptx-editor-context';
import {
  extendSelection,
  lineEdge,
  logicalArrow,
  moveHorizontal,
  moveParagraph,
  moveVertical,
  moveWord,
  orderRange,
  positionAt,
  type SelectUnit,
  textEnd,
  textInRange,
  unitAt,
  unitForClicks,
} from '../core/caret';
import {
  type Box,
  boxContains,
  boxOf,
  type Handle,
  hitTest,
  type Point,
  resizeBox,
  rotateBoxAbout,
  rotationToward,
} from '../core/geometry';
import {
  boundsOf,
  type Rect,
  rectFromPoints,
  scaleBox,
  shapesInRect,
  unionBounds,
} from '../core/selection';
import { type Guides, snapMove } from '../core/snap';
import {
  clampPos,
  deleteCommand,
  formatRange,
  insertCommand,
  isCollapsed,
  selectAll as selectAll_,
  type TextSelection,
  type TextTarget,
} from '../core/text-commands';
import type { PresentationSession } from './create-presentation-session';
import type { RenderQueue } from './create-render-queue';

export type DragKind = 'move' | 'resize' | 'rotate' | 'marquee';

export interface DragState {
  kind: DragKind;
  /** The shapes dragged, with their boxes when the drag began. */
  shapes: { id: number; origin: Box }[];
  /** For one shape, its id (layers are rendered for it). */
  shape?: number;
  handle?: Handle;
  start: Point;
  current: Point;
  /** The single shape's box, or the selection bounds of several. */
  origin: Box;
  /** Whether the pointer moved far enough to count as a drag. */
  active: boolean;
  keepAspect: boolean;
  /** Marquee: add to the selection instead of replacing it. */
  additive?: boolean;
  /** A click without a drag narrows a multi-selection to this shape. */
  collapseTo?: number;
}

export interface EditingState {
  shape: number;
  /** The table cell being edited, when the shape is a table. */
  cell?: CellRef;
  /** The edited cell's box (slide space), for hit testing. */
  bounds?: Box;
  layout: TextLayoutInfo | null;
  selection: TextSelection;
  /** Column kept while moving vertically (layout space). */
  goalX?: number;
}

/**
 * The press editing starts from while the text's first layout is still
 * loading: where it landed, what it selects, where a drag from it has got
 * to, where a Shift-click since then extends it to (and has been dragged
 * to), and whether the pointer is still down.
 */
interface PendingPress {
  shape: number;
  at: Point;
  unit: SelectUnit;
  to?: Point;
  extend?: Point;
  pressed: boolean;
}

/** An undo step made by editing text, and where the selection was around it. */
interface TextStep {
  slide: number;
  shape: number;
  cell?: CellRef;
  /** The selection before the step's first edit (where undo puts it back). */
  before: TextSelection;
  /** The selection after its last edit (where redo puts it back). */
  after: TextSelection;
}

/** What the stage draws. */
export interface StageImages {
  /** The whole slide. */
  base?: ImageBitmap;
  /**
   * What is under the active shape (while dragging or editing); everything
   * but it when `front` is absent.
   */
  backdrop?: ImageBitmap;
  /** The active shape alone. */
  layer?: ImageBitmap;
  /** The shapes above the active one, drawn over it so it keeps its place. */
  front?: ImageBitmap;
  /** Offset of `layer` in points (move drags). */
  layerOffset: Point;
}

export interface SlideEditorOptions {
  engine: PresentationEngine;
  session: PresentationSession;
  queue: RenderQueue;
  canEdit: Accessor<boolean>;
  /** Pixel width to render the slide at. */
  renderWidth: Accessor<number>;
  /** Slide points per screen pixel, for drag thresholds. */
  pointsPerPixel: Accessor<number>;
  /**
   * Smart guides, the grid spacing moves snap to (View ▸ Grid), and the
   * drawing guides shown (View ▸ Guides).
   */
  snap?: Accessor<{ guides: boolean; grid?: number; drawingGuides?: Guides }>;
  /** Runs stage renders in the trace of the load that is showing the slide. */
  trace?: TraceContext;
}

const DRAG_THRESHOLD_PX = 3;

const STAGE_RENDER: RenderTrace = { purpose: 'stage' };

export function createSlideEditor(options: SlideEditorOptions) {
  const { engine, session, queue } = options;
  const [selectedIds, setSelectedIds] = createSignal<number[]>([]);
  const [drag, setDrag] = createSignal<DragState | null>(null);
  /** Smart guides shown while shapes are moved. */
  const [guides, setGuides] = createSignal<Guides | null>(null);
  const [editing, setEditing] = createSignal<EditingState | null>(null);
  const [images, setImages] = createSignal<StageImages>({
    layerOffset: { x: 0, y: 0 },
  });
  /** Layout of the selected (not edited) shape, for toolbar state. */
  const [selectedLayout, setSelectedLayout] =
    createSignal<TextLayoutInfo | null>(null);
  /** Whether the first stage render has landed or failed. */
  const [firstRenderSettled, setFirstRenderSettled] = createSignal(false);

  const slide = () => session.currentSlide();
  const index = () => session.slideIndex();
  const shapes = (): ShapeOutline[] => slide()?.shapes ?? [];
  /** A shape on the slide by id, including shapes inside groups. */
  const findShape = (id: number): ShapeOutline | undefined => {
    const walk = (list: ShapeOutline[]): ShapeOutline | undefined => {
      for (const s of list) {
        if (s.id === id) return s;
        const child = s.children && walk(s.children);
        if (child) return child;
      }
      return undefined;
    };
    return walk(shapes());
  };
  /** The selected shapes, in selection order. */
  const selection = (): ShapeOutline[] =>
    selectedIds()
      .map(findShape)
      .filter((s): s is ShapeOutline => !!s);
  /** The one selected shape's id, or null for none or several. */
  const selected = () => {
    const ids = selectedIds();
    return ids.length === 1 ? ids[0] : null;
  };
  const selectedShape = () => {
    const id = selected();
    return id === null ? undefined : findShape(id);
  };
  const setSelected = (id: number | null) =>
    setSelectedIds(id === null ? [] : [id]);

  // ---- images -------------------------------------------------------------

  const replaceImages = (next: Partial<StageImages>) =>
    setImages((current) => {
      for (const key of ['base', 'backdrop', 'layer', 'front'] as const) {
        if (key in next && current[key] && current[key] !== next[key])
          current[key]?.close();
      }
      return { ...current, ...next };
    });

  let baseRequest = 0;
  /** Whether a base render has finished, painted or failed: the editor's first paint. */
  const [baseSettled, setBaseSettled] = createSignal(false);
  /** Renders the full slide; drops the layers once it lands (no flash). */
  async function renderBase() {
    const s = untrack(slide);
    const width = untrack(options.renderWidth);
    if (!s || width <= 0) return;
    const request = ++baseRequest;
    try {
      const render = () => engine.render(s.index, width, STAGE_RENDER);
      const bitmap = await queue.urgent(() =>
        options.trace ? options.trace.run(render) : render()
      );
      if (request !== baseRequest) {
        bitmap.close();
        return;
      }
      setFirstRenderSettled(true);
      const keepLayers =
        untrack(editing) !== null || untrack(drag)?.active === true;
      replaceImages(
        keepLayers
          ? { base: bitmap }
          : {
              base: bitmap,
              backdrop: undefined,
              layer: undefined,
              front: undefined,
              layerOffset: { x: 0, y: 0 },
            }
      );
    } catch {
      // A failed render keeps the previous image; the next change retries.
      setFirstRenderSettled(true);
    }
    if (request === baseRequest) setBaseSettled(true);
  }

  // The slide's pixels change with its version and the stage size.
  createEffect(
    on(
      () =>
        [
          slide()?.id,
          slide() ? session.slideVersion(slide()!.id) : 0,
          options.renderWidth(),
        ] as const,
      ([id]) => {
        if (id === undefined) return;
        // While typing, the stage shows layers; the base catches up afterwards.
        if (untrack(editing)) return;
        fireAndForget(renderBase(), 'pptx-editor');
      }
    )
  );

  /**
   * The active shape's layer, and with `withBackdrop` what goes around it:
   * the slide under it and, for a top-level shape, the shapes above it, so a
   * shape low in the stack (a full-slide box) does not cover the rest.
   */
  /** Counts full layer renders (with what surrounds the shape). */
  let layersRequest = 0;
  async function renderLayers(shape: number, withBackdrop: boolean) {
    const request = withBackdrop ? ++layersRequest : layersRequest;
    const s = untrack(slide);
    const width = untrack(options.renderWidth);
    if (!s || width <= 0) return;
    const at = s.shapes.findIndex((x) => x.id === shape);
    const renderSpan = engine.renderSpan;
    const split = withBackdrop && at >= 0 && !!renderSpan;
    const around = async () => {
      if (!withBackdrop) return {};
      if (!split || !renderSpan) {
        const backdrop = await queue.urgent(() =>
          engine.renderLayer(s.index, width, 'without', shape, STAGE_RENDER)
        );
        return { backdrop, front: undefined };
      }
      const above = at < s.shapes.length - 1;
      const [backdrop, front] = await Promise.all([
        queue.urgent(() =>
          renderSpan(s.index, width, 0, at, true, STAGE_RENDER)
        ),
        above
          ? queue.urgent(() =>
              renderSpan(
                s.index,
                width,
                at + 1,
                s.shapes.length,
                false,
                STAGE_RENDER
              )
            )
          : undefined,
      ]);
      return { backdrop, front };
    };
    const [images, layer] = await Promise.all([
      around(),
      queue.urgent(() =>
        engine.renderLayer(s.index, width, 'only', shape, STAGE_RENDER)
      ),
    ]);
    // A later full render (a fresher outline) wins over one still in flight.
    if (withBackdrop && request !== layersRequest) {
      for (const bitmap of [layer, ...Object.values(images)]) bitmap?.close();
      return;
    }
    replaceImages({ ...images, layer });
  }

  // The split around the edited shape follows the slide's shapes: one added
  // or reordered by someone else lands in the outline after their change
  // arrives, so the layers are redrawn once it does.
  createEffect(
    on(
      () =>
        slide()
          ?.shapes.map((x) => x.id)
          .join(','),
      () => {
        const edit = untrack(editing);
        if (edit) fireAndForget(renderLayers(edit.shape, true), 'pptx-editor');
      },
      { defer: true }
    )
  );

  onCleanup(() =>
    replaceImages({
      base: undefined,
      backdrop: undefined,
      layer: undefined,
      front: undefined,
    })
  );

  // ---- selection ----------------------------------------------------------

  async function loadSelectedLayout(shape: number | null) {
    if (shape === null) {
      setSelectedLayout(null);
      return;
    }
    const s = findShape(shape);
    if (!s?.textEditable) {
      setSelectedLayout(null);
      return;
    }
    try {
      setSelectedLayout(await engine.textLayout(index(), shape));
    } catch {
      setSelectedLayout(null);
    }
  }

  function select(shape: number | null) {
    setSelection(shape === null ? [] : [shape]);
  }

  /** Replaces the selection. */
  function setSelection(ids: number[]) {
    const current = selectedIds();
    if (
      ids.length === current.length &&
      ids.every((id, i) => id === current[i])
    )
      return;
    if (editing()) stopEditing();
    setSelectedIds(ids);
    fireAndForget(
      loadSelectedLayout(ids.length === 1 ? ids[0] : null),
      'pptx-editor'
    );
  }

  /** Adds a shape to the selection, or takes it out. */
  function toggleSelected(shape: number) {
    const ids = selectedIds();
    setSelection(
      ids.includes(shape) ? ids.filter((id) => id !== shape) : [...ids, shape]
    );
  }

  /** Selects every visible shape on the slide. */
  function selectAll() {
    setSelection(
      shapes()
        .filter((s) => !s.hidden)
        .map((s) => s.id)
    );
  }

  // Other people's edits to this slide while typing: the backdrop is redrawn
  // around the edited shape, and its caret layout re-read if they touched it.
  const unsubscribeRemote = engine.onRemoteChange?.((result) => {
    const s = untrack(slide);
    const edit = untrack(editing);
    if (!s || !edit) return;
    if (!result.structureChanged && !result.changedSlides.includes(s.id))
      return;
    void renderLayers(edit.shape, true).catch(() => {});
    fireAndForget(refreshEditing(), 'pptx-editor');
  });
  onCleanup(() => unsubscribeRemote?.());

  /** Counts editing sessions, so late async work can tell it outlived one. */
  let editSession = 0;

  // A reloaded presentation invalidates selection and text editing.
  session.onReplaced(() => {
    editSession++;
    batch(() => {
      setEditing(null);
      setSelected(null);
      setSelectedLayout(null);
      setDrag(null);
    });
    textDrag = null;
    pendingPress = null;
    textSteps.clear();
  });

  function goToSlide(i: number) {
    stopEditing();
    batch(() => {
      setSelected(null);
      setSelectedLayout(null);
      setDrag(null);
      session.setSlideIndex(i);
    });
  }

  // ---- pointer ------------------------------------------------------------

  function beginDrag(
    kind: DragKind,
    list: ShapeOutline[],
    at: Point,
    extra: Partial<DragState> = {}
  ) {
    const one = list.length === 1 ? list[0] : undefined;
    const bounds = unionBounds(list.map(boxOf));
    setDrag({
      kind,
      shapes: list.map((s) => ({ id: s.id, origin: boxOf(s) })),
      shape: one?.id,
      start: at,
      current: at,
      origin: one
        ? boxOf(one)
        : bounds
          ? { ...bounds, rotation: 0 }
          : { x: at.x, y: at.y, w: 0, h: 0, rotation: 0 },
      active: false,
      keepAspect: one?.kind === 'picture' || (!one && kind === 'resize'),
      ...extra,
    });
  }

  let selectionRevision = 0;

  /**
   * Pointer down on the slide (not on a handle). `clicks` counts a double
   * (2) or triple (3) click: in text being edited they select the word or
   * the paragraph, and a drag from there grows by whole words or paragraphs.
   */
  function pointerDown(
    at: Point,
    opts: { shift: boolean; toggle?: boolean; clicks: number }
  ) {
    const edit = editing();
    if (edit) {
      const shape = findShape(edit.shape);
      const box = edit.bounds ?? (shape && boxOf(shape));
      const inside = box && boxContains(box, at, 2);
      // Shift extends by characters, however quickly it follows a press.
      const unit = opts.shift ? 'char' : unitForClicks(opts.clicks);
      if (inside && !edit.layout && loadingShape === edit.shape) {
        selectionRevision++;
        // A Shift-click extends the press editing started from; any other
        // press (the third of a fast triple-click) replaces it.
        pendingPress =
          opts.shift && pendingPress?.shape === edit.shape
            ? { ...pendingPress, extend: at, pressed: true }
            : { shape: edit.shape, at, unit, pressed: true };
        return;
      }
      if (inside && edit.layout) {
        const pos = positionAt(edit.layout, at);
        if (pos) {
          selectionRevision++;
          if (opts.shift) {
            setEditingSelection({ anchor: edit.selection.anchor, focus: pos });
            textDrag = {
              start: [edit.selection.anchor, edit.selection.anchor],
              unit,
            };
          } else {
            const range = unitAt(edit.layout, pos, unit);
            setEditingSelection({ anchor: range[0], focus: range[1] });
            textDrag = { start: range, unit };
          }
        }
        return;
      }
      selectionRevision++;
      stopEditing();
    }
    const hit = hitTest(shapes(), at);
    if (!hit) {
      if (!opts.shift && !opts.toggle) setSelection([]);
      beginDrag('marquee', [], at, {
        additive: opts.shift || opts.toggle,
      });
      return;
    }
    const ids = selectedIds();
    if (opts.shift || opts.toggle) {
      toggleSelected(hit.id);
      if (!selectedIds().includes(hit.id) || !options.canEdit()) return;
      beginDrag('move', selection(), at);
      return;
    }
    if (ids.includes(hit.id) && ids.length > 1) {
      if (options.canEdit())
        beginDrag('move', selection(), at, { collapseTo: hit.id });
      return;
    }
    select(hit.id);
    if (options.canEdit()) beginDrag('move', [hit], at);
  }

  /** A drag selecting text: the range its press selected, and by what unit. */
  let textDrag: { start: [TextPos, TextPos]; unit: SelectUnit } | null = null;

  function handleDown(
    kind: 'resize' | 'rotate',
    handle: Handle | undefined,
    at: Point
  ) {
    const list = selection();
    if (list.length === 0 || !options.canEdit()) return;
    beginDrag(kind, list, at, { handle });
  }

  function pointerMove(at: Point, opts: { shift: boolean; alt?: boolean }) {
    const edit = editing();
    if (edit && !edit.layout && pendingPress?.pressed) {
      // Applied once the layout lands (`firstSelection`).
      selectionRevision++;
      if (pendingPress.extend) pendingPress.extend = at;
      else pendingPress.to = at;
      return;
    }
    if (edit && textDrag && edit.layout) {
      const pos = positionAt(edit.layout, at);
      if (pos) {
        selectionRevision++;
        setEditingSelection(
          extendSelection(edit.layout, textDrag.start, pos, textDrag.unit)
        );
      }
      return;
    }
    const d = drag();
    if (!d) return;
    const distance =
      Math.hypot(at.x - d.start.x, at.y - d.start.y) / options.pointsPerPixel();
    const active = d.active || distance >= DRAG_THRESHOLD_PX;
    const layered = d.kind === 'move' && d.shape !== undefined;
    if (active && !d.active && layered) {
      fireAndForget(renderLayers(d.shape!, true), 'pptx-editor');
    }
    let current = at;
    if (d.kind === 'move' && active) {
      let dx = at.x - d.start.x;
      let dy = at.y - d.start.y;
      // Shift keeps the move horizontal or vertical.
      if (opts.shift) {
        if (Math.abs(dx) >= Math.abs(dy)) dy = 0;
        else dx = 0;
      }
      // Alt turns smart guides and the grid off, as in PowerPoint.
      const deck = session.outline();
      const bounds = unionBounds(d.shapes.map((x) => x.origin));
      const snapping = options.snap?.() ?? { guides: true };
      if (
        !opts.alt &&
        deck &&
        bounds &&
        (snapping.guides ||
          snapping.grid !== undefined ||
          snapping.drawingGuides !== undefined)
      ) {
        const moving = new Set(d.shapes.map((x) => x.id));
        const others = shapes()
          .filter((x) => !x.hidden && !moving.has(x.id))
          .map((x) => boundsOf(boxOf(x)));
        const snap = snapMove(
          { ...bounds, x: bounds.x + dx, y: bounds.y + dy },
          others,
          { w: deck.width, h: deck.height },
          5 * options.pointsPerPixel(),
          snapping
        );
        dx += opts.shift && dx === 0 ? 0 : snap.dx;
        dy += opts.shift && dy === 0 ? 0 : snap.dy;
        setGuides(snap.guides);
      } else {
        setGuides(null);
      }
      current = { x: d.start.x + dx, y: d.start.y + dy };
    }
    setDrag({
      ...d,
      current,
      active,
      keepAspect:
        d.kind === 'resize' &&
        (opts.shift ||
          d.shapes.length > 1 ||
          findShape(d.shape ?? -1)?.kind === 'picture'),
    });
    if (layered && active) {
      setImages((images) => ({
        ...images,
        layerOffset: { x: current.x - d.start.x, y: current.y - d.start.y },
      }));
    }
  }

  /** The marquee rectangle while one is dragged. */
  const marquee = (): Rect | undefined => {
    const d = drag();
    return d?.kind === 'marquee' && d.active
      ? rectFromPoints(d.start, d.current)
      : undefined;
  };

  /** Where each dragged shape would go. */
  function dragBoxes(d: DragState): { id: number; box: Box }[] {
    if (d.kind === 'marquee') return [];
    if (d.shapes.length === 1) {
      return [{ id: d.shapes[0].id, box: dragPreview(d) }];
    }
    if (d.kind === 'move') {
      const dx = d.current.x - d.start.x;
      const dy = d.current.y - d.start.y;
      return d.shapes.map((s) => ({
        id: s.id,
        box: { ...s.origin, x: s.origin.x + dx, y: s.origin.y + dy },
      }));
    }
    if (d.kind === 'rotate') {
      // Several shapes turn together about their bounds' center.
      const turn = dragPreview(d).rotation;
      const pivot = {
        x: d.origin.x + d.origin.w / 2,
        y: d.origin.y + d.origin.h / 2,
      };
      return d.shapes.map((s) => ({
        id: s.id,
        box: rotateBoxAbout(s.origin, pivot, turn),
      }));
    }
    const to = dragPreview(d);
    return d.shapes.map((s) => ({
      id: s.id,
      box: scaleBox(s.origin, d.origin, to),
    }));
  }

  /** The box a drag would produce. */
  function dragPreview(d: DragState): Box {
    switch (d.kind) {
      case 'move':
        return {
          ...d.origin,
          x: d.origin.x + d.current.x - d.start.x,
          y: d.origin.y + d.current.y - d.start.y,
        };
      case 'resize':
        return d.handle
          ? resizeBox(d.origin, d.handle, d.current, d.keepAspect)
          : d.origin;
      case 'rotate':
        return { ...d.origin, rotation: rotationToward(d.origin, d.current) };
      case 'marquee':
        return { ...rectFromPoints(d.start, d.current), rotation: 0 };
    }
  }

  async function pointerUp() {
    textDrag = null;
    if (pendingPress) pendingPress.pressed = false;
    const d = drag();
    setDrag(null);
    setGuides(null);
    if (!d) return;
    if (!d.active) {
      if (d.collapseTo !== undefined) select(d.collapseTo);
      return;
    }
    const s = slide();
    if (!s) return;
    if (d.kind === 'marquee') {
      const picked = shapesInRect(shapes(), rectFromPoints(d.start, d.current));
      setSelection(
        d.additive
          ? [
              ...selectedIds(),
              ...picked.filter((id) => !selectedIds().includes(id)),
            ]
          : picked
      );
      return;
    }
    if (d.kind === 'rotate' && d.shapes.length === 1) {
      await session.apply([
        {
          op: 'setTransform',
          slide: s.id,
          shape: d.shapes[0].id,
          rotation: dragPreview(d).rotation,
        },
      ]);
      return;
    }
    const ops: EditOp[] = dragBoxes(d).map(({ id, box }) =>
      d.kind === 'move'
        ? { op: 'setTransform', slide: s.id, shape: id, x: box.x, y: box.y }
        : d.kind === 'rotate'
          ? {
              op: 'setTransform',
              slide: s.id,
              shape: id,
              x: box.x,
              y: box.y,
              rotation: box.rotation,
            }
          : {
              op: 'setTransform',
              slide: s.id,
              shape: id,
              x: box.x,
              y: box.y,
              w: box.w,
              h: box.h,
            }
    );
    // Several shapes moved together render with the base image until saved.
    if (d.shape === undefined)
      replaceImages({
        backdrop: undefined,
        layer: undefined,
        front: undefined,
      });
    await session.apply(ops);
  }

  function cancelDrag() {
    setGuides(null);
    // No drag under way (a touch press handed to a word hold, say): the
    // layers belong to the text being edited and stay.
    if (!drag()) return;
    setDrag(null);
    replaceImages({
      backdrop: undefined,
      layer: undefined,
      front: undefined,
      layerOffset: { x: 0, y: 0 },
    });
  }

  // ---- shape commands -----------------------------------------------------

  async function nudge(dx: number, dy: number) {
    const list = selection();
    const s = slide();
    if (list.length === 0 || !s || !options.canEdit()) return;
    await session.apply(
      list.map((shape) => ({
        op: 'setTransform' as const,
        slide: s.id,
        shape: shape.id,
        x: shape.x + dx,
        y: shape.y + dy,
      })),
      `nudge:${s.id}:${list.map((x) => x.id).join(',')}`
    );
  }

  async function deleteSelected() {
    const list = selection();
    const s = slide();
    if (list.length === 0 || !s) return;
    setSelection([]);
    await session.apply(
      list.map((shape) => ({
        op: 'deleteShape' as const,
        slide: s.id,
        shape: shape.id,
      }))
    );
  }

  async function duplicateSelected() {
    const list = selection();
    const s = slide();
    if (list.length === 0 || !s) return;
    const result = await session.apply(
      list.map((shape) => ({
        op: 'duplicateShape' as const,
        slide: s.id,
        shape: shape.id,
        dx: 12,
        dy: 12,
      }))
    );
    const created = (result?.created ?? [])
      .map((c) => c.shape)
      .filter((id): id is number => id !== undefined);
    if (created.length > 0) setSelection(created);
  }

  // ---- text editing -------------------------------------------------------

  const target = (edit: EditingState): TextTarget | null => {
    const s = slide();
    return s
      ? {
          slide: s.id,
          shape: edit.shape,
          ...(edit.cell ? { cell: edit.cell } : {}),
        }
      : null;
  };

  function setEditingSelection(selection: TextSelection, goalX?: number) {
    setEditing((e) => (e ? { ...e, selection, goalX } : e));
  }

  /**
   * Resolves once the edited shape's first layout is in. Text commands wait
   * for it, so keys pressed while editing starts land where the caret will be.
   */
  let editReady: Promise<void> = Promise.resolve();
  /** Text batches sent but not yet answered; layouts are stale until it is 0. */
  let pendingTextOps = 0;

  /** The shape whose first text layout is loading, if any. */
  let loadingShape: number | null = null;
  /**
   * A press on the edited text while its first layout is still loading
   * (the third press of a fast triple-click): applied when the layout lands.
   */
  let pendingPress: PendingPress | null = null;

  /**
   * Enters text editing. With `at`, selects the `unit` there (a caret by
   * default, the word for a double-click); otherwise selects everything.
   * `held`: the press at `at` is still down, so moving the pointer drags
   * the selection from there by `unit`.
   */
  async function startEditing(
    shapeId: number,
    at?: Point,
    cell?: { ref: CellRef; bounds: Box; selectAll?: boolean },
    unit: SelectUnit = 'char',
    held = false
  ) {
    const shape = findShape(shapeId);
    if (!options.canEdit() || !shape) return;
    if (!cell && !shape.textEditable) return;
    pendingPress = at ? { shape: shapeId, at, unit, pressed: held } : null;
    loadingShape = shapeId;
    const started = ++editSession;
    expecting = null;
    batch(() => {
      setSelectedIds([shapeId]);
      setDrag(null);
      setEditing({
        shape: shapeId,
        cell: cell?.ref,
        bounds: cell?.bounds,
        layout: null,
        selection: {
          anchor: { paragraph: 0, offset: 0 },
          focus: { paragraph: 0, offset: 0 },
        },
      });
    });
    editReady = (async () => {
      const [layout] = await Promise.all([
        engine.textLayout(index(), shapeId, cell?.ref).catch(() => null),
        // Text commands wait on this; without layers the stage shows the base.
        renderLayers(shapeId, true).catch((error: unknown) =>
          Telemetry.error(error, { surface: 'pptx-editor' })
        ),
      ]);
      // Editing moved on (stopped, or another cell or box) while this
      // loaded: the newer session applies its own layout.
      if (editSession !== started) return;
      const press = finishLoading(shapeId);
      const selection = firstSelection(
        layout,
        press,
        cell && !cell.selectAll ? 'end' : 'all'
      );
      setEditing((e) =>
        e && e.shape === shapeId && sameCell(e.cell, cell?.ref)
          ? { ...e, layout, selection }
          : e
      );
    })();
    await editReady;
  }

  /** Ends a first layout load; returns the press editing starts from. */
  function finishLoading(shapeId: number): PendingPress | null {
    const press = pendingPress?.shape === shapeId ? pendingPress : null;
    if (loadingShape === shapeId) {
      loadingShape = null;
      pendingPress = null;
    }
    return press;
  }

  /**
   * Where editing starts: the press's unit, else the end of the text or all
   * of it (a shape's text, or a cell Tab moved into).
   */
  function firstSelection(
    layout: TextLayoutInfo | null,
    press: Omit<PendingPress, 'shape'> | null,
    otherwise: 'end' | 'all'
  ): TextSelection {
    const start = { paragraph: 0, offset: 0 };
    if (!layout) return { anchor: start, focus: start };
    const pos = press && positionAt(layout, press.at);
    if (press && pos) {
      const range = unitAt(layout, pos, press.unit);
      const to = press.to && positionAt(layout, press.to);
      const first = to
        ? extendSelection(layout, range, to, press.unit)
        : { anchor: range[0], focus: range[1] };
      // A Shift-click since: extends from that selection's anchor by
      // characters, as once the layout is there.
      const extend = press.extend && positionAt(layout, press.extend);
      if (extend) {
        const start: [TextPos, TextPos] = [first.anchor, first.anchor];
        if (press.pressed) textDrag = { start, unit: 'char' };
        return extendSelection(layout, start, extend, 'char');
      }
      // A drag that went on while the layout loaded, and goes on if the
      // pointer is still down.
      if (press.pressed) textDrag = { start: range, unit: press.unit };
      return first;
    }
    if (otherwise === 'end')
      return { anchor: textEnd(layout), focus: textEnd(layout) };
    return selectAll_(layout);
  }

  function stopEditing() {
    if (!editing()) return;
    editSession++;
    setEditing(null);
    textDrag = null;
    pendingPress = null;
    session.breakGroup();
    // The base render drops the layers when it lands.
    fireAndForget(renderBase(), 'pptx-editor');
    fireAndForget(loadSelectedLayout(selected()), 'pptx-editor');
  }

  // Coalesced refresh of the edited shape's layout and layer after a change.
  // A call during a refresh runs it once more and resolves with it, so its
  // caller gets a layout that includes its own change.
  let refreshing: Promise<void> | null = null;
  let refreshAgain = false;
  function refreshEditing(): Promise<void> {
    if (refreshing) {
      refreshAgain = true;
      // The refresh's starter reports a failure; joiners only wait for it.
      return refreshing.catch(() => {});
    }
    const run = async () => {
      // Started after `refreshing` is set, so the reset below always follows it.
      await Promise.resolve();
      try {
        do {
          refreshAgain = false;
          const edit = editing();
          if (!edit) break;
          const [layout] = await Promise.all([
            engine.textLayout(index(), edit.shape, edit.cell).catch(() => null),
            renderLayers(edit.shape, false),
          ]);
          // A layout fetched while later keystrokes are still in flight is
          // older than the caret; clamping against it would move the caret back.
          const settled = pendingTextOps === 0;
          setEditing((e) =>
            e && e.shape === edit.shape && sameCell(e.cell, edit.cell)
              ? {
                  ...e,
                  layout,
                  selection:
                    layout && settled
                      ? {
                          anchor: clampPos(layout, e.selection.anchor),
                          focus: clampPos(layout, e.selection.focus),
                        }
                      : e.selection,
                }
              : e
          );
        } while (refreshAgain);
      } finally {
        // In the same task as the last check of `refreshAgain`: a call after
        // it starts a new refresh instead of joining this finished one.
        refreshing = null;
      }
    };
    refreshing = run();
    return refreshing;
  }

  /** The latest text batch, settled once its layout is read back. */
  let lastText: Promise<unknown> = Promise.resolve();

  async function runText(
    ops: EditOp[],
    caret: TextPos,
    group: string | undefined
  ) {
    if (ops.length === 0) return;
    const edit = editing();
    const slideId = slide()?.id;
    setEditingSelection({ anchor: caret, focus: caret });
    pendingTextOps++;
    const done = (async () => {
      try {
        const step = await session.applyStep(ops, group);
        if (edit && slideId !== undefined)
          noteTextStep(step, slideId, edit, edit.selection);
      } finally {
        pendingTextOps--;
      }
      await refreshEditing();
    })();
    lastText = done.catch(() => {});
    await done;
  }

  /**
   * Undo steps made by editing text, by the engine's step id, so undo and
   * redo while editing that text can stay in it with the selection back where
   * it was. Steps without a note leave editing as before.
   */
  const textSteps = new Map<number, TextStep>();

  /** Notes the undo step a text edit just made or extended. */
  function noteTextStep(
    step: number | undefined,
    slideId: number,
    edited: EditingState,
    before: TextSelection
  ) {
    if (step === undefined) return;
    const known = textSteps.get(step);
    // The selection after is the edited text's own, if it is still edited.
    const now = editing();
    const same =
      slide()?.id === slideId &&
      now?.shape === edited.shape &&
      sameCell(now.cell, edited.cell);
    textSteps.set(step, {
      slide: slideId,
      shape: edited.shape,
      cell: edited.cell,
      before: known?.before ?? before,
      after: same ? now.selection : before,
    });
  }

  /** An undo or redo running in the text being edited. */
  let undoing: Promise<unknown> = Promise.resolve();

  /**
   * Text commands issued from now on wait for `start` (an edit about to
   * begin, such as a text box being inserted) and then for the editing it
   * begins, so keys typed meanwhile land in the new text in order.
   */
  function expectEditing(start: Promise<unknown>) {
    const token = {};
    const before = editReady;
    expecting = token;
    editReady = (async () => {
      // An edit already starting finishes first.
      await before;
      try {
        await start;
      } catch {
        // Its owner reports the failure; the commands go on without it.
      }
      // `start` began editing (a new `editReady`), or it didn't.
      if (expecting !== token) await editReady;
      else expecting = null;
    })();
  }
  /** The edit start `expectEditing` waits for, until editing replaces it. */
  let expecting: object | null = null;

  /** Resolves once editing has started and no undo of its text is running. */
  async function textReady() {
    // An edit that starts while this waits (Tab into the next cell) is
    // waited for too: keys after it belong to its text.
    let ready: Promise<void>;
    do {
      ready = editReady;
      await ready;
      await undoing;
    } while (ready !== editReady);
  }

  /**
   * Undoes (or redoes) the next step in place when it only edited the text
   * being edited: editing goes on with the selection where it was. False
   * when the step did anything else, which the caller undoes after leaving
   * editing.
   */
  function undoText(redo: boolean): Promise<boolean> {
    const run = undoTextNow(redo);
    undoing = run.catch(() => {});
    return run;
  }

  async function undoTextNow(redo: boolean): Promise<boolean> {
    await textSettled();
    const edit = editing();
    const s = slide();
    if (!edit || !s) return false;
    const history = session.history();
    const step = redo ? history.redoStep : history.undoStep;
    const note = step === undefined ? undefined : textSteps.get(step);
    if (
      !note ||
      note.slide !== s.id ||
      note.shape !== edit.shape ||
      !sameCell(note.cell, edit.cell)
    )
      return false;
    const started = editSession;
    await (redo ? session.redo() : session.undo());
    // Editing moved on (another box) while the step ran: it keeps its own
    // selection.
    if (editSession !== started) return true;
    setEditingSelection(redo ? note.after : note.before);
    await refreshEditing();
    return true;
  }

  /** The last text command's turn: released once it has made its changes. */
  let turn: Promise<void> = Promise.resolve();

  /**
   * Runs a text command after the ones before it and once editing has
   * started. The next command waits only for this one's synchronous part
   * (the caret or selection it sets, the edit it starts), not for the
   * engine, so fast typing still flows; a key arriving while an edit starts
   * (Tab into the next cell) then finds that edit, not the one before.
   * `settled` also waits for the text laid out after the commands before
   * (a caret move reads the layout), still holding the turn.
   */
  function inTurn<T>(run: () => Promise<T>, settled = false): Promise<T> {
    const previous = turn;
    let release = () => {};
    turn = new Promise<void>((resolve) => {
      release = resolve;
    });
    return (async () => {
      try {
        await previous;
        await textReady();
        if (settled) await textSettled();
        return run();
      } finally {
        // After `run`'s synchronous part, before the engine answers.
        release();
      }
    })();
  }

  /** Resolves once editing has started and text edits in flight have landed. */
  async function textSettled() {
    await editReady;
    await lastText;
  }

  const typingGroup = (edit: EditingState) =>
    `type:${slide()?.id}:${edit.shape}:${edit.cell ? `${edit.cell.row},${edit.cell.col}` : ''}`;

  function typeText(text: string) {
    // Runs in turn with the other text commands, once editing has started.
    return inTurn(async () => {
      const edit = editing();
      const t = edit && target(edit);
      if (!edit || !t) return;
      const cmd = insertCommand(t, edit.selection, text);
      await runText(cmd.ops, cmd.caret, typingGroup(edit));
    });
  }

  function deleteText(
    direction: -1 | 1,
    unit: 'char' | 'word' | 'line' = 'char'
  ) {
    // Runs in turn with the other text commands, once editing has started.
    return inTurn(async () => {
      const edit = editing();
      const t = edit && target(edit);
      if (!edit || !t || !edit.layout) return;
      let selection = edit.selection;
      if (unit === 'line' && isCollapsed(selection)) {
        selection = {
          anchor: lineEdge(edit.layout, selection.focus, direction > 0),
          focus: selection.focus,
        };
      }
      const cmd = deleteCommand(
        t,
        edit.layout,
        selection,
        direction,
        unit === 'word' ? 'word' : 'char'
      );
      if (cmd) await runText(cmd.ops, cmd.caret, typingGroup(edit));
    });
  }

  /** Arrow/Home/End handling. */
  function moveCaret(
    pressed: 'left' | 'right' | 'up' | 'down' | 'home' | 'end',
    opts: { extend: boolean; word: boolean; line: boolean }
  ) {
    // Runs in turn with the other text commands, once editing has started
    // and the text typed before it is laid out (the move reads the layout).
    const revision = selectionRevision;
    return inTurn(async () => {
      // A later click or drag may have set the selection during the wait.
      if (selectionRevision !== revision) return;
      const edit = editing();
      if (!edit?.layout) return;
      const { layout, selection } = edit;
      const key =
        pressed === 'home' || pressed === 'end'
          ? pressed
          : logicalArrow(layout, pressed);
      const collapsedMove =
        !opts.extend &&
        !isCollapsed(selection) &&
        (key === 'left' || key === 'right');
      if (collapsedMove) {
        const [a, b] = [selection.anchor, selection.focus].sort(
          (x, y) => x.paragraph - y.paragraph || x.offset - y.offset
        );
        const to = key === 'left' ? a : b;
        setEditingSelection({ anchor: to, focus: to });
        return;
      }
      let focus = selection.focus;
      let goalX: number | undefined;
      // Ctrl+Up/Down (Option on a Mac) moves by paragraph; Cmd+Up/Down and
      // Ctrl+Home/End go to the start or end of all the text.
      const vertical = key === 'up' || key === 'down';
      const edge = key === 'home' || key === 'end';
      const toTextEdge = (vertical && opts.line) || (edge && opts.word);
      if (toTextEdge || (vertical && opts.word)) {
        const forward = key === 'down' || key === 'end';
        const start = { paragraph: 0, offset: 0 };
        if (!toTextEdge) focus = moveParagraph(layout, focus, forward ? 1 : -1);
        else focus = forward ? textEnd(layout) : start;
        setEditingSelection({
          anchor: opts.extend ? selection.anchor : focus,
          focus,
        });
        return;
      }
      switch (key) {
        case 'left':
        case 'right': {
          const dir = key === 'left' ? -1 : 1;
          focus = opts.line
            ? lineEdge(layout, focus, dir > 0)
            : opts.word
              ? moveWord(layout, focus, dir)
              : moveHorizontal(layout, focus, dir);
          break;
        }
        case 'up':
        case 'down': {
          const moved = moveVertical(
            layout,
            focus,
            key === 'up' ? -1 : 1,
            edit.goalX
          );
          focus = moved.pos;
          goalX = moved.goalX;
          break;
        }
        case 'home':
        case 'end':
          focus = lineEdge(layout, focus, key === 'end');
          break;
      }
      setEditingSelection(
        { anchor: opts.extend ? selection.anchor : focus, focus },
        goalX
      );
    }, true);
  }

  /** Selects a range of the text being edited. */
  function selectText(anchor: TextPos, focus: TextPos) {
    selectionRevision++;
    setEditingSelection({ anchor, focus });
  }

  function selectAllText() {
    const edit = editing();
    if (edit?.layout) setEditingSelection(selectAll_(edit.layout));
  }

  function selectedText(): string {
    const edit = editing();
    if (!edit?.layout) return '';
    return textInRange(
      edit.layout,
      edit.selection.anchor,
      edit.selection.focus
    );
  }

  /**
   * Links `start`–`end` of the edited text (`link` `""` unlinks it). With
   * `text`, the range is first replaced by it (the dialog's "Text to
   * display"); an empty range takes `text` as new linked text.
   */
  function linkText(
    start: TextPos,
    end: TextPos,
    link: string,
    tip: string | undefined,
    text?: string
  ) {
    // Runs in turn with the other text commands, once editing has started.
    return inTurn(async () => {
      const edit = editing();
      const t = edit && target(edit);
      if (!edit?.layout || !t) return;
      const ops: EditOp[] = [];
      let to = end;
      if (text !== undefined && text !== textInRange(edit.layout, start, end)) {
        const cmd = insertCommand(t, { anchor: start, focus: end }, text);
        ops.push(...cmd.ops);
        to = cmd.caret;
      }
      if (start.paragraph === to.paragraph && start.offset === to.offset) {
        await runText(ops, to, undefined);
        return;
      }
      ops.push({
        op: 'formatText',
        ...t,
        start,
        end: to,
        props: { link, linkTip: link ? (tip ?? '') : undefined },
      });
      await runText(ops, to, undefined);
    });
  }

  /** Applies a command built for the selected text, then selects what it says. */
  function editSelection(
    build: (
      target: TextTarget,
      layout: TextLayoutInfo,
      range: [TextPos, TextPos]
    ) => { ops: EditOp[]; select: TextSelection } | null
  ) {
    // Runs in turn with the other text commands, once editing has started.
    return inTurn(async () => {
      const s = slide();
      const edit = editing();
      const t = edit && target(edit);
      if (!s || !edit?.layout || !t || isCollapsed(edit.selection)) return;
      const command = build(
        t,
        edit.layout,
        orderRange(edit.selection.anchor, edit.selection.focus)
      );
      if (!command || command.ops.length === 0) return;
      const step = await session.applyStep(command.ops);
      await refreshEditing();
      setEditingSelection(command.select);
      noteTextStep(step, s.id, edit, edit.selection);
    });
  }

  /** Applies formatting to the edited range, or to every selected text shape. */
  function formatWith(
    build: (target: TextTarget, range: [TextPos, TextPos] | null) => EditOp
  ) {
    // Runs in turn with the other text commands, once editing has started.
    return inTurn(async () => {
      const s = slide();
      if (!s) return;
      const edit = editing();
      if (edit) {
        const t = target(edit);
        if (!t) return;
        const range = formatRange(edit.layout, edit.selection);
        const done = (async () => {
          const step = await session.applyStep([build(t, range)]);
          noteTextStep(step, s.id, edit, edit.selection);
          await refreshEditing();
        })();
        lastText = done.catch(() => {});
        await done;
        return;
      }
      const list = selection().filter((x) => x.textEditable);
      if (list.length === 0) return;
      await session.apply(
        list.map((shape) => build({ slide: s.id, shape: shape.id }, null))
      );
      await loadSelectedLayout(selected());
    });
  }

  /** The layout and range toolbar state is computed from. */
  const formatSource = (): {
    layout: TextLayoutInfo | null;
    range: [TextPos, TextPos] | null;
  } => {
    const edit = editing();
    if (edit)
      return {
        layout: edit.layout,
        range: formatRange(edit.layout, edit.selection) ?? [
          edit.selection.focus,
          edit.selection.focus,
        ],
      };
    return { layout: selectedLayout(), range: null };
  };

  // Shapes removed underneath the selection (undo, delete) leave it.
  createEffect(
    on(slide, (s: SlideOutline | undefined) => {
      const ids = untrack(selectedIds);
      if (ids.length === 0) return;
      const kept = ids.filter((id) => s && findShape(id));
      if (kept.length === ids.length) return;
      untrack(() => {
        const edit = editing();
        if (edit && !kept.includes(edit.shape)) {
          editSession++;
          setEditing(null);
          pendingPress = null;
        }
        setSelectedIds(kept);
        fireAndForget(
          loadSelectedLayout(kept.length === 1 ? kept[0] : null),
          'pptx-editor'
        );
      });
    })
  );

  const sameCell = (a?: CellRef, b?: CellRef) =>
    a?.row === b?.row && a?.col === b?.col;

  return {
    images,
    baseSettled,
    firstRenderSettled,
    selected,
    selectedIds,
    selectedShape,
    selection,
    findShape,
    editing,
    drag,
    guides,
    dragPreview,
    dragBoxes,
    marquee,
    select,
    setSelection,
    toggleSelected,
    selectAll,
    goToSlide,
    pointerDown,
    handleDown,
    pointerMove,
    pointerUp,
    cancelDrag,
    nudge,
    deleteSelected,
    duplicateSelected,
    startEditing,
    stopEditing,
    typeText,
    linkText,
    textSettled,
    deleteText,
    moveCaret,
    selectAllText,
    undoText,
    expectEditing,
    inTurn,
    selectText,
    editSelection,
    selectedText,
    formatWith,
    formatSource,
    refreshEditing,
  };
}

export type SlideEditor = ReturnType<typeof createSlideEditor>;
