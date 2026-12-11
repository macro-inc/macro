import { type PluralKey, t } from '@app/lib/i18n';
import type { CellWrite } from '@core/database-sql/generated/types';
import { emailToMacroId, isMacroId, macroIdToEmail } from '@core/user/macroId';
import { err, ok, type Result } from 'neverthrow';
import { match } from 'ts-pattern';
import { cellValue } from '../../database/core/cell-ops';
import {
  type DatabaseCsv,
  encodeDatabaseCsv,
  exportedValue,
} from '../../database/core/csv';
import type {
  DatabaseCellValue,
  DatabaseViewColumn,
} from '../../database/core/database-view';
import { companyDomainOf } from './company';
import { importedText } from './import-companies';
import type { Pipeline, PipelineRecordType } from './pipeline';
import { runConcurrently } from './run-concurrently';

/** The company or contact a pipeline row is for: its name, and its domain or email. */
export type PipelineCsvRecord = {
  name: string;
  key: string;
  phones?: string[];
};

export type PipelineCsvRow = {
  cells: Record<string, DatabaseCellValue>;
};

/** A CSV row to add: the record it is for and the cells it starts with. */
type PipelineImportRow = {
  record: PipelineCsvRecord;
  cells: CellWrite[];
};

export type PipelineImportPlan = {
  rows: PipelineImportRow[];
  /** Pipeline columns the CSV fills. */
  columns: string[];
  /** CSV headers that match no column the import can write. */
  ignored: string[];
  /** Rows without a usable domain or email. */
  skipped: number;
  /** Rows refused because Outcome or currency is unsupported. */
  invalidSystemRows: number;
  /** Values left empty in accepted rows because they do not fit their column. */
  invalidCells: number;
  /** Phone numbers in accepted rows that are not valid numbers. */
  invalidPhones: number;
  /** Valid phone numbers past the most a person can hold. */
  extraPhones: number;
};

export type PipelineImportFailure =
  | { kind: 'no-record-column'; recordType: PipelineRecordType }
  | { kind: 'no-rows' }
  | { kind: 'invalid-system-values' };

/** The record columns of a pipeline CSV, before the pipeline's own columns. */
function pipelineRecordHeaders(
  recordType: PipelineRecordType
): [name: string, key: string] {
  return recordType === 'company'
    ? ['Company', 'Domain']
    : ['Contact', 'Email'];
}

const NAME_HEADERS = {
  company: ['company', 'name', 'company name'],
  contact: ['contact', 'name', 'contact name'],
};
const KEY_HEADERS = {
  company: ['domain', 'domains', 'website'],
  contact: ['email', 'email address'],
};
const MAX_CONTACT_PHONES = 10;
const PHONE_HEADERS = new Set([
  'phone',
  'phone number',
  'mobile',
  'mobile phone',
  'work phone',
  'telephone',
]);

/** Mirror the server's validation (shape, then the phone field's validity rule) for the CSV preview; writes validate again. */
function importedPhones(
  values: string[],
  isValidPhoneNumber: (e164: string) => boolean
): {
  phones: string[];
  invalidPhones: number;
  extraPhones: number;
} {
  const phones = new Set<string>();
  let invalidPhones = 0;
  let extraPhones = 0;
  for (const cell of values) {
    for (const part of cell.split(/[;,]/)) {
      const text = importedText(part);
      if (!text) continue;
      const match =
        text.length <= 128 && /^(?:\+|00)([0-9 \u00a0().-]+)$/.exec(text);
      const digits = match ? match[1].replace(/[^0-9]/g, '') : '';
      if (
        !/^[1-9][0-9]{6,14}$/.test(digits) ||
        !isValidPhoneNumber(`+${digits}`)
      ) {
        invalidPhones++;
        continue;
      }
      if (phones.size === MAX_CONTACT_PHONES && !phones.has(`+${digits}`)) {
        extraPhones++;
        continue;
      }
      phones.add(`+${digits}`);
    }
  }
  return { phones: [...phones], invalidPhones, extraPhones };
}

const EMAIL = /^[^@\s]+@[^@\s]+\.[^@\s]+$/;

const isPersonColumn = (column: DatabaseViewColumn) =>
  column.dataType === 'ENTITY' && column.specificEntityType === 'USER';

