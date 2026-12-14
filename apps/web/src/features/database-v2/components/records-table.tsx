import PushPinIcon from '@icon/system/regular/push-pin.svg';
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
};

/** A view's records as a read-only, contained table with pinned columns. */
export function RecordsTable(props: RecordsTableProps) {
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [scrolledAcross, setScrolledAcross] = createSignal(false);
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
  const cellClass = (index: number, rowIndex: number) =>
    cn(
      'dbv2-cell flex min-w-0 items-stretch',
      !props.stripes && 'border-r border-edge-muted/60',
      pinned(index) && ['dbv2-cell-pinned sticky z-1', rowBackground(rowIndex)],
      index === props.columns.pinned - 1 &&
        scrolledAcross() &&
        'shadow-[6px_0_6px_-6px_rgb(0_0_0/0.25)]'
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
        aria-rowcount={props.rows.length + 1}
        aria-colcount={props.columns.shown.length + 1}
        class="dbv2-table-scroll min-h-0 flex-1 overflow-auto"
        onScroll={(event) =>
          setScrolledAcross(event.currentTarget.scrollLeft > 0)
        }
      >
        <div class="w-max min-w-full">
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
        </div>
      </div>
    </div>
  );
}
