import { Telemetry } from '@macro-inc/observability';
import { StackContextManager } from '@macro-inc/observability/web';
import { context, trace } from '@opentelemetry/api';
import {
  BasicTracerProvider,
  InMemorySpanExporter,
  SimpleSpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import { err, errAsync, ok, okAsync, ResultAsync } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type { DatabaseRowsSource } from '../context/table-source';
import type { DatabaseApi, DatabaseCapabilities } from '../core/api';
import type { DatabaseViewColumn } from '../core/database-view';
import { createDatabaseController } from './database-controller';

context.setGlobalContextManager(new StackContextManager().enable());
const exporter = new InMemorySpanExporter();
trace.setGlobalTracerProvider(
  new BasicTracerProvider({
    spanProcessors: [new SimpleSpanProcessor(exporter)],
  })
);
beforeAll(() =>
  Telemetry.init({
    serviceName: 'test',
    environment: 'test',
    enabled: async () => true,
  })
);

const disposers: (() => void)[] = [];
afterEach(() => {
  disposers.splice(0).forEach((dispose) => dispose());
  exporter.reset();
});

function fixture(
  capabilities: DatabaseCapabilities = {
    editRows: true,
    addRows: true,
    editColumns: true,
  }
) {
  const [columns, setColumns] = createSignal<DatabaseViewColumn[]>([]);
  const [version, setVersion] = createSignal(7);
  const rows: DatabaseRowsSource = {
    columns,
    snapshot: () => ({ rows: [], retained: [], version: 7 }),
    loading: () => false,
    refreshing: () => false,
    error: () => undefined,
    refresh: () => okAsync(undefined),
    retain: () => {},
    addOption: () => okAsync(undefined),
    write: vi.fn(() => okAsync({ insertedRowIds: [], version: 7 })),
  };
  const applyOps = vi.fn<DatabaseApi['applyOps']>(() =>
    okAsync({ results: [] })
  );
  const api: DatabaseApi = {
    key: ['test'],
    readTable: () => errAsync({ kind: 'table-unavailable' }),
    readRows: () => okAsync({ rows: [], tableVersion: 1 }),
    applyOps,
  };
  const refresh = vi.fn(() =>
    errAsync({ kind: 'fetch' as const, message: 'offline' })
  );
  const controller = createRoot((dispose) => {
    disposers.push(dispose);
    return createDatabaseController({
      api,
      tableId: 'table',
      capabilities: () => capabilities,
      data: {
        rows: { ...rows, refresh },
        table: () => ({
          id: 'table',
          databaseId: 'db',
          name: 'Table',
          columns: columns(),
          version: version(),
        }),
      },
    });
  });
  return {
    controller,
    applyOps,
    refresh,
    capabilities,
    rows,
    setColumns,
    setVersion,
  };
}

describe('shared database controller', () => {
  it('sends a row write in the trace of the save that made it', async () => {
    const { controller, rows } = fixture();
    vi.mocked(rows.write).mockImplementationOnce(() => {
      Telemetry.span('write.request', { kind: 'client' }).end();
      return okAsync({ insertedRowIds: [], version: 8 });
    });
    const save = Telemetry.span('database.rows.save');
    const written = save.run(() =>
      controller.data.rows.write(
        { kind: 'cell', rowId: 'row', columnId: 'status', value: 'Lead' },
        7,
        false
      )
    );
    expect((await written).isOk()).toBe(true);
    save.end();
    const spans = new Map(
      exporter.getFinishedSpans().map((span) => [span.name, span])
    );
    const saveId = spans.get('database.rows.save')?.spanContext().spanId;
    expect(saveId).toBeDefined();
    expect(spans.get('write.request')?.parentSpanContext?.spanId).toBe(saveId);
  });

  it('keeps a committed column creation successful when refreshing fails', async () => {
    const { controller, applyOps, refresh } = fixture();
    const result = await controller.schemaEditing()!.createDefaultColumn();
    expect(result.isOk()).toBe(true);
    expect(applyOps).toHaveBeenCalledTimes(1);
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(controller.data.rows.columns().map((column) => column.id)).toEqual([
      result._unsafeUnwrap(),
    ]);
  });
  it('shows and focuses a column immediately, and saves its rename after creation', async () => {
    const { controller, applyOps } = fixture();
    let finish!: (result: Awaited<ReturnType<DatabaseApi['applyOps']>>) => void;
    applyOps.mockReturnValueOnce(
      new ResultAsync(
        new Promise((resolve) => {
          finish = resolve;
        })
      )
    );
    const onCreated = vi.fn();
    const created = controller.schemaEditing()!.createDefaultColumn(onCreated);
    const column = controller.data.rows.columns()[0];
    expect(column.name).toBe('Unnamed');
    expect(onCreated).toHaveBeenCalledExactlyOnceWith(column.id);
    const rename = controller
      .schemaEditing()!
      .rename(column.id, 'Tasks', 'Unnamed');
    await vi.waitFor(() => expect(applyOps).toHaveBeenCalledTimes(1));
    finish(ok({ results: [] }));
    expect((await created).isOk()).toBe(true);
    expect((await rename).isOk()).toBe(true);
    expect(applyOps.mock.calls[1][0].ops[0]).toMatchObject({
      column: column.id,
      change: { kind: 'rename', name: 'Tasks' },
    });
  });
  it('rolls back a refused column and rejects dependent cell writes', async () => {
    const { controller, applyOps, rows } = fixture();
    let finish!: (result: Awaited<ReturnType<DatabaseApi['applyOps']>>) => void;
    applyOps.mockReturnValueOnce(
      new ResultAsync(
        new Promise((resolve) => {
          finish = resolve;
        })
      )
    );
    const created = controller.schemaEditing()!.createDefaultColumn();
    const column = controller.data.rows.columns()[0];
    const write = controller.data.rows.write(
      { kind: 'cell', rowId: 'row', columnId: column.id, value: 'Draft' },
      7,
      false
    );
    const failure = {
      code: 'FORBIDDEN' as const,
      refusal: null,
      message: 'Denied',
    };
    await vi.waitFor(() => expect(applyOps).toHaveBeenCalledTimes(1));
    expect(rows.write).not.toHaveBeenCalled();
    finish(err(failure));
    expect((await created).isErr()).toBe(true);
    expect(await write).toEqual(err({ kind: 'ops', error: failure }));
    expect(controller.data.rows.columns()).toEqual([]);
    expect(rows.write).not.toHaveBeenCalled();
  });
  it('does not duplicate an acknowledged column or resurrect it after deletion', async () => {
    const { controller, setColumns } = fixture();
    await controller.schemaEditing()!.createDefaultColumn();
    const column = controller.data.rows.columns()[0];
    setColumns([column]);
    expect(controller.data.rows.columns()).toEqual([column]);
    setColumns([]);
    expect(controller.data.rows.columns()).toEqual([]);
  });
  it('preserves a version refusal without retrying the mutation', async () => {
    const { controller, applyOps, refresh } = fixture();
    applyOps.mockReturnValueOnce(
      errAsync({ code: 'CONFLICT', refusal: null, message: 'Changed' })
    );
    expect((await controller.schemaEditing()!.remove('column')).isErr()).toBe(
      true
    );
    expect(applyOps).toHaveBeenCalledWith({
      ops: [
        {
          kind: 'column',
          table: 'table',
          column: 'column',
          change: { kind: 'delete' },
        },
      ],
      baseVersions: { table: 7 },
    });
    expect(refresh).not.toHaveBeenCalled();
  });
  it('orders every column, including one still being created, at the version its creation left', async () => {
    const { controller, applyOps, setColumns, setVersion } = fixture();
    setColumns([
      {
        id: 'name',
        name: 'Name',
        dataType: 'STRING',
        writable: true,
        isMultiSelect: false,
        options: [],
      },
      {
        id: 'notes',
        name: 'Notes',
        dataType: 'STRING',
        writable: true,
        isMultiSelect: false,
        options: [],
      },
    ]);
    let finish!: (result: Awaited<ReturnType<DatabaseApi['applyOps']>>) => void;
    applyOps.mockReturnValueOnce(
      new ResultAsync(
        new Promise((resolve) => {
          finish = resolve;
        })
      )
    );
    const created = controller.schemaEditing()!.createDefaultColumn();
    const createdId = controller.data.rows.columns()[2].id;
    const reordered = controller.schemaEditing()!.reorder(['notes', 'name']);
    await vi.waitFor(() => expect(applyOps).toHaveBeenCalledTimes(1));
    setVersion(8);
    finish(ok({ results: [] }));
    expect((await created).isOk()).toBe(true);
    expect((await reordered).isOk()).toBe(true);
    expect(applyOps).toHaveBeenLastCalledWith({
      ops: [
        {
          kind: 'table',
          table: 'table',
          change: {
            kind: 'reorder_columns',
            order: ['notes', 'name', createdId],
          },
        },
      ],
      baseVersions: { table: 8 },
    });
  });
  it('waits for a column added while a reorder waits, and orders it too', async () => {
    const { controller, applyOps, setColumns, setVersion } = fixture();
    setColumns([
      {
        id: 'name',
        name: 'Name',
        dataType: 'STRING',
        writable: true,
        isMultiSelect: false,
        options: [],
      },
    ]);
    let finishFirst!: (
      result: Awaited<ReturnType<DatabaseApi['applyOps']>>
    ) => void;
    let finishSecond!: (
      result: Awaited<ReturnType<DatabaseApi['applyOps']>>
    ) => void;
    applyOps
      .mockReturnValueOnce(
        new ResultAsync(
          new Promise((resolve) => {
            finishFirst = resolve;
          })
        )
      )
      .mockReturnValueOnce(
        new ResultAsync(
          new Promise((resolve) => {
            finishSecond = resolve;
          })
        )
      );
    const first = controller.schemaEditing()!.createDefaultColumn();
    const firstId = controller.data.rows.columns()[1].id;
    const reordered = controller.schemaEditing()!.reorder([firstId, 'name']);
    const second = controller.schemaEditing()!.createDefaultColumn();
    const secondId = controller.data.rows.columns()[2].id;
    await vi.waitFor(() => expect(applyOps).toHaveBeenCalledTimes(1));
    setVersion(8);
    finishFirst(ok({ results: [] }));
    expect((await first).isOk()).toBe(true);
    await vi.waitFor(() => expect(applyOps).toHaveBeenCalledTimes(2));
    expect(applyOps.mock.calls[1][0].ops[0]).toMatchObject({
      column: secondId,
      change: { kind: 'create' },
    });
    setVersion(9);
    finishSecond(ok({ results: [] }));
    expect((await second).isOk()).toBe(true);
    expect((await reordered).isOk()).toBe(true);
    expect(applyOps).toHaveBeenLastCalledWith({
      ops: [
        {
          kind: 'table',
          table: 'table',
          change: {
            kind: 'reorder_columns',
            order: [firstId, 'name', secondId],
          },
        },
      ],
      baseVersions: { table: 9 },
    });
  });
  it('deletes a column at the version a pending column creation leaves', async () => {
    const { controller, applyOps, setVersion } = fixture();
    let finish!: (result: Awaited<ReturnType<DatabaseApi['applyOps']>>) => void;
    applyOps.mockReturnValueOnce(
      new ResultAsync(
        new Promise((resolve) => {
          finish = resolve;
        })
      )
    );
    const created = controller.schemaEditing()!.createDefaultColumn();
    const removed = controller.schemaEditing()!.remove('notes');
    await vi.waitFor(() => expect(applyOps).toHaveBeenCalledTimes(1));
    setVersion(8);
    finish(ok({ results: [] }));
    expect((await created).isOk()).toBe(true);
    expect((await removed).isOk()).toBe(true);
    expect(applyOps).toHaveBeenLastCalledWith({
      ops: [
        {
          kind: 'column',
          table: 'table',
          column: 'notes',
          change: { kind: 'delete' },
        },
      ],
      baseVersions: { table: 8 },
    });
  });
  it('forgets a deleted column the schema never showed', async () => {
    const { controller } = fixture();
    const created = await controller.schemaEditing()!.createDefaultColumn();
    expect(
      (await controller.schemaEditing()!.remove(created._unsafeUnwrap())).isOk()
    ).toBe(true);
    expect(controller.data.rows.columns()).toEqual([]);
  });
  it('puts a replacing formula column in place of every column, including one still being created', async () => {
    const { controller, applyOps, setColumns, setVersion } = fixture();
    setColumns([
      {
        id: 'name',
        name: 'Name',
        dataType: 'STRING',
        writable: true,
        isMultiSelect: false,
        options: [],
      },
      {
        id: 'blank',
        name: 'Blank',
        dataType: 'NUMBER',
        writable: true,
        isMultiSelect: false,
        options: [],
      },
    ]);
    let finish!: (result: Awaited<ReturnType<DatabaseApi['applyOps']>>) => void;
    applyOps.mockReturnValueOnce(
      new ResultAsync(
        new Promise((resolve) => {
          finish = resolve;
        })
      )
    );
    const created = controller.schemaEditing()!.createDefaultColumn();
    const createdId = controller.data.rows.columns()[2].id;
    const formula = controller.formulaEditing()!.createFormulaColumn({
      name: 'Total',
      formula: { kind: 'column', column: 'name' },
      beside: 'blank',
      replace: true,
    });
    await vi.waitFor(() => expect(applyOps).toHaveBeenCalledTimes(1));
    setVersion(8);
    finish(ok({ results: [] }));
    expect((await created).isOk()).toBe(true);
    const formulaId = (await formula)._unsafeUnwrap();
    expect(applyOps).toHaveBeenLastCalledWith({
      ops: [
        {
          kind: 'column',
          table: 'table',
          column: 'blank',
          change: { kind: 'delete' },
        },
        {
          kind: 'column',
          table: 'table',
          column: formulaId,
          change: {
            kind: 'create',
            definition: {
              source: 'derived',
              name: 'Total',
              formula: { kind: 'column', column: 'name' },
            },
          },
        },
        {
          kind: 'table',
          table: 'table',
          change: {
            kind: 'reorder_columns',
            order: ['name', formulaId, createdId],
          },
        },
      ],
      baseVersions: { table: 8 },
    });
  });
  it('creates and retargets entity-property columns through atomic ops', async () => {
    const { controller, applyOps, setColumns } = fixture();
    setColumns([
      {
        id: 'spec',
        name: 'Spec Doc',
        dataType: 'ENTITY',
        specificEntityType: 'DOCUMENT',
        writable: true,
        isMultiSelect: false,
        options: [],
      },
      {
        id: 'blank',
        name: 'Unnamed',
        dataType: 'STRING',
        writable: true,
        isMultiSelect: false,
        options: [],
        inferType: true,
      },
    ]);

    const createdId = (
      await controller.entityPropertyEditing()!.createEntityPropertyColumn({
        name: 'Role',
        sourceColumnId: 'spec',
        targetPropertyId: 'role-def',
        beside: 'blank',
        replace: true,
      })
    )._unsafeUnwrap();

    expect(applyOps).toHaveBeenLastCalledWith({
      ops: [
        {
          kind: 'column',
          table: 'table',
          column: 'blank',
          change: { kind: 'delete' },
        },
        {
          kind: 'column',
          table: 'table',
          column: createdId,
          change: {
            kind: 'create',
            definition: {
              source: 'entity_property',
              name: 'Role',
              sourceColumn: 'spec',
              target: { kind: 'property', propertyId: 'role-def' },
            },
          },
        },
        {
          kind: 'table',
          table: 'table',
          change: {
            kind: 'reorder_columns',
            order: ['spec', createdId],
          },
        },
      ],
      baseVersions: { table: 7 },
    });

    const retargeted = await controller
      .entityPropertyEditing()!
      .setEntityProperty(createdId, {
        sourceColumnId: 'spec',
        targetPropertyId: 'status-def',
      });
    expect(retargeted.isOk()).toBe(true);
    expect(applyOps).toHaveBeenLastCalledWith({
      ops: [
        {
          kind: 'column',
          table: 'table',
          column: createdId,
          change: {
            kind: 'set_entity_property',
            sourceColumn: 'spec',
            target: { kind: 'property', propertyId: 'status-def' },
          },
        },
      ],
    });
  });
  it('hides unsupported schema actions and rechecks revoked capabilities', async () => {
    const { controller, applyOps, capabilities } = fixture();
    const savedAction = controller.schemaEditing()!.remove;
    capabilities.editColumns = false;
    expect(controller.schemaEditing()).toBeUndefined();
    expect((await savedAction('column')).isErr()).toBe(true);
    expect(applyOps).not.toHaveBeenCalled();
  });
});