/** A grid value's entries: one for a single value, the list for a multi-valued cell. */
function entries(
  column: DatabaseViewColumn,
  value: DatabaseCellValue
): string[] {
  if (value === null || value === '') return [];
  if (!column.isMultiSelect) return [String(value)];
  try {
    const list: unknown = JSON.parse(String(value));
    return Array.isArray(list) ? list.map(String) : [String(value)];
  } catch {
    return [String(value)];
  }
}

/** People leave as emails, which other teams can match; other cells as a table export writes them. */
function exportedCell(column: DatabaseViewColumn, value: DatabaseCellValue) {
  return isPersonColumn(column)
    ? entries(column, value)
        .map((id) => (isMacroId(id) ? macroIdToEmail(id) : id))
        .join(', ')
    : exportedValue(column, value);
}

/** A pipeline as CSV: the record's name and key, if it tracks one, then every other column. */
export function encodePipelineCsv(input: {
  recordType: Pipeline['recordType'];
  columns: readonly DatabaseViewColumn[];
  primaryColumnId: string;
  rows: readonly PipelineCsvRow[];
  record(id: string): PipelineCsvRecord | undefined;
}): string {
  const { recordType } = input;
  // A generic pipeline's primary column is plain text, exported like the rest.
  const columns = recordType
    ? input.columns.filter((column) => column.id !== input.primaryColumnId)
    : input.columns;
  return encodeDatabaseCsv(
    [
      ...(recordType ? pipelineRecordHeaders(recordType) : []),
      ...columns.map((column) => column.name),
    ],
    input.rows.map((row) => {
      const id = row.cells[input.primaryColumnId];
      const record = typeof id === 'string' ? input.record(id) : undefined;
      return [
        ...(recordType ? [record?.name ?? '', record?.key ?? ''] : []),
        ...columns.map((column) =>
          exportedCell(column, row.cells[column.id] ?? null)
        ),
      ];
    })
  );
}

/**
 * Columns an import fills: writable, stored, and holding values that carry
 * across teams. References to records and other entities hold ids that a
 * different workspace would not have.
 */
function importable(column: DatabaseViewColumn, primaryColumnId: string) {
  return (
    column.id !== primaryColumnId &&
    column.writable &&
    !column.formula &&
    !column.relation &&
    (column.dataType !== 'ENTITY' || isPersonColumn(column))
  );
}

/** A date cell's stored instant, from a day or any date the browser reads. */
function importedDate(text: string): string | undefined {
  if (/^\d{4}-\d{2}-\d{2}$/.test(text)) return text;
  const time = Date.parse(text);
  return Number.isNaN(time) ? undefined : new Date(time).toISOString();
}

/**
 * CSV text as the grid value `cellValue` writes, or undefined when it does
 * not fit the column. The service refuses a whole batch over one bad value,
 * so dates, date ranges, links, and people are checked here.
 */
function gridValue(
  column: DatabaseViewColumn,
  text: string
): DatabaseCellValue | undefined {
  if (column.dataType === 'DATE') return importedDate(text);
  if (column.dataType === 'DATE_RANGE')
    return cellValue(column, text).isOk() ? text : undefined;
  if (column.dataType === 'LINK')
    return /^https?:\/\/\S+$/i.test(text) ? text : undefined;
  if (!column.isMultiSelect && !isPersonColumn(column)) return text;
  const values = text
    .split(',')
    .map((value) => value.trim())
    .filter(Boolean)
    .map((value) =>
      isPersonColumn(column) && !isMacroId(value)
        ? emailToMacroId(value.toLowerCase())
        : value
    );
  if (values.some((value) => value === undefined)) return undefined;
  return column.isMultiSelect ? JSON.stringify(values) : (values[0] ?? '');
}

function recordKey(recordType: PipelineRecordType, text: string) {
  if (recordType === 'company')
    return text
      .split(/[;,\s]+/)
      .map(companyDomainOf)
      .find((domain) => domain !== undefined);
  const email = text.toLowerCase();
  return EMAIL.test(email) ? email : undefined;
}

/**
 * The rows a CSV adds to a pipeline: each names its company by domain or its
 * contact by email, and fills the pipeline columns its other headers name.
 * Ordinary invalid values are left empty; unsupported system values refuse the row.
 */
