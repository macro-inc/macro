import { analytics } from '@app/lib/analytics';
import type { DatabaseOp } from '@core/database-sql/generated/types';
import { countRowWrites } from '@queries/storage/databases';
import type { ColumnDetail } from '@service-storage/generated/schemas/columnDetail';
import type { PropertyValue } from '@service-storage/generated/schemas/propertyValue';
import { err, errAsync, ok, ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import type { DatabaseApi } from '../../database/core/api';
import { toCellRange } from '../../database/core/cell-date-range';
import type {
  DatabaseCellValue,
  DatabaseViewColumn,
} from '../../database/core/database-view';
import { UNAVAILABLE_OPTION } from '../../database/core/grid-cells';
import { toViewColumn } from '../../database/queries/column-detail';
import type { Pipeline } from '../core/pipeline';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';

/** Adapt stored properties to the shared editor's values. */
export function pipelineCell(
  value: PropertyValue | undefined,
  column: ColumnDetail
): DatabaseCellValue {
  if (!value) return null;
  const listed = (values: string[]) =>
    column.definition.definition.is_multi_select
      ? JSON.stringify(values)
      : (values[0] ?? null);
  return match(value)
    .with({ type: 'Boolean' }, ({ value }) => (value ? 1 : 0))
    .with(
      { type: 'Number' },
      { type: 'String' },
      { type: 'Date' },
      ({ value }) => value
    )
    .with({ type: 'DateRange' }, ({ value }) => toCellRange(value))
    .with({ type: 'Link' }, ({ value }) => listed(value))
    .with({ type: 'EntityReference' }, ({ value }) =>
      listed(value.map((ref) => ref.entity_id))
    )
    .with({ type: 'SelectOption' }, ({ value }) =>
      listed(
        value.map((id) => {
          const option = column.definition.property_options.find(
            (option) => option.id === id
          );
          return option ? String(option.value.value) : UNAVAILABLE_OPTION;
        })
      )
    )
    .exhaustive(() => null);
}

/** Shared schema metadata for the editor, Add deal and CSV adapter. */
export function pipelineViewColumn(
  column: ColumnDetail,
  pipeline: Pipeline
): DatabaseViewColumn {
  const id = column.column.id;
  const fields = pipeline.commercialFields;
  const money = fields?.money ?? [];
  const outcome = fields?.outcome === id;
  const currency = money.some((pair) => pair.currency === id);
  let defaultValue: DatabaseCellValue | undefined;
  if (outcome) defaultValue = 'Open';
  if (currency) defaultValue = 'USD';
  return {
    ...toViewColumn(column),
    primary: id === pipeline.primaryColumnId,
    currencyColumnId: money.find((pair) => pair.amount === id)?.currency,
    fixedOptions: outcome || currency,
    nullable: outcome || currency ? false : column.column.nullable,
    defaultValue,
  };
}

/**
 * Reports a committed pipeline write's row counts: inserted rows are entries
 * added, updated rows include stage moves. Never cell contents.
 */
export function trackPipelineEntryWrites(
  pipeline: { id: string; recordType?: Pipeline['recordType'] },
  surface: 'pipeline' | 'record',
  ops: DatabaseOp[]
) {
  const counts = countRowWrites(ops);
  if (counts.insertedRows + counts.updatedRows + counts.deletedRows === 0)
    return;
  analytics.track('crm_pipeline_entries_edited', {
    pipelineId: pipeline.id,
    recordType: pipeline.recordType === null ? 'generic' : pipeline.recordType,
    surface,
    ...counts,
  });
}

/** Transport adapter only; the shared provider owns queries and editing. */
export function createPipelineApi(
  deps: {
    storage: Pick<
      CrmRecordDependencies['storage'],
      'getCrmPipelineTable' | 'queryCrmPipelineRows' | 'applyCrmPipelineOps'
    >;
    client: CrmRecordDependencies['client'];
  },
  pipeline: Pipeline
): DatabaseApi {
  const { storage, client } = deps;
  const failure = () => ({
    kind: 'fetch' as const,
    message: 'Could not read this pipeline.',
  });
  const table = () =>
    new ResultAsync(storage.getCrmPipelineTable(pipeline.id)).mapErr(failure);
  return {
    key: ['crm', 'pipeline', pipeline.id],
    readTable: (tableId) =>
      tableId !== pipeline.tableId
        ? errAsync(failure())
        : table().map((detail) => ({
            id: detail.table.id,
            databaseId: detail.table.database_id,
            name: pipeline.name,
            version: detail.table.version,
            columns: detail.columns.map((column) =>
              pipelineViewColumn(column, pipeline)
            ),
          })),
    readRows: (request) =>
      request.tableId !== pipeline.tableId
        ? errAsync(failure())
        : table().andThen((schema) =>
            new ResultAsync(
              storage.queryCrmPipelineRows(pipeline.id, {
                after: request.cursor,
                query: {
                  ...request.query,
                  filter: request.query.filter ?? null,
                },
                rowIds: request.rowIds,
              })
            )
              .mapErr(failure)
              .andThen((page) => {
                if (page.version !== schema.table.version)
                  return err(failure());
                return ok({
                  tableVersion: page.version,
                  nextCursor: page.next ?? undefined,
                  rows: page.rows.map((row) => ({
                    rowId: row.rowId,
                    cells: Object.fromEntries(
                      schema.columns.map((column) => [
                        column.column.id,
                        pipelineCell(row.cells[column.column.id], column),
                      ])
                    ),
                  })),
                });
              })
          ),
    applyOps: (batch) =>
      storage
        .applyCrmPipelineOps(pipeline.id, batch)
        .mapErr(([error]) => error)
        .map(async (applied) => {
          trackPipelineEntryWrites(pipeline, 'pipeline', batch.ops);
          if (
            batch.ops.some(
              (op) =>
                op.kind === 'column' &&
                (op.change.kind === 'create' || op.change.kind === 'delete')
            )
          ) {
            // Personal settings validate column IDs against this toolbar schema.
            // Refresh it before the editor exposes a newly added column.
            await client.invalidateQueries({
              queryKey: crmKeys.pipelineTable(pipeline.id).queryKey,
            });
          }
          return applied;
        }),
  };
}
