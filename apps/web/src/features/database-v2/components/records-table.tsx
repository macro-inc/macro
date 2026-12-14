import PushPinIcon from '@icon/system/regular/push-pin.svg';
import { createElementSize } from '@solid-primitives/resize-observer';
import { TruncatedText } from '@ui';
import { cn } from '@ui/utils/classname';
import { createSignal, For, type JSX, Show } from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import type { DatabaseRow } from '../../database/core/table';
import { PropertyIcon } from '../../database-shared/property-icon';
import {
  pinnedOffset,
  ROW_NUMBER_WIDTH,
  type TableColumn,
  type TableColumns,
} from '../primitives/table-layout';

/** The header row's height, in px: rows start below it. */
const HEADER_HEIGHT = 40;
/** The footer row's height, in px. */
const FOOTER_HEIGHT = 40;
/** Ask for the next page this many rows before the last one shows. */
const PREFETCH_ROWS = 250;

export type RecordsTableProps = {
  columns: TableColumns;
  rows: readonly DatabaseRow[];
  /** Each row's minimum height, in px. */
  rowHeight: number;
  /** Shade every other row; without stripes, lines divide the columns. */
  stripes: boolean;
  renderCell: (row: DatabaseRow, column: TableColumn) => JSX.Element;
  /** Called as the last loaded rows come near. */
  onNearEnd?: () => void;
  /** Drawn after the last row, filling the space above the footer; `space` is the px the rows leave free. */
  renderEnd?: (space: () => number) => JSX.Element;
  /** The footer's first cell, under the row numbers and the first column. */
  summary?: JSX.Element;
  /** The footer's cell under each later column; the table has a footer when given. */
  renderSummaryCell?: (column: TableColumn) => JSX.Element;
};

