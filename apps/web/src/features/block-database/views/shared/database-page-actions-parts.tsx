import { fireAndForget } from '@core/util/fireAndForget';
import { downloadFile } from '@filesystem/download';
import type { DatabaseDetail } from '@service-storage/generated/schemas/databaseDetail';
import type { ImportTable } from '@service-storage/generated/schemas/importTable';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { DeleteDialog } from '@ui/components/DeleteDialog';
import { errAsync, ResultAsync } from 'neverthrow';
import { createSignal, Show } from 'solid-js';
import { toast } from '../../../../lib/core/component/Toast/Toast';
import { CsvImportDialog } from '../../../database/components/csv-import-dialog';
import {
  type DatabaseCsv,
  type DatabaseCsvFailure,
  databaseCsvMessage,
  MAX_CSV_BYTES,
  parseDatabaseCsv,
} from '../../../database/core/csv';
import { isDatabaseNameTaken } from '../../../database/core/property-creation';
import {
  type DatabaseEntityFailure,
  databaseEntityMessage,
} from '../../../database/core/write-failure';
import { WebhooksDialog } from '../../component/WebhooksDialog';
import {
  exportDatabaseTableCsv,
  importDatabaseTable,
} from '../../queries/transfer';

/** The items every entity's "…" menu offers, supplied by the host. */
export type DatabaseEntityActions = {
  favorited: boolean;
  onToggleFavorite: () => void;
  onCopyLink: () => void | boolean | Promise<void | boolean>;
  onCopyId: () => void | boolean | Promise<void | boolean>;
  /** Whether a copy is being made; Duplicate waits for it. */
  duplicating: boolean;
  /** Copy the database into a new one the viewer owns, and open it. */
  onDuplicate: () => void;
  /** Present for the owner, who alone may file it in a folder. */
  onMoveToFolder?: () => void;
};

/** A CSV that cannot become a table, or a file that could not be read at all. */
type CsvImportFailure = DatabaseCsvFailure | { kind: 'unreadable' };

/**
 * The database's file actions (Import CSV, Webhooks, Download current table
 * as CSV, Delete) and the dialogs they open. Each view lists the actions it
 * offers and renders `FileInput` and `Dialogs` once.
 */
export function createDatabasePageActions(props: {
  detail: DatabaseDetail;
  table?: TableDetail;
  onImported: (tableId: string) => void;
  onDelete: () => ResultAsync<void, DatabaseEntityFailure>;
  /** Where focus returns when an import or webhooks dialog closes. */
  returnFocus: () => HTMLElement | undefined;
}) {
  const [exporting, setExporting] = createSignal(false);
  const [reading, setReading] = createSignal(false);
  const [confirmDelete, setConfirmDelete] = createSignal(false);
  const [deleting, setDeleting] = createSignal(false);
  const [deleteError, setDeleteError] = createSignal('');
  const [draft, setDraft] = createSignal<{ data: DatabaseCsv; name: string }>();
  const [webhooksOpen, setWebhooksOpen] = createSignal(false);
  let fileInput: HTMLInputElement | undefined;
  const editable = () =>
    props.detail.grant === 'edit' || props.detail.grant === 'owner';
  const owner = () => props.detail.grant === 'owner';
  async function selectFile(file: File | undefined) {
    if (!file || reading()) return;
    setReading(true);
    const read =
      file.size > MAX_CSV_BYTES
        ? errAsync<string, CsvImportFailure>({ kind: 'too-large' })
        : ResultAsync.fromPromise(
            file.text(),
            (): CsvImportFailure => ({ kind: 'unreadable' })
          );
    const parsed = await read.andThen(parseDatabaseCsv);
    setReading(false);
    if (fileInput) fileInput.value = '';
    parsed.match(
      (data) => setDraft({ data, name: importedTableName(file.name) }),
      (failure) =>
        toast.failure(
          failure.kind === 'unreadable'
            ? 'Could not read this file.'
            : databaseCsvMessage(failure)
        )
    );
  }
  function importedTableName(fileName: string) {
    const base =
      fileName
        .replace(/\.csv$/i, '')
        .trim()
        .slice(0, 190) || 'Imported table';
    const names = props.detail.tables.map((table) => table.table.name);
    let name = base;
    let suffix = 2;
    while (isDatabaseNameTaken(name, names)) name = `${base} ${suffix++}`;
    return name;
  }
  async function exportCsv() {
    const table = props.table;
    if (exporting() || !table) return;
    setExporting(true);
    const exported = await exportDatabaseTableCsv(props.detail, table);
    setExporting(false);
    exported.match(
      (blob) =>
        fireAndForget(
          downloadFile(blob, `${table.table.name}.csv`),
          'database-page-actions'
        ),
      (failure) =>
        toast.failure(
          failure.kind === 'too-large'
            ? 'This table is too large for CSV export.'
            : 'Could not export this table.'
        )
    );
  }
  function importFile(request: ImportTable) {
    return importDatabaseTable(props.detail.database.id, request).map(
      (table) => {
        props.onImported(table.id);
        toast.success('CSV imported');
      }
    );
  }
  async function removeDatabase() {
    if (deleting() || !owner()) return;
    setDeleting(true);
    setDeleteError('');
    const deleted = await props.onDelete();
    setDeleting(false);
    deleted.match(
      () => setConfirmDelete(false),
      (failure) => setDeleteError(databaseEntityMessage(failure, 'delete'))
    );
  }

  /** The hidden file picker Import CSV opens. */
  function FileInput() {
    return (
      <Show when={editable()}>
        <input
          ref={fileInput}
          type="file"
          accept=".csv,text/csv"
          class="hidden"
          aria-label="Choose CSV file"
          onChange={(event) =>
            fireAndForget(
              selectFile(event.currentTarget.files?.[0]),
              'database-page-actions'
            )
          }
        />
      </Show>
    );
  }

  function Dialogs() {
    return (
      <>
        <Show when={draft()}>
          {(value) => (
            <CsvImportDialog
              data={value().data}
              initialName={value().name}
              onImport={importFile}
              onClose={() => setDraft(undefined)}
              returnFocus={props.returnFocus()}
            />
          )}
        </Show>
        <Show when={webhooksOpen() && props.table}>
          {(table) => (
            <Show
              keyed
              when={`${props.detail.database.id}:${table().table.id}`}
            >
              <WebhooksDialog
                databaseId={props.detail.database.id}
                table={table()}
                onClose={() => setWebhooksOpen(false)}
                returnFocus={props.returnFocus()}
              />
            </Show>
          )}
        </Show>
        <DeleteDialog
          open={confirmDelete()}
          onOpenChange={setConfirmDelete}
          title="Delete database?"
          pending={deleting()}
          onDelete={() =>
            fireAndForget(removeDatabase(), 'database-page-actions')
          }
          body={
            <>
              <p>
                “{props.detail.database.name}” and its tables and views will be
                moved to Trash.
              </p>
              <Show when={deleteError()}>
                <p role="alert" class="mt-2 text-failure-ink">
                  {deleteError()}
                </p>
              </Show>
            </>
          }
        />
      </>
    );
  }

  return {
    editable,
    owner,
    reading,
    exporting,
    confirmingDelete: confirmDelete,
    /** Open the file picker; the chosen CSV opens the import dialog. */
    chooseCsv: () => fileInput?.click(),
    openWebhooks: () => setWebhooksOpen(true),
    exportCsv: () => fireAndForget(exportCsv(), 'database-page-actions'),
    requestDelete: () => {
      setDeleteError('');
      setConfirmDelete(true);
    },
    FileInput,
    Dialogs,
  };
}
