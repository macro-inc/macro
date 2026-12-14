import { fireAndForget } from '@core/util/fireAndForget';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import { cn } from '@ui/utils/classname';
import { createMemo } from 'solid-js';
import { useDatabase } from '../../database/context/database';
import type { DatabaseRecordsBindings } from '../../database/context/records-bindings';
import { rowValue, titleColumn } from '../../database/core/table';
import { wrapsText } from '../../database/core/views';
import { RecordsTable } from '../components/records-table';
import { TableCell } from '../components/table-cell';
import { tableColumns, tableLook } from '../primitives/table-layout';

export type DatabaseRecordsV2Props = DatabaseRecordsBindings & {
  /** The view on screen: a stored one, or the table's own All records. */
  view: DatabaseView;
  /** Host framing for the records area. */
  contentClass?: string;
};

/** The redesigned records area: the view's table, read-only for now. */
export function DatabaseRecordsV2(props: DatabaseRecordsV2Props) {
  const database = useDatabase();
  const rows = database.data.rows;
  const columns = createMemo(() =>
    tableColumns(props.view.layout, props.view.display, rows.columns())
  );
  const look = createMemo(() => tableLook(props.view.display));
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
        rows={rows.snapshot()?.rows ?? []}
        rowHeight={look().rowHeight}
        stripes={look().stripes}
        onNearEnd={loadMore}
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