/** A view's records as a read-only, contained table with pinned columns. */
export function RecordsTable(props: RecordsTableProps) {
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [scrolledAcross, setScrolledAcross] = createSignal(false);
  const viewport = createElementSize(scroller);
  const space = () =>
    Math.max(
      0,
      (viewport.height ?? 0) -
        HEADER_HEIGHT -
        (props.renderSummaryCell ? FOOTER_HEIGHT : 0) -
        props.rows.length * props.rowHeight
    );
  let handle: VirtualizerHandle | undefined;
  const tracks = () =>
    [
      ROW_NUMBER_WIDTH,
      ...props.columns.shown.map((column) => column.track),
    ].join(' ');
  const nearEnd = (offset: number) => {
    if (!handle) return;
    const last = handle.findItemIndex(offset + handle.viewportSize);
    if (last >= props.rows.length - PREFETCH_ROWS) props.onNearEnd?.();
  };
  const pinned = (index: number) => index < props.columns.pinned;
  const striped = (rowIndex: number) => props.stripes && rowIndex % 2 === 1;
  // Sticky parts repaint their row's background, opaque, over what scrolls under them.
  const rowBackground = (rowIndex: number) =>
    cn('bg-panel', striped(rowIndex) && 'bg-linear-to-r from-ink/3 to-ink/3');
  const pinnedClass = (index: number, rowIndex: number) =>
    cn(
      pinned(index) && ['dbv2-cell-pinned sticky z-1', rowBackground(rowIndex)],
      index === props.columns.pinned - 1 &&
        scrolledAcross() &&
        'shadow-[6px_0_6px_-6px_rgb(0_0_0/0.25)]'
    );
  const cellClass = (index: number, rowIndex: number) =>
    cn(
      'dbv2-cell flex min-w-0 items-stretch',
      !props.stripes && 'border-r border-edge-muted/60',
      pinnedClass(index, rowIndex)
    );
  const cellStyle = (index: number): JSX.CSSProperties | undefined =>
    pinned(index)
      ? { left: pinnedOffset(props.columns.shown, index) }
      : undefined;
  return (
    <div class="dbv2-table @container/dbv2-table mx-4 mb-4 mt-1 flex min-h-0 flex-1 overflow-hidden rounded-xl border border-edge-muted bg-panel">
      <div
        ref={setScroller}
        role="grid"
        aria-readonly="true"
        aria-rowcount={props.rows.length + (props.renderSummaryCell ? 2 : 1)}
        aria-colcount={props.columns.shown.length + 1}
        class="dbv2-table-scroll min-h-0 flex-1 overflow-auto"
        onScroll={(event) =>
          setScrolledAcross(event.currentTarget.scrollLeft > 0)
        }
      >
        <div class="flex min-h-full w-max min-w-full flex-col">
          <div
            role="row"
            aria-rowindex={1}
            class="dbv2-header sticky top-0 z-2 grid border-b border-edge-muted bg-panel"
            style={{
              'grid-template-columns': tracks(),
              height: `${HEADER_HEIGHT}px`,
            }}
          >
            <div
              role="columnheader"
              class="dbv2-row-number sticky left-0 z-1 flex items-center justify-center bg-panel text-[10px] text-ink-muted"
            >
              #
            </div>
            <For each={props.columns.shown}>
              {(column, index) => (
                <div
                  role="columnheader"
                  class={cn(
                    cellClass(index(), 0),
                    'items-center gap-1.5 px-2.5 text-xs font-medium text-ink-muted'
                  )}
                  style={cellStyle(index())}
                >
                  <PropertyIcon
                    class="size-3.5 shrink-0"
                    relation={!!column.column.relation}
                    formula={!!column.column.formula}
                    percentage={!!column.column.percentage}
                    type={column.column.dataType}
                    entityType={column.column.specificEntityType}
                  />
                  <TruncatedText
                    class="min-w-0 flex-1"
                    text={column.column.name}
                  />
                  <Show when={pinned(index())}>
                    <PushPinIcon
                      class="size-3 shrink-0"
                      aria-label="Pinned"
                      role="img"
                    />
                  </Show>
                </div>
              )}
            </For>
          </div>
          <Show when={scroller()}>
            {(scrollRef) => (
              <Virtualizer
                ref={(ref) => {
                  handle = ref;
                }}
                data={props.rows}
                scrollRef={scrollRef()}
                startMargin={HEADER_HEIGHT}
                itemSize={props.rowHeight}
                onScroll={nearEnd}
              >
                {(row, rowIndex) => (
                  <div
                    role="row"
                    aria-rowindex={rowIndex() + 2}
                    class={cn(
                      'dbv2-row grid',
                      rowBackground(rowIndex()),
                      !props.stripes && 'border-b border-edge-muted/60'
                    )}
                    style={{
                      'grid-template-columns': tracks(),
                      'min-height': `${props.rowHeight}px`,
                    }}
                  >
                    <div
                      role="rowheader"
                      class={cn(
                        'dbv2-row-number sticky left-0 z-1 flex items-center justify-center text-[10px] tabular-nums text-ink-muted',
                        rowBackground(rowIndex())
                      )}
                    >
                      {rowIndex() + 1}
                    </div>
                    <For each={props.columns.shown}>
                      {(column, index) => (
                        <div
                          role="gridcell"
                          class={cellClass(index(), rowIndex())}
                          style={cellStyle(index())}
                        >
                          {props.renderCell(row, column)}
                        </div>
                      )}
                    </For>
                  </div>
                )}
              </Virtualizer>
            )}
          </Show>
          <Show when={props.renderEnd}>
            {(renderEnd) => (
              <div
                class="dbv2-table-end sticky left-0 flex flex-1 flex-col justify-center"
                style={{ width: `${viewport.width ?? 0}px` }}
              >
                {renderEnd()(space)}
              </div>
            )}
          </Show>
          <Show when={props.renderSummaryCell}>
            {(renderSummaryCell) => (
              <div
                role="row"
                aria-rowindex={props.rows.length + 2}
                class="dbv2-footer sticky bottom-0 z-2 grid h-10 shrink-0 border-t border-edge-muted bg-panel text-xs"
                style={{ 'grid-template-columns': tracks() }}
              >
                <div
                  role="gridcell"
                  class="sticky left-0 z-1 flex min-w-0 items-center gap-1 whitespace-nowrap bg-panel px-4 text-ink-muted"
                  style={{
                    'grid-column': `span ${Math.min(2, props.columns.shown.length + 1)}`,
                  }}
                >
                  {props.summary}
                </div>
                <For each={props.columns.shown.slice(1)}>
                  {(column, index) => (
                    <div
                      role="gridcell"
                      class={cn(
                        'flex min-w-0 items-center',
                        pinnedClass(index() + 1, 0)
                      )}
                      style={cellStyle(index() + 1)}
                    >
                      {renderSummaryCell()(column)}
                    </div>
                  )}
                </For>
              </div>
            )}
          </Show>
        </div>
      </div>
    </div>
  );
}
