import { fireAndForget } from '@core/util/fireAndForget';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import type { SavedCalculation } from '@service-storage/generated/schemas/savedCalculation';
import { cn } from '@ui/utils/classname';
import { createMemo, createSignal } from 'solid-js';
import { useDatabase } from '../../database/context/database';
import type { DatabaseRecordsBindings } from '../../database/context/records-bindings';
import type { ColumnCalculation } from '../../database/core/column-summary';
import { rowValue, titleColumn } from '../../database/core/table';
import type { ViewChange } from '../../database/core/view-state';
import { wrapsText } from '../../database/core/views';
import { filterConditionCount } from '../../database-shared/database-view-filters';
import { CalculationCell } from '../components/calculation-cell';
import { RecordsTable } from '../components/records-table';
import { TableCell } from '../components/table-cell';
import { TableEndBlock } from '../components/table-end-block';
import {
  calculationFigure,
  calculationOptions,
  recordCount,
  shownCalculation,
  withCalculation,
} from '../primitives/footer-calculations';
import { tableEnd } from '../primitives/table-end';
import { tableColumns, tableLook } from '../primitives/table-layout';

export type DatabaseRecordsV2Props = DatabaseRecordsBindings & {
  /** The view on screen: a stored one, or the table's own All records. */
  view: DatabaseView;
  /** Host framing for the records area. */
  contentClass?: string;
  /**
   * Applies a change to the view. Without it, as for someone who can't
   * edit a stored view, footer calculations last only while it's open.
   */
  onViewChange?: (change: ViewChange) => void;
  /** Clears the view's filters, for a view they hide records in. */
  onClearConstraints?: () => void;
};

/** The redesigned records area: the view's table, read-only for now. */
export function DatabaseRecordsV2(props: DatabaseRecordsV2Props) {
  const database = useDatabase();
  const rows = database.data.rows;
  const columns = createMemo(() =>
    tableColumns(props.view.layout, props.view.display, rows.columns())
  );
  const look = createMemo(() => tableLook(props.view.display));
  const [kept, setKept] = createSignal<{
    viewId: string;
    calculations: SavedCalculation[];
  }>();
  const footerDisplay = () => {
    const local = kept();
    return local?.viewId === props.view.id
      ? { ...props.view.display, calculations: local.calculations }
      : props.view.display;
  };
  const chooseCalculation = (
    columnId: string,
    calculation: ColumnCalculation
  ) => {
    const display = withCalculation(
      footerDisplay(),
      rows.columns(),
      columnId,
      calculation
    );
    if (props.onViewChange) props.onViewChange({ display });
    else
      setKept({
        viewId: props.view.id,
        calculations: display.calculations ?? [],
      });
  };
  const loadedRows = () => rows.snapshot()?.rows ?? [];
  const end = createMemo(() =>
    tableEnd({
      loaded: rows.snapshot() !== undefined,
      columns: columns().shown.length,
      rows: loadedRows().length,
      hasMore: !!rows.pagination?.hasMore(),
      filters: filterConditionCount(props.view.query.filter),
    })
  );
  const count = () =>
    recordCount(loadedRows().length, !!rows.pagination?.hasMore());
  const titleId = createMemo(() => titleColumn(rows.columns())?.id);
  const loadMore = () => {
    const pages = rows.pagination;
    if (!pages?.hasMore() || pages.loading()) return;
    fireAndForget(pages.loadMore(), 'database');
  };
  return (
    <div
      class={cn(
        'dbv2-records flex min-h-0 flex-1 flex-col',
        props.contentClass
      )}
    >
      <RecordsTable
        columns={columns()}
        rows={loadedRows()}
        rowHeight={look().rowHeight}
        stripes={look().stripes}
        onNearEnd={loadMore}
        renderEnd={(space) => (
          <TableEndBlock
            end={end()}
            space={space()}
            onClearFilters={props.onClearConstraints}
          />
        )}
        summary={
          <>
            <span class="tabular-nums text-ink">{count().figure}</span>
            <span>{count().words}</span>
          </>
        }
        renderSummaryCell={(column) => {
          const shown = () => shownCalculation(footerDisplay(), column.column);
          return (
            <CalculationCell
              columnName={column.column.name}
              options={calculationOptions(column.column)}
              shown={shown()}
              figure={calculationFigure(
                column.column,
                loadedRows(),
                shown().value
              )}
              onChoose={(calculation) =>
                chooseCalculation(column.column.id, calculation)
              }
            />
          );
        }}
        renderCell={(row, column) => (
          <TableCell
            column={column.column}
            value={rowValue(row, column.column.id)}
            rowCells={row.cells}
            wrap={wrapsText(column.column, column.wrap)}
            title={column.column.id === titleId()}
            renderTextValue={props.renderTextValue}
            renderLinkValue={props.renderLinkValue}
            renderMentionValue={props.renderMentionValue}
            renderRelationCell={props.renderRelationCell}
          />
        )}
      />
    </div>
  );
}