export function planPipelineImport(
  csv: DatabaseCsv,
  pipeline: {
    recordType: PipelineRecordType;
    columns: readonly DatabaseViewColumn[];
    primaryColumnId: string;
    /**
     * The phone field's rule, given while phone numbers are on: phone headers
     * then fill the person's numbers. Callers load it for an import, keeping
     * libphonenumber-js out of the chunks that bundle this module.
     */
    isValidPhoneNumber?: (e164: string) => boolean;
  }
): Result<PipelineImportPlan, PipelineImportFailure> {
  const { recordType, primaryColumnId } = pipeline;
  const header = (names: string[]) =>
    csv.columns.findIndex((name) => names.includes(name.trim().toLowerCase()));
  const keyIndex = header(KEY_HEADERS[recordType]);
  if (keyIndex < 0) return err({ kind: 'no-record-column', recordType });
  const nameIndex = header(NAME_HEADERS[recordType]);
  const { isValidPhoneNumber } = pipeline;
  const phoneColumns = new Set(
    (csv.originalColumns ?? csv.columns).flatMap((name, index) =>
      isValidPhoneNumber &&
      recordType === 'contact' &&
      PHONE_HEADERS.has(name.trim().toLowerCase())
        ? [index]
        : []
    )
  );
  const targets = csv.columns.map((name, index) =>
    index === keyIndex || index === nameIndex || phoneColumns.has(index)
      ? undefined
      : pipeline.columns.find(
          (column) =>
            importable(column, primaryColumnId) &&
            column.name.trim().toLowerCase() === name.trim().toLowerCase()
        )
  );
  let skipped = 0;
  let refusedSystemRows = 0;
  let invalidCells = 0;
  let invalidPhones = 0;
  let extraPhones = 0;
  const rows: PipelineImportRow[] = [];
  for (const values of csv.rows) {
    const key = recordKey(recordType, importedText(values[keyIndex]));
    if (!key) {
      skipped++;
      continue;
    }
    const imported = isValidPhoneNumber
      ? importedPhones(
          [...phoneColumns].map((index) => values[index] ?? ''),
          isValidPhoneNumber
        )
      : { phones: [], invalidPhones: 0, extraPhones: 0 };
    const cells: CellWrite[] = [];
    let rowInvalidCells = 0;
    let invalidSystemField = false;
    targets.forEach((column, index) => {
      const text = importedText(values[index]);
      if (!column || !text) return;
      if (
        column.fixedOptions &&
        !column.options.some(
          (option) => option.label.toLowerCase() === text.toLowerCase()
        )
      ) {
        invalidSystemField = true;
        return;
      }
      const value = gridValue(column, text);
      if (value === undefined) {
        rowInvalidCells++;
        return;
      }
      cellValue(column, value).match(
        (written) => cells.push({ column: column.id, value: written }),
        () => rowInvalidCells++
      );
    });
    if (invalidSystemField) {
      refusedSystemRows++;
      continue;
    }
    invalidCells += rowInvalidCells;
    invalidPhones += imported.invalidPhones;
    extraPhones += imported.extraPhones;
    rows.push({
      record: {
        name: (nameIndex >= 0 && importedText(values[nameIndex])) || key,
        key,
        ...(imported.phones.length ? { phones: imported.phones } : {}),
      },
      cells,
    });
  }
  if (!rows.length)
    return err({
      kind: refusedSystemRows ? 'invalid-system-values' : 'no-rows',
    });
  return ok({
    rows,
    columns: targets.flatMap((column) => (column ? [column.name] : [])),
    ignored: csv.columns.filter(
      (_, index) =>
        index !== keyIndex &&
        index !== nameIndex &&
        !phoneColumns.has(index) &&
        !targets[index]
    ),
    skipped,
    invalidSystemRows: refusedSystemRows,
    invalidCells,
    invalidPhones,
    extraPhones,
  });
}

export function pipelineImportMessage(failure: PipelineImportFailure): string {
  return match(failure)
    .with({ kind: 'no-record-column', recordType: 'company' }, () =>
      t('crm.pipelineImportNoDomainColumn')
    )
    .with({ kind: 'no-record-column', recordType: 'contact' }, () =>
      t('crm.pipelineImportNoEmailColumn')
    )
    .with({ kind: 'no-rows' }, () => t('crm.pipelineImportNoRows'))
    .with({ kind: 'invalid-system-values' }, () =>
      t('crm.pipelineImportUnsupportedValues')
    )
    .exhaustive();
}

