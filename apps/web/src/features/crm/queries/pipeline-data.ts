import { analytics } from '@app/lib/analytics';
import type { DatabaseOp } from '@core/database-sql/generated/types';
import { catchToResult, throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { countRowWrites } from '@queries/storage/databases';
import type { ColumnDetail } from '@service-storage/generated/schemas/columnDetail';
import type { PropertyValue } from '@service-storage/generated/schemas/propertyValue';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { queryOptions } from '@tanstack/solid-query';
import { err, errAsync, ok, okAsync, ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import type { DatabaseApi } from '../../database/core/api';
import { toCellRange } from '../../database/core/cell-date-range';
import type {
  DatabaseCellValue,
  DatabaseViewColumn,
} from '../../database/core/database-view';
import { UNAVAILABLE_OPTION } from '../../database/core/grid-cells';
import type { DatabaseReadFailure } from '../../database/core/write-failure';
import { toViewColumn } from '../../database/queries/column-detail';
import type { Pipeline } from '../core/pipeline';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';

/** Reads of one page before a table that keeps moving fails the read. */
const PAGE_READS = 3;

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
  if (currency) defaultValue = pipeline.defaultCurrency ?? 'USD';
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

/** Every read is fresh, fails fast, and shares a read already in flight. */
function pipelineSchemaOptions(
  storage: Pick<CrmRecordDependencies['storage'], 'getCrmPipelineTable'>,
  pipelineId: string
) {
  return queryOptions({
    queryKey: crmKeys.pipelineSchema(pipelineId).queryKey,
    queryFn: () => throwOnErr(() => storage.getCrmPipelineTable(pipelineId)),
    staleTime: 0,
    retry: false,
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
  pipelineOrAccessor: Pipeline | (() => Pipeline)
): DatabaseApi {
  const { storage, client } = deps;
  const currentPipeline =
    typeof pipelineOrAccessor === 'function'
      ? pipelineOrAccessor
      : () => pipelineOrAccessor;
  const initial = currentPipeline();
  const failure = () => ({
    kind: 'fetch' as const,
    message: 'Could not read this pipeline.',
  });
  const schema = pipelineSchemaOptions(storage, initial.id);
  const shared = () =>
    new ResultAsync(catchToResult(() => client.fetchQuery(schema))).mapErr(
      failure
    );
  // A read in flight can predate a write the caller just made.
  const fresh = () => {
    if (client.getQueryState(schema.queryKey)?.fetchStatus !== 'fetching')
      return shared();
    return new ResultAsync(storage.getCrmPipelineTable(initial.id))
      .mapErr(failure)
      .map((detail) => {
        client.setQueryData(schema.queryKey, (cached) =>
          cached && cached.table.version > detail.table.version
            ? cached
            : detail
        );
        return detail;
      });
  };
  // Every write moves the table version, columns and options included, so a
  // page maps through the table read at its own version, read again only
  // when the version moved — or when an entity-property schema refresh is
  // invalidated/in-flight (external target options/status change without
  // bumping `table.version`).
  const hasEntityProperty = (detail: TableDetail) =>
    detail.columns.some(
      (column) => column.column.config?.kind === 'entity_property'
    );
  const tableAt = (
    version: number
  ): ResultAsync<TableDetail, DatabaseReadFailure | { kind: 'moved' }> => {
    const cached = client.getQueryData(schema.queryKey);
    const schemaState = client.getQueryState(schema.queryKey);
    const entityPropertySchemaStale =
      cached !== undefined &&
      hasEntityProperty(cached) &&
      (schemaState?.isInvalidated || schemaState?.fetchStatus === 'fetching');
    if (cached?.table.version === version && !entityPropertySchemaStale) {
      return okAsync(cached);
    }
    if (cached && cached.table.version > version) {
      return errAsync({ kind: 'moved' as const });
    }
    return shared()
      .andThen((detail) =>
        detail.table.version < version ? fresh() : ok(detail)
      )
      .andThen((detail) => {
        if (detail.table.version === version) return ok(detail);
        return detail.table.version > version
          ? err({ kind: 'moved' as const })
          : err(failure());
      });
  };
  return {
    key: ['crm', 'pipeline', initial.id],
    readTable: (tableId) => {
      if (tableId !== currentPipeline().tableId) return errAsync(failure());
      return fresh().map((detail) => {
        const pipeline = currentPipeline();
        return {
          id: detail.table.id,
          databaseId: detail.table.database_id,
          name: pipeline.name,
          version: detail.table.version,
          columns: detail.columns.map((column) =>
            pipelineViewColumn(column, pipeline)
          ),
        };
      });
    },
    readRows: (request) => {
      const pipeline = currentPipeline();
      if (request.tableId !== pipeline.tableId) return errAsync(failure());
      // A write between the page and its table read leaves the page behind
      // the table, so the page is read again at the newer version.
      const read = (reads: number): ReturnType<DatabaseApi['readRows']> =>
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
          .andThen((page) =>
            tableAt(page.version).map((schema) => ({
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
            }))
          )
          .orElse((error) => {
            if (error.kind !== 'moved') return err(error);
            if (reads < PAGE_READS) return read(reads + 1);
            Telemetry.warn('crm pipeline rows kept moving', {
              pipelineId: pipeline.id,
              reads,
            });
            return err(failure());
          });
      return read(1);
    },
    applyOps: (batch) => {
      const pipeline = currentPipeline();
      return storage
        .applyCrmPipelineOps(pipeline.id, batch)
        .mapErr(([error]) => error)
        .map(async (applied) => {
          trackPipelineEntryWrites(pipeline, 'pipeline', batch.ops);
          if (
            batch.ops.some(
              (op) =>
                op.kind === 'column' &&
                (op.change.kind === 'create' ||
                  op.change.kind === 'delete' ||
                  op.change.kind === 'set_entity_property')
            )
          ) {
            // Personal settings validate column IDs against this toolbar schema.
            // Refresh it before the editor exposes a newly added column.
            await client.invalidateQueries({
              queryKey: crmKeys.pipelineTable(pipeline.id).queryKey,
            });
          }
          return applied;
        });
    },
  };
}
