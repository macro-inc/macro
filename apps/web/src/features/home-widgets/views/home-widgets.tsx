/**
 * The person's items on desktop Home, under the composer, on a four-column
 * grid: each live (an artifact's page, a database's table, a note or canvas
 * in its editor, any other document as its card) with its name, its owner
 * when that isn't them, Open, and a menu to move, reset or remove it; then Add
 * widget. Widgets sit two to a row until resized. A widget's header drags it
 * to a new place, and its corner resizes it in whole cells (the arrow keys do too, from the corner). They start once
 * Home has painted and the browser is idle, and one that fails collapses to
 * one line, so Home never waits on a widget or goes blank because of one.
 */

import {
  createReorder,
  type ReorderLanding,
} from '@app/components/drag-drop/create-reorder';
import { DragSessionSensors } from '@app/components/drag-drop/drag-session-sensors';
import type { InsertionEdge } from '@app/components/drag-drop/horizontal-insertion';
import { widgetProps } from '@app/features/block-artifact/core/home-widget-page';
import { useAddArtifactToHome } from '@app/features/block-artifact/views/shared/add-to-home';
import { HomeSectionBoundary } from '@app/features/home/home-section-boundary';
import { t } from '@app/lib/i18n';
import {
  beginInteraction,
  TraceFlow,
  usePending,
} from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { idToDisplayName } from '@core/user/util';
import { getScrollParentElement } from '@core/util/scrollParent';
import ArrowDown from '@icon/system/regular/arrow-down.svg';
import ArrowUp from '@icon/system/regular/arrow-up.svg';
import ArrowsInSimple from '@icon/system/regular/arrows-in-simple.svg';
import ArrowsOutSimple from '@icon/system/regular/arrows-out-simple.svg';
import DotsSixVertical from '@icon/system/regular/dots-six-vertical.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import Plus from '@icon/system/regular/plus.svg';
import Trash from '@icon/system/regular/trash.svg';
import { useUserNames } from '@queries/auth';
import { queryReadyGate } from '@queries/gate';
import type { HomeWidget } from '@service-storage/home-widgets';
import { createElementSize } from '@solid-primitives/resize-observer';
import {
  createDraggable,
  createDroppable,
  DragDropProvider,
  DragOverlay,
} from '@thisbeyond/solid-dnd';
import { Button, Card, cn, Dropdown } from '@ui';
import { createSignal, For, Index, Match, Show, Switch } from 'solid-js';
import {
  DESKTOP_WIDGET_MAX_HEIGHT,
  moveWidget,
  WIDGET_READY_TIMEOUT_MS,
} from '../core/home-widgets';
import {
  backdropRows,
  GRID_COLUMNS,
  GRID_GAP_PX,
  GRID_ROW_PX,
  GRID_UNIT_PX,
  gridBreakout,
  gridLanding,
  placeWidget,
  resizeByKey,
  resizeTo,
  sizedHeight,
  slotUnits,
  startingSize,
  type WidgetSize,
  widgetColumns,
} from '../core/widget-grid';
import {
  createIdleStart,
  createWidgetLoad,
} from '../primitives/create-home-widget-load';
import {
  useHomeWidgets,
  useRemoveHomeWidget,
  useReorderHomeWidgets,
  useResizeHomeWidget,
} from '../queries/home-widgets';
import { useAddToHome } from './shared/add-to-home';
import { useHomeWidgetsAvailable } from './shared/home-widgets-available';
import { useOpenWidget } from './shared/open-widget';
import { WidgetBody } from './shared/widget-body';

/** A widget's header, its gap below included; a sized body takes the rest. */
const HEADER_PX = 34;

/** Presses on these in a header never start a drag. */
const NOT_A_HANDLE = 'button, a, input, [aria-haspopup]';

const PREVIEW_MARKER = 'data-home-widget-preview';

/** Where a dragged widget lands, with its line in the grid's own pixels. */
type GridDrop = ReorderLanding & { left: number; top: number; height: number };