/** The import preview: how many entries are ready, then what it fills and leaves out. */
export function pipelineImportSummary(
  plan: PipelineImportPlan,
  recordType: PipelineRecordType
): { ready: string; notes: string[] } {
  const counted = (key: PluralKey, count: number) =>
    count ? [t(key, { count })] : [];
  return {
    ready: t('crm.pipelineImportReady', { count: plan.rows.length }),
    notes: [
      ...(plan.columns.length
        ? [t('crm.pipelineImportFills', { columns: plan.columns.join(', ') })]
        : []),
      ...(plan.ignored.length
        ? [
            t('crm.pipelineImportIgnored', {
              columns: plan.ignored.join(', '),
            }),
          ]
        : []),
      ...counted(
        recordType === 'company'
          ? 'crm.pipelineImportNoDomain'
          : 'crm.pipelineImportNoEmail',
        plan.skipped
      ),
      ...counted('crm.pipelineImportInvalidCells', plan.invalidCells),
      ...counted('crm.pipelineImportInvalidPhones', plan.invalidPhones),
      ...counted('crm.pipelineImportExtraPhones', plan.extraPhones),
      ...counted('crm.pipelineImportUnsupportedRows', plan.invalidSystemRows),
    ],
  };
}

/** The cell naming the company or contact a new pipeline row is for. */
export function pipelineRecordCell(
  pipeline: Pick<Pipeline, 'recordType' | 'primaryColumnId'>,
  id: string
): CellWrite {
  return {
    column: pipeline.primaryColumnId,
    value: {
      type: 'entities',
      value: [
        {
          entityType: pipeline.recordType === 'company' ? 'COMPANY' : 'CONTACT',
          entityId: id,
        },
      ],
    },
  };
}

/** Company fields that pipeline rows hold now, rather than companies. */
const COMPANY_PIPELINE_FIELDS = [
  'stage',
  'outcome',
  'owner',
  'revenue',
  'revenue currency',
  'amount',
  'amount currency',
];

/**
 * The part of a companies CSV that belongs on pipeline rows: the rows with a
 * stage, outcome, owner, amount or currency value, and which headers have one.
 * Undefined when no row has any.
 */
export function companyPipelineCsv(
  csv: DatabaseCsv
): { csv: DatabaseCsv; fields: string[] } | undefined {
  const fields = csv.columns.flatMap((name, index) =>
    COMPANY_PIPELINE_FIELDS.includes(name.trim().toLowerCase()) &&
    csv.rows.some((row) => importedText(row[index]))
      ? [index]
      : []
  );
  const rows = csv.rows.filter((row) =>
    fields.some((index) => importedText(row[index]))
  );
  if (!rows.length) return undefined;
  return {
    csv: { ...csv, rows },
    fields: fields.map((index) => csv.columns[index].trim()),
  };
}

/** An import write was refused and the user can correct its values. */
export class PipelineImportRefusal extends Error {}

/** Append each person's imported union once, even when several email aliases resolve to it. */
export async function importContactPhones(
  numbers: ReadonlyMap<string, ReadonlySet<string>>,
  ids: Map<string, string>,
  append: (id: string, phones: string[]) => Promise<boolean>,
  signal: AbortSignal
): Promise<void> {
  const byContact = new Map<string, Set<string>>();
  for (const [key, id] of ids) {
    const held = byContact.get(id) ?? new Set<string>();
    for (const phone of numbers.get(key) ?? []) held.add(phone);
    byContact.set(id, held);
  }
  const stopped = new AbortController();
  const cancel = () => stopped.abort(signal.reason);
  signal.addEventListener('abort', cancel, { once: true });
  if (signal.aborted) cancel();
  try {
    await runConcurrently([...byContact], 4, async ([id, held]) => {
      try {
        const phones = [...held];
        // Serialize each person's batches and stop dispatching after any fatal refusal.
        for (let start = 0; start < phones.length; start += 10) {
          stopped.signal.throwIfAborted();
          if (!(await append(id, phones.slice(start, start + 10)))) {
            for (const [key, contactId] of ids)
              if (contactId === id) ids.delete(key);
            return;
          }
        }
      } catch (error) {
        stopped.abort(error);
        // Drain dispatched writes before a retry can publish newer numbers.
      }
    });
    stopped.signal.throwIfAborted();
  } finally {
    signal.removeEventListener('abort', cancel);
  }
}
