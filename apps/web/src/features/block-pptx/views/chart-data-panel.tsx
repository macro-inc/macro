/**
 * Edit Data for a chart, as PowerPoint does it: the chart's workbook in a
 * spreadsheet grid docked under the slide, the cells the chart reads
 * outlined, and the chart redrawing as cells change. Loaded on demand (with
 * the spreadsheet grid and its calculation engine) when the panel opens.
 */

import type { ChartDataRanges } from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import X from '@icon/system/regular/x.svg';
import { literalNumber } from '@macro-inc/spreadsheet/number-display';
import { importSpreadsheetSheets } from '@macro-inc/spreadsheet/workbook-document';
import { Button } from '@ui/components/Button';
import {
  batch,
  createMemo,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import type { CellAction } from '../../block-spreadsheet/components/SpreadsheetCellMenu';
import { SpreadsheetGrid } from '../../block-spreadsheet/components/SpreadsheetGrid';
import type { HeaderAction } from '../../block-spreadsheet/components/SpreadsheetHeaderMenu';
import { SpreadsheetSkeleton } from '../../block-spreadsheet/components/SpreadsheetSkeleton';
import { selectionBounds } from '../../block-spreadsheet/core/grid-selection';
import { createCalculation } from '../../block-spreadsheet/primitives/create-calculation';
import { createGridController } from '../../block-spreadsheet/primitives/create-grid-controller';
import { createLocalSpreadsheetSource } from '../../block-spreadsheet/primitives/create-local-spreadsheet-source';
import { createSheetActions } from '../../block-spreadsheet/primitives/create-sheet-actions';
import { createSpreadsheetStore } from '../../block-spreadsheet/primitives/create-spreadsheet-store';
import type {
  ChartSheetSnapshot,
  ChartSheetSource,
} from '../context/chart-sheet-source';
import {
  type ChartRangeRole,
  chartRangeRoles,
  type SheetCell,
} from '../core/chart-sheet';
import { createChartSheetSync } from '../primitives/create-chart-sheet-sync';

/** Cell menu actions that don't apply to a chart's data. */
const HIDDEN_CELL_ACTIONS: readonly CellAction[] = ['dropdown', 'table'];
/** Row and column menu actions the panel has no dialog for, or that would
 * reorder the chart's header row with its data. */
const HIDDEN_HEADER_ACTIONS: readonly HeaderAction[] = [
  'resize',
  'sort-asc',
  'sort-desc',
];

const ROLE_LABELS: Record<ChartRangeRole, string> = {
  name: 'Series names',
  categories: 'Categories',
  x: 'X values',
  values: 'Values',
  sizes: 'Bubble sizes',
};

/** The panel's first height, in pixels. */
const DEFAULT_HEIGHT = 288;
/** The panel's smallest height: its header and a few rows. */
const MIN_HEIGHT = 128;

const ROLE_COLORS: Record<ChartRangeRole, string> = {
  categories: 'var(--color-purple)',
  name: 'var(--color-red)',
  values: 'var(--color-blue)',
  x: 'var(--color-orange)',
  sizes: 'var(--color-green)',
};

export interface ChartDataPanelProps {
  /** The chart's name, for the panel's title. */
  title: string;
  /** The kinds of ranges the chart reads, for the colour key. */
  roles: readonly ChartRangeRole[];
  source: ChartSheetSource;
  readonly: boolean;
  onClose: () => void;
}

type LoadState =
  | { kind: 'loading' }
  | { kind: 'ready'; snapshot: ChartSheetSnapshot }
  | { kind: 'failed'; reason: string };

export default function ChartDataPanel(props: ChartDataPanelProps) {
  const [state, setState] = createSignal<LoadState>({ kind: 'loading' });
  const controller = new AbortController();
  onCleanup(() => {
    controller.abort();
    props.source.finish();
  });
  const load = async () => {
    setState({ kind: 'loading' });
    try {
      const snapshot = await props.source.load(controller.signal);
      setState({ kind: 'ready', snapshot });
    } catch (reason) {
      if (controller.signal.aborted) return;
      setState({
        kind: 'failed',
        reason:
          reason instanceof Error
            ? reason.message
            : "This chart's data could not be opened.",
      });
    }
  };
  onMount(() => fireAndForget(load(), 'pptx-chart-data'));

  // The panel's height, dragged from its top edge; CSS keeps the slide at
  // least half the editor.
  const [height, setHeight] = createSignal(DEFAULT_HEIGHT);
  const resize = (e: PointerEvent) => {
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    const startY = e.clientY;
    const startHeight =
      handle.parentElement?.getBoundingClientRect().height ?? height();
    handle.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) =>
      setHeight(Math.max(MIN_HEIGHT, startHeight + startY - m.clientY));
    const end = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', end);
      handle.removeEventListener('pointercancel', end);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', end);
    handle.addEventListener('pointercancel', end);
  };

  return (
    <section
      class="relative flex max-h-[50%] min-h-32 shrink-0 flex-col border-edge-muted border-t bg-panel"
      style={{ height: `${height()}px` }}
      aria-label="Chart data"
      data-testid="pptx-chart-data"
      // The deck's shortcuts (Delete, arrows, Ctrl+Z) belong to the grid here.
      data-owns-keyboard
    >
      <div
        class="absolute inset-x-0 -top-1 z-10 h-2 cursor-row-resize touch-none"
        aria-hidden="true"
        onPointerDown={resize}
      />
      <header class="flex h-9 shrink-0 items-center gap-2 border-edge-muted border-b px-3">
        <h2 class="min-w-0 flex-1 truncate font-medium text-ink text-xs">
          Chart data
          <span class="ml-2 font-normal text-ink-muted">{props.title}</span>
        </h2>
        <span class="ml-auto flex items-center gap-3 text-ink-muted text-xs max-sm:hidden">
          <For each={props.roles}>
            {(role) => (
              <RangeKey color={ROLE_COLORS[role]} label={ROLE_LABELS[role]} />
            )}
          </For>
        </span>
        <Button
          aria-label="Close chart data"
          tooltip="Close"
          size="icon-sm"
          variant="ghost"
          data-testid="pptx-chart-data-close"
          onClick={props.onClose}
        >
          <X class="pointer-events-none size-3.5 shrink-0 touch:size-6" />
        </Button>
      </header>
      {match(state())
        .with({ kind: 'loading' }, () => (
          <SpreadsheetSkeleton label="Opening chart data" />
        ))
        .with({ kind: 'failed' }, (failed) => (
          <div
            class="flex flex-1 flex-col items-center justify-center gap-2 text-ink-muted text-xs"
            role="status"
          >
            {failed.reason}
            <Button
              size="sm"
              variant="secondary"
              onClick={() => fireAndForget(load(), 'pptx-chart-data')}
            >
              Try again
            </Button>
          </div>
        ))
        .with({ kind: 'ready' }, (ready) => (
          <ChartSheetGrid
            snapshot={ready.snapshot}
            source={props.source}
            readonly={props.readonly}
          />
        ))
        .exhaustive()}
    </section>
  );
}