type WidgetActions = {
  open: (widget: HomeWidget, shiftKey: boolean) => void;
  move: (itemId: string, delta: -1 | 1) => void;
  remove: (itemId: string) => void;
  /** `null` resets it to half width at its content's height; `done` runs once it is saved or not. */
  resize: (
    widget: HomeWidget,
    size: WidgetSize | null,
    done?: () => void
  ) => void;
  remix: (widget: HomeWidget) => void;
  remixing: () => boolean;
};

/** The size a widget is stored at, if the person sized it. */
const storedSize = (widget: HomeWidget): WidgetSize | undefined =>
  widget.settings.size ?? undefined;

const sameSize = (a: WidgetSize | undefined, b: WidgetSize | undefined) =>
  a?.columns === b?.columns && a?.rows === b?.rows;

function WidgetMenu(props: {
  widget: HomeWidget;
  first: boolean;
  last: boolean;
  actions: WidgetActions;
}) {
  return (
    <Dropdown>
      <Dropdown.Trigger
        variant="ghost"
        size="icon-sm"
        class="shrink-0 text-ink-muted"
        aria-label={t('homeWidgets.actions', { name: props.widget.name })}
      >
        <DotsThree class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-48 max-w-80">
        <Dropdown.Group>
          <Dropdown.Item
            disabled={props.first}
            onSelect={() => props.actions.move(props.widget.itemId, -1)}
          >
            <ArrowUp class="size-4 shrink-0" />
            <span class="flex-1 truncate">{t('homeWidgets.moveUp')}</span>
          </Dropdown.Item>
          <Dropdown.Item
            disabled={props.last}
            onSelect={() => props.actions.move(props.widget.itemId, 1)}
          >
            <ArrowDown class="size-4 shrink-0" />
            <span class="flex-1 truncate">{t('homeWidgets.moveDown')}</span>
          </Dropdown.Item>
          <Show when={storedSize(props.widget)}>
            <Dropdown.Item
              onSelect={() => props.actions.resize(props.widget, null)}
            >
              <ArrowsInSimple class="size-4 shrink-0" />
              <span class="flex-1 truncate">{t('homeWidgets.resetSize')}</span>
            </Dropdown.Item>
          </Show>
          <Dropdown.Item
            onSelect={() => props.actions.remove(props.widget.itemId)}
          >
            <Trash class="size-4 shrink-0" />
            <span class="flex-1 truncate">{t('homeWidgets.remove')}</span>
          </Dropdown.Item>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

/**
 * The corner that resizes a widget: drag it to the cell its corner should
 * reach, or use the arrow keys; Escape puts a drag back.
 */
function ResizeHandle(props: {
  widget: HomeWidget;
  cell: () => HTMLElement | undefined;
  grid: () => HTMLElement | undefined;
  /** The widget's height as it shows now. */
  height: () => number;
  setDraft: (size: WidgetSize | undefined) => void;
  draft: () => WidgetSize | undefined;
  onBusy: (busy: boolean) => void;
  actions: WidgetActions;
}) {
  let resizing:
    | {
        origin: { left: number; top: number };
        gridLeft: number;
        gridWidth: number;
      }
    | undefined;

  const finish = (commit: boolean) => {
    if (!resizing) return;
    resizing = undefined;
    props.onBusy(false);
    const size = props.draft();
    if (!commit || !size || sameSize(size, storedSize(props.widget))) {
      props.setDraft(undefined);
      return;
    }
    // The draft holds the new size until the save settles, so the widget
    // never shows its old size in between.
    props.actions.resize(props.widget, size, () => props.setDraft(undefined));
  };

  return (
    <Button
      appearance="bare"
      variant="ghost"
      size="icon-xs"
      class={cn(
        'absolute right-0.5 bottom-0.5 z-1 cursor-nwse-resize touch-none',
        'opacity-0 transition-opacity group-hover/widget:opacity-100 focus-visible:opacity-100',
        props.draft() && 'opacity-100'
      )}
      aria-label={t('homeWidgets.resize', { name: props.widget.name })}
      tooltip={{ content: t('homeWidgets.resizeHint') }}
      data-home-widget-resize={props.widget.itemId}
      onPointerDown={(event: PointerEvent & { currentTarget: HTMLElement }) => {
        const cell = props.cell();
        const grid = props.grid();
        if (event.button !== 0 || !cell || !grid) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        event.currentTarget.focus();
        const cellRect = cell.getBoundingClientRect();
        const gridRect = grid.getBoundingClientRect();
        resizing = {
          origin: { left: cellRect.left, top: cellRect.top },
          gridLeft: gridRect.left,
          gridWidth: gridRect.width,
        };
        props.onBusy(true);
        props.setDraft(startingSize(storedSize(props.widget), props.height()));
      }}
      onPointerMove={(event: PointerEvent) => {
        if (!resizing) return;
        props.setDraft(
          resizeTo({
            ...resizing,
            pointer: { x: event.clientX, y: event.clientY },
          })
        );
      }}
      onPointerUp={() => finish(true)}
      onPointerCancel={() => finish(false)}
      onLostPointerCapture={() => finish(true)}
      onKeyDown={(event: KeyboardEvent) => {
        if (resizing) {
          if (event.key !== 'Escape') return;
          event.preventDefault();
          event.stopPropagation();
          finish(false);
          return;
        }
        const next = resizeByKey(
          startingSize(storedSize(props.widget), props.height()),
          event.key
        );
        if (!next) return;
        event.preventDefault();
        if (!sameSize(next, storedSize(props.widget)))
          props.actions.resize(props.widget, next);
      }}
    >
      <svg
        viewBox="0 0 16 16"
        class="size-4 text-ink-extra-muted"
        aria-hidden="true"
      >
        <path
          d="M13 7 7 13M13 11l-2 2"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
          fill="none"
        />
      </svg>
    </Button>
  );
}

/** One widget: its header (the drag handle) over its item, or its failure line. */
function DesktopHomeWidget(props: {
  widget: HomeWidget;
  first: boolean;
  last: boolean;
  /** The size it shows at, a resize's draft included. */
  size: WidgetSize | undefined;
  handle: (element: HTMLElement) => void;
  onHandleDown: (event: MouseEvent) => void;
  resizeHandle: () => ReturnType<typeof ResizeHandle>;
  actions: WidgetActions;
}) {
  const userId = useUserId();
  const load = createWidgetLoad(WIDGET_READY_TIMEOUT_MS);
  const mine = () => props.widget.ownerId === userId();
  // Someone else's artifact runs as the person; their own copy doesn't change
  // under them.
  const offersRemix = () =>
    !mine() &&
    props.widget.itemType === 'document' &&
    props.widget.fileType === 'artifact';
  const bodyHeight = () =>
    props.size
      ? sizedHeight(props.size.rows) - HEADER_PX
      : DESKTOP_WIDGET_MAX_HEIGHT;

  return (
    <Switch>
      <Match when={load.state() === 'failed'}>
        <p
          role="status"
          class="flex min-w-0 items-center gap-1 text-sm text-ink-muted"
        >
          <span class="min-w-0 truncate">
            {t('homeWidgets.failed', { name: props.widget.name })}
          </span>
          <span aria-hidden="true">·</span>
          <Button
            variant="ghost"
            size="sm"
            class="shrink-0"
            onClick={() => props.actions.remove(props.widget.itemId)}
          >
            {t('homeWidgets.remove')}
          </Button>
        </p>
      </Match>
      <Match when={true}>
        <section
          class={cn('flex min-w-0 flex-col gap-1.5', props.size && 'h-full')}
          aria-label={props.widget.name}
          data-home-widget={props.widget.itemId}
        >
          <header
            ref={props.handle}
            class="flex h-7 min-w-0 shrink-0 cursor-grab items-center gap-1.5 text-sm active:cursor-grabbing"
            onMouseDown={props.onHandleDown}
          >
            <DotsSixVertical
              class="-ml-1 size-4 shrink-0 text-ink-extra-muted opacity-0 transition-opacity group-hover/widget:opacity-100"
              aria-hidden="true"
            />
            <span class="min-w-0 shrink truncate font-medium text-ink">
              {props.widget.name}
            </span>
            <Show when={!mine()}>
              <span class="min-w-0 shrink truncate text-ink-extra-muted">
                {t('homeWidgets.owner', {
                  name: idToDisplayName(props.widget.ownerId),
                })}
              </span>
            </Show>
            <Show when={offersRemix()}>
              <Button
                variant="ghost"
                size="sm"
                class="shrink-0 text-ink-muted"
                disabled={props.actions.remixing()}
                onClick={() => props.actions.remix(props.widget)}
              >
                {props.actions.remixing()
                  ? t('artifacts.galleryRemixing')
                  : t('homeWidgets.remixHint')}
              </Button>
            </Show>
            <span class="flex-1" />
            <Button
              variant="ghost"
              size="icon-sm"
              class="shrink-0 text-ink-muted"
              aria-label={t('homeWidgets.openNamed', {
                name: props.widget.name,
              })}
              tooltip={{ content: t('homeWidgets.open') }}
              onClick={(event: MouseEvent) =>
                props.actions.open(props.widget, event.shiftKey)
              }
            >
              <ArrowsOutSimple class="size-4" />
            </Button>
            <WidgetMenu
              widget={props.widget}
              first={props.first}
              last={props.last}
              actions={props.actions}
            />
          </header>
          <Card
            variant="raised"
            class={cn(
              'relative overflow-hidden',
              props.size && 'min-h-0 flex-1'
            )}
          >
            <TraceFlow
              name="home.widget"
              attributes={{
                'home_widget.item_type': props.widget.itemType,
                'home_widget.item_id': props.widget.itemId,
              }}
            >
              <WidgetBody
                widget={props.widget}
                maxHeight={bodyHeight()}
                interactive
                onLoadState={load.report}
              />
            </TraceFlow>
            {props.resizeHandle()}
          </Card>
        </section>
      </Match>
    </Switch>
  );
}

/**
 * A widget's place on the grid: it spans the columns and rows of its size,
 * or half the grid at its content's height. Its header drags it; the whole
 * cell is where others land.
 */
function GridCell(props: {
  widget: HomeWidget;
  first: boolean;
  last: boolean;
  grid: () => HTMLElement | undefined;
  canDrag: () => boolean;
  onDragStart: (event: MouseEvent) => void;
  onBusy: (busy: boolean) => void;
  actions: WidgetActions;
}) {
  const draggable = createDraggable(props.widget.itemId);
  const droppable = createDroppable(props.widget.itemId);
  const [cell, setCell] = createSignal<HTMLElement>();
  const [content, setContent] = createSignal<HTMLElement>();
  const [draft, setDraft] = createSignal<WidgetSize>();
  const measured = createElementSize(content);
  const size = () => draft() ?? storedSize(props.widget);
  const height = () => measured.height ?? 0;

  return (
    <div
      ref={(element) => {
        setCell(element);
        droppable.ref(element);
      }}
      class={cn(
        'group/widget relative min-w-0',
        draggable.isActiveDraggable && 'opacity-40',
        draft() && 'z-1'
      )}
      style={{
        'grid-column': `span ${widgetColumns(size())}`,
        'grid-row': `span ${slotUnits(size(), height())}`,
      }}
      data-home-widget-cell={props.widget.itemId}
    >
      <div
        ref={setContent}
        class="min-w-0"
        style={size() ? { height: `${sizedHeight(size()?.rows ?? 0)}px` } : {}}
      >
        <HomeSectionBoundary title="widget" fallback={null}>
          <DesktopHomeWidget
            widget={props.widget}
            first={props.first}
            last={props.last}
            size={size()}
            handle={draggable.ref}
            onHandleDown={(event) => {
              if (
                !props.canDrag() ||
                event.button !== 0 ||
                (event.target instanceof Element &&
                  event.target.closest(NOT_A_HANDLE))
              )
                return;
              props.onDragStart(event);
              draggable.dragActivators.onmousedown?.(event);
            }}
            resizeHandle={() => (
              <ResizeHandle
                widget={props.widget}
                cell={cell}
                grid={props.grid}
                height={height}
                draft={draft}
                setDraft={setDraft}
                onBusy={props.onBusy}
                actions={props.actions}
              />
            )}
            actions={props.actions}
          />
        </HomeSectionBoundary>
      </div>
    </div>
  );
}

function WidgetList() {
  const widgets = useHomeWidgets(() => true);
  const remove = useRemoveHomeWidget();
  const reorder = useReorderHomeWidgets();
  const resize = useResizeHomeWidget();
  const addToHome = useAddToHome();
  const addArtifact = useAddArtifactToHome();
  const openWidget = useOpenWidget();
  usePending('home.widgets.list', () => widgets.isPending);

  const list = () => (queryReadyGate(widgets) ? widgets.data : []);
  const order = () => list().map((widget) => widget.itemId);
  // Warms the name cache the owners' display names read.
  useUserNames({ userIds: () => list().map((widget) => widget.ownerId) });

  const [section, setSection] = createSignal<HTMLElement>();
  const [grid, setGrid] = createSignal<HTMLElement>();
  const gridSize = createElementSize(grid);
  // The pane that scrolls Home, and the composer column the widgets sit in:
  // the grid takes the pane's room, centred on the column.
  const pane = () =>
    getScrollParentElement(section()?.parentElement ?? null) ?? undefined;
  const column = () => section()?.parentElement ?? undefined;
  const paneSize = createElementSize(pane);
  const columnSize = createElementSize(column);
  const breakout = () => {
    const paneElement = pane();
    const columnElement = column();
    // Read the sizes so a resize of either lays the grid out again.
    if (!paneElement || !columnElement || !paneSize.width || !columnSize.width)
      return undefined;
    const style = getComputedStyle(paneElement);
    const room =
      paneElement.clientWidth -
      Number.parseFloat(style.paddingLeft) -
      Number.parseFloat(style.paddingRight);
    return gridBreakout(columnElement.clientWidth, Math.floor(room));
  };
  const [resizing, setResizing] = createSignal(false);
  // While a widget is dragged or resized, its live pages take no pointer, so
  // a frame under the pointer can't swallow the drag's moves.
  const [busy, setBusy] = createSignal(false);

  const reorderOnce = (next: string[], via: 'drag' | 'menu') => {
    const interaction = beginInteraction('home.widget.reorder', {
      attributes: { 'home_widget.reorder_via': via },
    });
    reorder.mutate(next, { onSettled: () => interaction.end() });
  };

  const actions: WidgetActions = {
    open: (widget, shiftKey) => {
      const interaction = beginInteraction('home.widget.open', {
        attributes: {
          'home_widget.item_type': widget.itemType,
          'home_widget.item_id': widget.itemId,
        },
      });
      try {
        openWidget(widget, { newSplit: shiftKey });
      } finally {
        interaction.end();
      }
    },
    move: (itemId, delta) => {
      const next = moveWidget(order(), itemId, delta);
      if (next) reorderOnce(next, 'menu');
    },
    remove: (itemId) => remove.mutate(itemId),
    resize: (widget, size, done) => {
      const interaction = beginInteraction('home.widget.resize', {
        attributes: {
          'home_widget.item_type': widget.itemType,
          'home_widget.item_id': widget.itemId,
          'home_widget.columns': size?.columns ?? 0,
          'home_widget.rows': size?.rows ?? 0,
        },
      });
      resize.mutate(
        { widget, size, parent: interaction.span },
        {
          onSettled: () => {
            interaction.end();
            done?.();
          },
        }
      );
    },
    remix: (widget) =>
      addArtifact.add(widget.itemId, {
        source: 'home',
        remixFirst: true,
        scene: widget.settings.scene ?? undefined,
        props: widgetProps(widget.settings.props),
        replaces: widget.itemId,
      }),
    remixing: addArtifact.pending,
  };

  const drag = createReorder<GridDrop>({
    order,
    getViewport: grid,
    enabled: () => list().length > 1,
    previewMarker: PREVIEW_MARKER,
    locate: ({ pointer, viewport, items, draggedId }) => {
      const landing = gridLanding({ pointer, items, draggedId });
      if (!landing) return undefined;
      const box = viewport.getBoundingClientRect();
      return {
        targetId: landing.targetId,
        edge: landing.edge,
        left: landing.line.x - box.left,
        top: landing.line.top - box.top,
        height: landing.line.bottom - landing.line.top,
      };
    },
    onDrop: (id: string, targetId: string, edge: InsertionEdge) =>
      reorderOnce(placeWidget(order(), id, targetId, edge), 'drag'),
  });

  const startDrag = (event: MouseEvent) => {
    setBusy(true);
    document.addEventListener('mouseup', () => setBusy(false), { once: true });
    drag.start(event);
  };

  return (
    <section
      ref={setSection}
      aria-label={t('homeWidgets.title')}
      class="flex min-w-0 flex-col gap-2"
      style={
        breakout()
          ? {
              width: `${breakout()?.width}px`,
              'margin-left': `${breakout()?.offset}px`,
            }
          : {}
      }
      data-home-widgets=""
    >
      <DragDropProvider
        collisionDetector={drag.collisionDetector}
        onDragStart={drag.onDragStart}
        onDragEnd={drag.onDragEnd}
      >
        <DragSessionSensors
          getViewport={() =>
            getScrollParentElement(grid() ?? null) ?? undefined
          }
          axis="both"
          activationDistance={4}
          onCancel={drag.cancel}
        />
        <div
          ref={setGrid}
          class={cn(
            'relative grid min-w-0',
            busy() && '[&_iframe]:pointer-events-none select-none'
          )}
          style={{
            'grid-template-columns': `repeat(${GRID_COLUMNS}, minmax(0, 1fr))`,
            'grid-auto-rows': `${GRID_UNIT_PX}px`,
            'column-gap': `${GRID_GAP_PX}px`,
          }}
          data-home-widget-grid=""
        >
          {/* While a widget moves or resizes, the cells it can take show behind it. */}
          <Show when={drag.preview() || resizing()}>
            <div
              aria-hidden="true"
              class="pointer-events-none absolute inset-x-0 top-0 grid"
              style={{
                'grid-template-columns': `repeat(${GRID_COLUMNS}, minmax(0, 1fr))`,
                'grid-auto-rows': `${GRID_ROW_PX - GRID_GAP_PX}px`,
                gap: `${GRID_GAP_PX}px`,
              }}
              data-home-widget-cells=""
            >
              <Index
                each={Array.from({
                  length: backdropRows(gridSize.height ?? 0) * GRID_COLUMNS,
                })}
              >
                {() => (
                  <div class="rounded-lg border border-dashed border-ink-muted/40 bg-ink/3" />
                )}
              </Index>
            </div>
          </Show>
          <For each={list()}>
            {(widget, index) => (
              <GridCell
                widget={widget}
                first={index() === 0}
                last={index() === list().length - 1}
                grid={grid}
                canDrag={() => list().length > 1 && !reorder.isPending}
                onDragStart={startDrag}
                onBusy={(busy) => {
                  setResizing(busy);
                  setBusy(busy);
                }}
                actions={actions}
              />
            )}
          </For>
          <Show when={drag.drop()}>
            {(drop) => (
              <div
                aria-hidden="true"
                data-drop-target={drop().targetId}
                data-drop-edge={drop().edge}
                class="pointer-events-none absolute z-2 w-0.5 -translate-x-1/2 rounded-full bg-accent"
                style={{
                  left: `${drop().left}px`,
                  top: `${drop().top}px`,
                  height: `${drop().height}px`,
                }}
              />
            )}
          </Show>
        </div>
        <DragOverlay
          class="pointer-events-none select-none rounded-md bg-panel px-2 shadow-md"
          style={{ 'z-index': 1000 }}
        >
          {drag.preview()}
        </DragOverlay>
      </DragDropProvider>
      <div>
        <Button
          variant="ghost"
          size="sm"
          class="text-ink-muted"
          disabled={addToHome.pending()}
          onClick={addToHome.pickAndAdd}
        >
          <Plus class="size-4" />
          {t('homeWidgets.addWidget')}
        </Button>
      </div>
    </section>
  );
}

/**
 * Desktop Home's widgets. Nothing is asked or mounted until Home has painted
 * and the browser is idle; a native app shows none.
 */
export function HomeWidgets() {
  const available = useHomeWidgetsAvailable();
  const started = createIdleStart();
  return (
    <Show when={available() && started()}>
      <TraceFlow name="home.widgets">
        <WidgetList />
      </TraceFlow>
    </Show>
  );
}
