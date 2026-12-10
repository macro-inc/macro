import { setImmediate } from 'node:timers/promises';
import { describe, expect, it } from 'vitest';
import { parseDatabaseCsv } from '../../database/core/csv';
import type { DatabaseViewColumn } from '../../database/core/database-view';
import { isValidE164PhoneNumber } from './phone';
import {
  encodePipelineCsv,
  importContactPhones,
  pipelineImportSummary,
  planPipelineImport,
} from './pipeline-csv';

const columns: DatabaseViewColumn[] = [
  {
    id: 'company',
    name: 'Company',
    dataType: 'ENTITY',
    specificEntityType: 'COMPANY',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    isMultiSelect: false,
    options: [{ id: 'lead', label: 'Lead', color: null }],
    writable: true,
  },
  {
    id: 'owner',
    name: 'Owner',
    dataType: 'ENTITY',
    specificEntityType: 'USER',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'revenue',
    name: 'Revenue',
    dataType: 'NUMBER',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'close',
    name: 'Close date',
    dataType: 'DATE',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'tags',
    name: 'Tags',
    dataType: 'TAG',
    isMultiSelect: true,
    options: [],
    writable: true,
  },
  {
    id: 'doc',
    name: 'Proposal',
    dataType: 'ENTITY',
    specificEntityType: 'DOCUMENT',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
];
const pipeline = {
  recordType: 'company' as const,
  columns,
  primaryColumnId: 'company',
};

describe('pipeline CSV', () => {
  it('imports what it exports', () => {
    const csv = encodePipelineCsv({
      ...pipeline,
      rows: [
        {
          cells: {
            company: 'acme-id',
            stage: 'Lead',
            owner: 'macro|jane@macro.com',
            revenue: 1250.5,
            close: '2026-11-01T00:00:00Z',
            tags: '["Enterprise","Inbound"]',
            doc: 'doc-id',
          },
        },
        { cells: { company: 'missing-id', stage: null } },
      ],
      record: (id) =>
        id === 'acme-id' ? { name: ' =Acme', key: 'acme.com' } : undefined,
    });
    expect(csv.split('\n')[0]).toBe(
      'Company,Domain,Stage,Owner,Revenue,Close date,Tags,Proposal'
    );
    const plan = planPipelineImport(
      parseDatabaseCsv(csv)._unsafeUnwrap(),
      pipeline
    )._unsafeUnwrap();
    expect(plan.rows).toEqual([
      {
        record: { name: '=Acme', key: 'acme.com' },
        cells: [
          {
            column: 'stage',
            value: { type: 'options', value: [{ label: 'Lead' }] },
          },
          {
            column: 'owner',
            value: {
              type: 'entities',
              value: [{ entityType: 'USER', entityId: 'macro|jane@macro.com' }],
            },
          },
          { column: 'revenue', value: { type: 'number', value: 1250.5 } },
          {
            column: 'close',
            value: { type: 'date', value: '2026-11-01T00:00:00.000Z' },
          },
          {
            column: 'tags',
            value: {
              type: 'options',
              value: [{ label: 'Enterprise' }, { label: 'Inbound' }],
            },
          },
        ],
      },
    ]);
    expect(plan.skipped).toBe(1);
    expect(plan.columns).toEqual([
      'Stage',
      'Owner',
      'Revenue',
      'Close date',
      'Tags',
    ]);
    expect(plan.ignored).toEqual(['Proposal']);
  });

  it('leaves out values that do not fit their column instead of the row', () => {
    const plan = planPipelineImport(
      parseDatabaseCsv(
        'name,website,revenue,owner,close date,notes\n' +
          'Acme,https://www.acme.com/about,lots,not-an-email,someday,hi\n' +
          ',beta.io,10,,,\n'
      )._unsafeUnwrap(),
      pipeline
    )._unsafeUnwrap();
    expect(plan.rows).toEqual([
      { record: { name: 'Acme', key: 'acme.com' }, cells: [] },
      {
        record: { name: 'beta.io', key: 'beta.io' },
        cells: [{ column: 'revenue', value: { type: 'number', value: 10 } }],
      },
    ]);
    expect(plan.invalidCells).toBe(3);
    expect(plan.ignored).toEqual(['notes']);
  });

  it('needs the column that names each record', () => {
    const csv = parseDatabaseCsv('Company,Stage\nAcme,Lead')._unsafeUnwrap();
    expect(planPipelineImport(csv, pipeline)._unsafeUnwrapErr()).toEqual({
      kind: 'no-record-column',
      recordType: 'company',
    });
    const contacts = planPipelineImport(
      parseDatabaseCsv('Contact,Email\nJane,JANE@acme.com')._unsafeUnwrap(),
      { ...pipeline, recordType: 'contact', primaryColumnId: 'contact' }
    )._unsafeUnwrap();
    expect(contacts.rows[0].record).toEqual({
      name: 'Jane',
      key: 'jane@acme.com',
    });
  });
});

it('round-trips a monetary amount with its currency and refuses unknown denominations', () => {
  const moneyColumns: DatabaseViewColumn[] = [
    ...columns,
    {
      id: 'period',
      name: 'Contract period',
      dataType: 'DATE_RANGE',
      isMultiSelect: false,
      writable: true,
      options: [],
    },
    {
      id: 'currency',
      name: 'Revenue currency',
      dataType: 'SELECT_STRING',
      isMultiSelect: false,
      writable: true,
      fixedOptions: true,
      defaultValue: 'USD',
      options: [
        { id: 'eur', label: 'EUR', color: null },
        { id: 'usd', label: 'USD', color: null },
      ],
    },
  ];
  const csv = encodePipelineCsv({
    ...pipeline,
    columns: moneyColumns,
    rows: [
      {
        cells: {
          company: 'acme',
          revenue: 1234.567,
          currency: 'EUR',
          period: '2026-11-01T00:00:00Z/2026-11-30T00:00:00Z',
        },
      },
    ],
    record: () => ({ name: 'Acme', key: 'acme.com' }),
  });
  const imported = planPipelineImport(parseDatabaseCsv(csv)._unsafeUnwrap(), {
    ...pipeline,
    columns: moneyColumns,
  })._unsafeUnwrap();
  expect(imported.rows[0].cells).toContainEqual({
    column: 'revenue',
    value: { type: 'number', value: 1234.567 },
  });
  expect(imported.rows[0].cells).toContainEqual({
    column: 'currency',
    value: { type: 'options', value: [{ label: 'EUR' }] },
  });
  expect(imported.rows[0].cells).toContainEqual({
    column: 'period',
    value: {
      type: 'date_range',
      value: {
        start: '2026-11-01T00:00:00.000Z',
        end: '2026-11-30T00:00:00.000Z',
      },
    },
  });
  const invalid = parseDatabaseCsv(
    'Company,Domain,Revenue,Revenue currency,Contract period\nAcme,acme.com,100,ZZZ,\nGlobex,globex.com,200,USD,later/earlier'
  )._unsafeUnwrap();
  const planned = planPipelineImport(invalid, {
    ...pipeline,
    columns: moneyColumns,
  })._unsafeUnwrap();
  expect(planned.invalidSystemRows).toBe(1);
  expect(planned.invalidCells).toBe(1);
  expect(planned.skipped).toBe(0);
  expect(planned.rows.map((row) => row.record.key)).toEqual(['globex.com']);
  expect(planned.rows[0].cells).toEqual([
    { column: 'revenue', value: { type: 'number', value: 200 } },
    {
      column: 'currency',
      value: { type: 'options', value: [{ label: 'USD' }] },
    },
  ]);
  expect(
    planPipelineImport(
      { ...invalid, rows: invalid.rows.slice(0, 1) },
      {
        ...pipeline,
        columns: moneyColumns,
      }
    )._unsafeUnwrapErr()
  ).toEqual({ kind: 'invalid-system-values' });
});

describe('a generic pipeline', () => {
  it('exports its primary column like any other, with no record columns', () => {
    const csv = encodePipelineCsv({
      recordType: null,
      primaryColumnId: 'name',
      columns: [
        {
          id: 'name',
          name: 'Name',
          dataType: 'STRING',
          isMultiSelect: false,
          options: [],
          writable: true,
        },
        {
          id: 'stage',
          name: 'Stage',
          dataType: 'SELECT_STRING',
          isMultiSelect: false,
          options: [],
          writable: true,
        },
      ],
      rows: [{ cells: { name: 'Launch site', stage: 'Doing' } }],
      record: () => undefined,
    });
    expect(csv.split(/\r?\n/).filter(Boolean)).toEqual([
      'Name,Stage',
      'Launch site,Doing',
    ]);
  });
});

it('imports people and valid numbers while counting invalid phone numbers', () => {
  const phone: DatabaseViewColumn = {
    id: 'phone-property',
    name: 'Phone',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  };
  const plan = planPipelineImport(
    parseDatabaseCsv(
      'Email,Name,Phone,Mobile\nfirst@example.com,Example,+1 202 555 (0)143; +12025550144,0012025550143\nsecond@example.com,Other,2025550143; invalid; +12025550144,+12025550143\nthird@example.com,No number,invalid,+1 211 555 0143'
    )._unsafeUnwrap(),
    {
      recordType: 'contact',
      primaryColumnId: 'contact',
      columns: [phone],
      isValidPhoneNumber: isValidE164PhoneNumber,
    }
  )._unsafeUnwrap();
  expect(plan.rows).toEqual([
    {
      record: {
        name: 'Example',
        key: 'first@example.com',
        phones: ['+12025550143', '+12025550144'],
      },
      cells: [],
    },
    {
      record: {
        name: 'Other',
        key: 'second@example.com',
        phones: ['+12025550144', '+12025550143'],
      },
      cells: [],
    },
    { record: { name: 'No number', key: 'third@example.com' }, cells: [] },
  ]);
  expect(plan.columns).toEqual([]);
  expect(plan.ignored).toEqual([]);
  expect(plan.skipped).toBe(0);
  // A number outside its country's ranges is left out like a malformed one,
  // so the server never refuses the person's numbers and drops the row.
  expect(plan.invalidPhones).toBe(4);
  expect(plan.extraPhones).toBe(0);
  expect(plan.invalidCells).toBe(0);
});

it('describes skipped phone numbers apart from values left empty, in the plural they need', () => {
  const phone: DatabaseViewColumn = {
    id: 'phone-property',
    name: 'Phone',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  };
  const twelve = Array.from(
    { length: 12 },
    (_, index) => `+1 202 555 01${String(index + 10)}`
  ).join('; ');
  const plan = planPipelineImport(
    parseDatabaseCsv(
      `Email,Name,Phone\nfirst@example.com,Example,+1 202 555 0144; +1 211 555 0143\n,No email,\n,Also none,\nsecond@example.com,Many,"${twelve}"`
    )._unsafeUnwrap(),
    {
      recordType: 'contact',
      primaryColumnId: 'contact',
      columns: [phone],
      isValidPhoneNumber: isValidE164PhoneNumber,
    }
  )._unsafeUnwrap();
  expect(plan.rows[0].record.phones).toEqual(['+12025550144']);
  expect(plan.rows[1].record.phones).toHaveLength(10);
  expect(pipelineImportSummary(plan, 'contact')).toEqual({
    ready: '2 entries ready to import.',
    notes: [
      'Skips 2 rows without an email.',
      'Skips 1 invalid phone number.',
      'Skips 2 phone numbers past a person’s 10.',
    ],
  });
  expect(
    pipelineImportSummary(
      {
        rows: plan.rows.slice(0, 1),
        columns: ['Stage'],
        ignored: [],
        skipped: 1,
        invalidSystemRows: 1,
        invalidCells: 1,
        invalidPhones: 2,
        extraPhones: 0,
      },
      'company'
    )
  ).toEqual({
    ready: '1 entry ready to import.',
    notes: [
      'Fills Stage.',
      'Skips 1 row without a domain.',
      'Leaves 1 value empty that doesn’t fit its column.',
      'Skips 2 invalid phone numbers.',
      'Skips 1 row with an unsupported Outcome or currency.',
    ],
  });
});

it('unions imported aliases serially and isolates a refused person', async () => {
  const ids = new Map([
    ['first@example.com', 'shared'],
    ['alias@example.com', 'shared'],
    ['gone@example.com', 'removed'],
  ]);
  const first = [
    '+12025550100',
    '+12025550101',
    '+12025550102',
    '+12025550103',
    '+12025550104',
    '+12025550105',
    '+12025550106',
    '+12025550107',
    '+12025550108',
    '+12025550109',
  ];
  const numbers = new Map([
    ['first@example.com', new Set(first)],
    ['alias@example.com', new Set([...first, '+12025550143'])],
    ['gone@example.com', new Set(['+12025550144'])],
  ]);
  const stored = new Map([['shared', new Set(['+12025550145'])]]);
  const writing = new Set<string>();
  await importContactPhones(
    numbers,
    ids,
    async (id, phones) => {
      if (id === 'removed') return false;
      if (writing.has(id))
        throw new Error('Overlapping writes can publish a stale union');
      writing.add(id);
      await Promise.resolve();
      for (const phone of phones) stored.get(id)?.add(phone);
      writing.delete(id);
      return true;
    },
    new AbortController().signal
  );
  expect([...ids]).toEqual([
    ['first@example.com', 'shared'],
    ['alias@example.com', 'shared'],
  ]);
  expect(stored.get('shared')).toEqual(
    new Set([...first, '+12025550143', '+12025550145'])
  );
});

it('stops a phone import on authorization or infrastructure failure', async () => {
  const ids = new Map([['first@example.com', 'person']]);
  await expect(
    importContactPhones(
      new Map([['first@example.com', new Set(['+12025550143'])]]),
      ids,
      async () => {
        throw new Error('Access revoked');
      },
      new AbortController().signal
    )
  ).rejects.toThrow('Access revoked');
});

it('keeps phone columns as pipeline fields before the rollout', () => {
  const column: DatabaseViewColumn = {
    id: 'phone-property',
    name: 'Phone',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  };
  const plan = planPipelineImport(
    parseDatabaseCsv(
      'Email,Phone\nfirst@example.com,+12025550143'
    )._unsafeUnwrap(),
    { recordType: 'contact', primaryColumnId: 'contact', columns: [column] }
  )._unsafeUnwrap();
  expect(plan.rows[0].record.phones).toBeUndefined();
  expect(plan.rows[0].cells).toEqual([
    { column: column.id, value: { type: 'text', value: '+12025550143' } },
  ]);
});

it('stops other phone workers before dispatching another batch after a fatal error', async () => {
  const held = Promise.withResolvers<void>();
  const failure = new Error('Access revoked');
  const ids = new Map([
    ['first@example.com', 'failed'],
    ['second@example.com', 'held'],
  ]);
  const phones = [
    '+12025550100',
    '+12025550101',
    '+12025550102',
    '+12025550103',
    '+12025550104',
    '+12025550105',
    '+12025550106',
    '+12025550107',
    '+12025550108',
    '+12025550109',
    '+12025550110',
  ];
  const stored: string[] = [];
  const imported = importContactPhones(
    new Map([
      ['first@example.com', new Set(['+12025550143'])],
      ['second@example.com', new Set(phones)],
    ]),
    ids,
    async (id, batch) => {
      if (id === 'failed') throw failure;
      await held.promise;
      stored.push(...batch);
      return true;
    },
    new AbortController().signal
  );
  let settled = false;
  const outcome = (async () => {
    try {
      await imported;
    } catch (error) {
      return error;
    } finally {
      settled = true;
    }
  })();
  await setImmediate();
  const settledBeforeDrain = settled;
  held.resolve();
  expect(await outcome).toBe(failure);
  expect(settledBeforeDrain).toBe(false);
  expect(stored).toEqual(phones.slice(0, 10));
});

it('recognizes duplicate phone headers without treating a literal numbered field as a phone', () => {
  const plan = planPipelineImport(
    parseDatabaseCsv(
      'Email,Phone,Phone,Phone 2\nperson@example.com,+12025550143,+12025550144,desk'
    )._unsafeUnwrap(),
    {
      recordType: 'contact',
      primaryColumnId: 'person',
      isValidPhoneNumber: isValidE164PhoneNumber,
      columns: [
        {
          id: 'custom',
          name: 'Phone 2 2',
          dataType: 'STRING',
          isMultiSelect: false,
          options: [],
          writable: true,
        },
      ],
    }
  )._unsafeUnwrap();
  expect(plan.rows[0].record.phones).toEqual(['+12025550143', '+12025550144']);
  expect(plan.rows[0].cells).toEqual([
    { column: 'custom', value: { type: 'text', value: 'desk' } },
  ]);
  expect(plan.invalidCells).toBe(0);
});