function RangeKey(props: { color: string; label: string }) {
  return (
    <span class="flex items-center gap-1">
      <span
        class="size-2.5 rounded-xs border-2"
        style={{ 'border-color': props.color }}
      />
      {props.label}
    </span>
  );
}

/** The data sheet's cells as the snapshot holds them, by their sources:
 * read from the snapshot, not the store, which may not hold them yet. */
function openedCells(snapshot: ChartSheetSnapshot): Record<string, SheetCell> {
  const sheet = snapshot.workbook.sheets.find(
    (s) => s.name.toLowerCase() === snapshot.sheet.toLowerCase()
  );
  const out: Record<string, SheetCell> = {};
  for (const [address, cell] of Object.entries(sheet?.cells ?? {})) {
    if (!cell.value) continue;
    out[address] = { source: cell.value, number: literalNumber(cell) };
  }
  return out;
}

function ChartSheetGrid(props: {
  snapshot: ChartSheetSnapshot;
  source: ChartSheetSource;
  readonly: boolean;
}) {
  const sheetSource = createLocalSpreadsheetSource();
  // The workbook goes in before the store reads it, so opening it is no
  // undo step.
  const doc = sheetSource.doc();
  if (doc)
    importSpreadsheetSheets(
      doc,
      props.snapshot.workbook.sheets,
      true,
      props.snapshot.workbook.images
    );
  const store = createSpreadsheetStore({
    source: sheetSource,
    canEdit: () => !props.readonly,
  });
  const dataSheet = store
    .sheets()
    .find((s) => s.name.toLowerCase() === props.snapshot.sheet.toLowerCase());
  if (dataSheet) store.setActiveSheet(dataSheet.id);
  const [structureBusy, setStructureBusy] = createSignal(false);
  const editable = () => store.canEdit() && !structureBusy();
  // The chart's ranges by the data sheet's cells, around each row or column
  // change: undoing or redoing one brings its cells back, and these ranges
  // with them.
  const rangesByCells = new Map<string, ChartDataRanges>();
  // The ranges before each row or column change, by the cells before it:
  // undoing back to those cells undoes the change itself.
  const beforeStructure = new Map<string, ChartDataRanges>();
  // The cells' sources, in address order: what a history step restores.
  const cellsKey = () =>
    JSON.stringify(
      Object.entries(store.cells())
        .filter(([, cell]) => cell.value)
        .map(([address, cell]) => [address, cell.value])
        .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    );
  const afterHistory = () => {
    const restored = rangesByCells.get(cellsKey());
    if (restored) sync.restore(restored);
  };
  // Undoing a row or column change goes through the presentation's history:
  // a series the change removed comes back as it was (its plot and
  // formatting), which the cells alone can't restore. The grid then opens
  // again on what the chart holds.
  const undo = () =>
    batch(() => {
      store.undo();
      const before = beforeStructure.get(cellsKey());
      if (!before) {
        afterHistory();
        return;
      }
      sync.halt();
      fireAndForget(
        props.source.undoStructure(before, sync.commitsSinceStructure() + 1),
        'pptx-chart-data'
      );
    });
  const redo = async () => {
    if (await props.source.redoStructure()) return;
    batch(() => {
      store.redo();
      afterHistory();
    });
  };
  const calculation = createCalculation(store.cells, store.rowCount, {
    workbook: store.workbook,
    activeSheetId: store.activeSheetId,
    incremental: store,
  });
  const grid = createGridController({
    ...store,
    undo,
    redo: () => fireAndForget(redo(), 'pptx-chart-data'),
    canEdit: editable,
    sheetId: store.activeSheetId,
    copyCells: calculation.copy,
    hiddenRows: () => store.activeSheet().metadata?.hiddenRows ?? [],
    hiddenColumns: () => store.activeSheet().metadata?.hiddenColumns ?? [],
  });
  const values = calculation.values;
  const actions = createSheetActions(
    {
      cells: store.cells,
      values,
      rowCount: store.rowCount,
      columnCount: store.columnCount,
      revision: store.revision,
      canEdit: editable,
      busy: () => calculation.busy() || !!calculation.error(),
      setCells: store.setCells,
      appendRows: store.appendRows,
      copyCells: calculation.copy,
      readClipboard: () => navigator.clipboard.readText(),
      writeClipboard: (text) => navigator.clipboard.writeText(text),
    },
    grid
  );

  // The data sheet's cells with their results, for the chart.
  const sheetCells = createMemo(() => {
    store.revision();
    const cells = store.cells();
    const results = values();
    const out: Record<string, SheetCell> = {};
    for (const [address, cell] of Object.entries(cells)) {
      if (!cell.value) continue;
      const result = results[address];
      out[address] = {
        source: cell.value,
        display: result?.display,
        number: result?.number ?? literalNumber(cell),
        error: result?.error,
      };
    }
    return out;
  });
  const sync = createChartSheetSync({
    cells: sheetCells,
    // The workbook as the chart's data was read, before any calculation.
    opened: openedCells(props.snapshot),
    settled: () =>
      !calculation.busy() &&
      store.activeSheetId() in calculation.workbookValues(),
    ranges: props.snapshot.ranges,
    commit: props.source.commit,
    isolate: props.source.finish,
  });
  const highlights = () =>
    chartRangeRoles(sync.ranges()).map(({ bounds, role }) => ({
      bounds,
      color: ROLE_COLORS[role],
    }));

  let gridElement: HTMLDivElement | undefined;
  const focusGrid = () => gridElement?.focus({ preventScroll: true });

  async function headerAction(axis: 'row' | 'column', action: HeaderAction) {
    grid.commit();
    actions.clearNotice();
    const area = selectionBounds(grid.selection());
    const start = axis === 'row' ? area.top : area.left;
    const end = axis === 'row' ? area.bottom : area.right;
    await match(action)
      .with('copy', () => actions.copy())
      .with('cut', () => actions.copy(true))
      .with('paste', () => actions.paste())
      .with('paste-values', () => actions.paste(true))
      .with('clear-values', () => grid.clear())
      .with('insert-before', 'insert-after', 'delete', async (kind) => {
        if (!editable()) return;
        const change = {
          axis,
          index: kind === 'insert-after' ? end + 1 : start,
          count: end - start + 1,
          kind: kind === 'delete' ? ('delete' as const) : ('insert' as const),
        };
        const next = sync.shifted(change);
        if (!next) {
          actions.setNotice('A chart needs at least one series.');
          return;
        }
        // A clone keeps the pre-change cells; the live ones change in place.
        const before = structuredClone(store.workbook());
        const beforeRevision = store.revision();
        setStructureBusy(true);
        try {
          const after = await calculation.changeAxis(before, {
            sheetId: store.activeSheetId(),
            ...change,
          });
          const ranges = sync.ranges();
          const key = cellsKey();
          batch(() => {
            store.applyStructure(before, after, beforeRevision);
            sync.moveTo(next, change);
          });
          rangesByCells.set(key, ranges);
          rangesByCells.set(cellsKey(), next);
          beforeStructure.set(key, ranges);
        } finally {
          setStructureBusy(false);
        }
      })
      .with('hide', 'unhide', (kind) => {
        const sheet = store.activeSheet();
        const key = axis === 'row' ? 'hiddenRows' : 'hiddenColumns';
        const span = Array.from(
          { length: end - start + 1 },
          (_, i) => start + i
        );
        const hidden =
          kind === 'unhide'
            ? []
            : [...new Set([...(sheet.metadata?.[key] ?? []), ...span])];
        store.setMetadata({ ...sheet.metadata, [key]: hidden });
      })
      .with('autofit', () => {
        const sheet = store.activeSheet();
        const heights = { ...sheet.metadata?.rowHeights };
        for (let row = start; row <= end; row++) delete heights[row];
        store.setMetadata({ ...sheet.metadata, rowHeights: heights });
      })
      // Hidden from the menu (HIDDEN_HEADER_ACTIONS).
      .with('resize', 'sort-asc', 'sort-desc', () => undefined)
      .exhaustive();
    focusGrid();
  }

  return (
    <div class="flex min-h-0 flex-1 flex-col">
      <div class="relative min-h-0 flex-1">
        <SpreadsheetGrid
          sheetId={store.activeSheetId()}
          complete={calculation.complete}
          cells={store.cells()}
          rowCount={store.rowCount()}
          columnCount={store.columnCount()}
          defaultFont={store.activeSheet().metadata?.defaultFont}
          columnWidths={store.layout().columnWidths}
          rowHeights={store.activeSheet().metadata?.rowHeights}
          hiddenRows={store.activeSheet().metadata?.hiddenRows}
          hiddenColumns={store.activeSheet().metadata?.hiddenColumns}
          canChangeStructure={store.canChangeStructure()}
          // Validation rules and tables aren't part of a chart's data.
          hiddenCellActions={HIDDEN_CELL_ACTIONS}
          hiddenHeaderActions={HIDDEN_HEADER_ACTIONS}
          onCellAction={(action) =>
            match(action)
              .with('cut', () =>
                fireAndForget(actions.copy(true), 'pptx-chart-data')
              )
              .with('copy', () =>
                fireAndForget(actions.copy(), 'pptx-chart-data')
              )
              .with('paste', () =>
                fireAndForget(actions.paste(), 'pptx-chart-data')
              )
              .with('paste-values', () =>
                fireAndForget(actions.paste(true), 'pptx-chart-data')
              )
              .with('clear-values', () => grid.clear())
              .with('clear-formatting', () => actions.clearFormatting())
              .with('fill-down', () => grid.fillDirection('down'))
              .with('fill-right', () => grid.fillDirection('right'))
              .with('insert-checkbox', () => grid.insertCheckboxes())
              .with('remove-checkbox', () => grid.format({ checkbox: false }))
              .with('dropdown', 'table', () => undefined)
              .exhaustive()
          }
          onHeaderAction={(axis, action) =>
            fireAndForget(headerAction(axis, action), 'pptx-chart-data')
          }
          onResizeColumn={store.resizeColumn}
          onFill={grid.fill}
          onCopyMetadata={grid.copyMetadata}
          values={values()}
          pendingFormulas={
            calculation.busy() &&
            !(store.activeSheetId() in calculation.workbookValues())
          }
          remoteCursors={[]}
          selection={grid.selection()}
          editing={grid.editing() === 'cell' && grid.isEditingActiveSheet()}
          formulaEditing={
            !!grid.editing() &&
            (grid.editing() === 'formula' || !grid.isEditingActiveSheet())
          }
          editorSelection={grid.editorSelection()}
          referenceSelection={grid.referenceSelection()}
          referenceHighlights={
            grid.editing() ? grid.referenceHighlights() : highlights()
          }
          draftReferences={grid.draftReferences()}
          pickingReference={grid.pickingReference()}
          onTextSelection={grid.setTextSelection}
          onReferenceStart={grid.beginReference}
          onReferenceMove={grid.updateReference}
          onReferenceEnd={grid.endReference}
          draft={grid.draft()}
          readonly={!editable()}
          onSelect={(position, extend) => {
            actions.clearNotice();
            grid.select(position, extend);
          }}
          onSelectRange={grid.selectRange}
          onEdit={() => {
            if (editable()) grid.beginEdit('cell');
          }}
          onDraft={grid.setDraft}
          onCommit={grid.commit}
          onCancel={grid.cancel}
          onMove={grid.move}
          onKeyDown={grid.keyDown}
          onCopy={actions.copyText}
          onPaste={actions.pasteText}
          onClear={grid.clear}
          onGridReady={(element) => {
            gridElement = element;
            focusGrid();
          }}
        />
      </div>
      <Show when={sync.error() || actions.notice()}>
        {(message) => (
          <div class="flex shrink-0 items-center gap-2 border-edge-muted border-t px-3 py-1">
            <p
              class="text-failure text-xs"
              role="alert"
              data-testid="pptx-chart-data-error"
            >
              {message()}
            </p>
            <Show when={sync.error() && !sync.saving()}>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => sync.retry()}
                data-testid="pptx-chart-data-retry"
              >
                Try again
              </Button>
            </Show>
          </div>
        )}
      </Show>
    </div>
  );
}
