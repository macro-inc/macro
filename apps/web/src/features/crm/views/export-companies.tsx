import { fireAndForget } from '@core/util/fireAndForget';
import type { CrmCompanyEntity } from '@entity';
import { Button, Dialog, Panel } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';
import { useCrmContext } from '../context/crm-context';
import {
  COMPANY_EXPORT_COLUMNS,
  createCrmCsv,
  PEOPLE_EXPORT_COLUMNS,
} from '../core/export';
import type { CrmPerson } from '../core/people';
import { createCrmExport } from '../primitives/export-companies';

export function CrmExport(props: {
  kind: 'companies' | 'people';
  currentView: string;
  onClose: () => void;
  onLoad: (
    scope: 'current' | 'all',
    signal: AbortSignal,
    progress: (count: number) => void
  ) => Promise<{ companies?: CrmCompanyEntity[]; people?: CrmPerson[] }>;
}) {
  const { userEmail: idToEmail, downloadCsv } = useCrmContext();
  const definitions = useCrmContext().createExportDefinitions(
    () => props.kind === 'companies'
  );
  const {
    baseColumns,
    scope,
    setScope,
    selected,
    setSelected,
    rows,
    setRows,
    pending,
    progress,
    error,
    setError,
    columns,
    selectedColumns,
    metadataLoading,
    metadataError,
    filename,
    prepare,
  } = createCrmExport(props, {
    baseColumns:
      props.kind === 'people' ? PEOPLE_EXPORT_COLUMNS : COMPANY_EXPORT_COLUMNS,
    definitions,
    userEmail: idToEmail,
  });
  async function download() {
    const data = rows();
    if (!data || !selectedColumns().length) return;
    const { saved } = await downloadCsv(
      createCrmCsv(selectedColumns(), data),
      filename()
    );
    // Keep the dialog open when the platform save flow is canceled or fails.
    if (saved) props.onClose();
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && props.onClose()}
      class="w-[560px] max-w-[calc(100vw-2rem)]"
    >
      <Panel>
        <Panel.Body>
          <div class="flex max-h-[85vh] flex-col">
            <div class="px-5 pt-5 pb-4">
              <Dialog.Title class="text-base font-semibold">
                Export {props.kind}
              </Dialog.Title>
              <Dialog.Description class="mt-1 text-sm text-ink-muted">
                Choose the records and columns for your CSV. Review the export
                before downloading.
              </Dialog.Description>
            </div>
            <div class="min-h-0 overflow-auto px-5 pb-4 flex flex-col gap-5">
              <fieldset disabled={pending()} class="flex flex-col gap-2">
                <legend class="mb-2 text-xs font-medium text-ink-muted">
                  Records
                </legend>
                <For each={['current', 'all'] as const}>
                  {(value) => (
                    <label class="flex items-start gap-3 rounded-lg bg-hover/50 p-3 text-sm">
                      <input
                        type="radio"
                        name="crm-export-scope"
                        value={value}
                        checked={scope() === value}
                        onChange={() => {
                          setScope(value);
                          setRows(undefined);
                          setError('');
                        }}
                        class="mt-0.5 accent-accent"
                      />
                      <span>
                        <span class="block font-medium">
                          {value === 'current'
                            ? `Current view · ${props.currentView}`
                            : `All ${props.kind} across views`}
                        </span>
                        <span class="mt-1 block text-xs text-ink-muted">
                          {value === 'current'
                            ? 'Includes all matching records, with the current filters and search.'
                            : 'All visible records, once each. Ignores the current filters and search.'}
                        </span>
                      </span>
                    </label>
                  )}
                </For>
              </fieldset>
              <fieldset disabled={pending()} aria-label="Export columns">
                <div class="mb-2 flex items-center justify-between gap-3">
                  <span class="text-xs font-medium text-ink-muted">
                    Columns · {selectedColumns().length} selected
                  </span>
                  <div class="flex gap-2 text-xs">
                    <button
                      type="button"
                      class="text-ink-muted hover:text-ink"
                      onClick={() =>
                        setSelected(columns().map((column) => column.id))
                      }
                    >
                      Select all
                    </button>
                    <span class="text-ink-extra-muted">/</span>
                    <button
                      type="button"
                      class="text-ink-muted hover:text-ink"
                      onClick={() => setSelected([])}
                    >
                      Clear
                    </button>
                  </div>
                </div>
                <div class="grid grid-cols-2 gap-x-3 gap-y-1">
                  <For each={baseColumns}>
                    {(column) => (
                      <label class="flex min-w-0 items-center gap-2 rounded-md px-2 py-1.5 text-sm hover:bg-hover">
                        <input
                          type="checkbox"
                          class="accent-accent"
                          checked={selected().includes(column.id)}
                          onChange={(event) =>
                            setSelected((current) =>
                              event.currentTarget.checked
                                ? [...current, column.id]
                                : current.filter((id) => id !== column.id)
                            )
                          }
                        />
                        <span class="truncate" title={column.label}>
                          {column.label}
                        </span>
                      </label>
                    )}
                  </For>
                </div>
                <Show when={columns().length > baseColumns.length}>
                  <details class="mt-3 rounded-lg bg-hover/40 px-3 py-2">
                    <summary class="text-xs font-medium text-ink-muted">
                      Additional properties ·{' '}
                      {columns().length - baseColumns.length}
                    </summary>
                    <div class="mt-2 grid grid-cols-2 gap-x-3 gap-y-1">
                      <For each={columns().slice(baseColumns.length)}>
                        {(column) => (
                          <label class="flex min-w-0 items-center gap-2 rounded-md px-2 py-1.5 text-sm hover:bg-hover">
                            <input
                              type="checkbox"
                              class="accent-accent"
                              checked={selected().includes(column.id)}
                              onChange={(event) =>
                                setSelected((current) =>
                                  event.currentTarget.checked
                                    ? [...current, column.id]
                                    : current.filter((id) => id !== column.id)
                                )
                              }
                            />
                            <span class="truncate" title={column.label}>
                              {column.label}
                            </span>
                          </label>
                        )}
                      </For>
                    </div>
                  </details>
                </Show>
                <Show when={metadataLoading()}>
                  <Skeleton.Root
                    label="Loading property columns"
                    class="mt-2 flex flex-col"
                  >
                    <For each={[120, 96, 140]}>
                      {(width) => (
                        <span class="flex h-7 items-center gap-2">
                          <Skeleton.Box radius="sm" class="size-4" />
                          <Skeleton.Line size="sm" width={width} />
                        </span>
                      )}
                    </For>
                  </Skeleton.Root>
                </Show>
                <Show when={metadataError()}>
                  <p role="alert" class="mt-2 text-sm text-failure">
                    Could not load CRM properties. Close and reopen Export to
                    retry.
                  </p>
                </Show>
              </fieldset>
              <Show when={rows()}>
                {(data) => (
                  <div class="flex flex-col gap-2">
                    <p role="status" class="text-sm font-medium">
                      {data().length.toLocaleString()} {props.kind} ·{' '}
                      {selectedColumns().length} columns
                    </p>
                    <Show
                      when={data().length}
                      fallback={
                        <p class="text-xs text-ink-muted">
                          No records match. The CSV will contain column headers
                          only.
                        </p>
                      }
                    >
                      <div class="overflow-x-auto rounded-lg bg-hover/40 p-2">
                        <table
                          class="w-full text-left text-xs"
                          aria-label="Export preview"
                        >
                          <thead>
                            <tr>
                              <For each={selectedColumns()}>
                                {(column) => (
                                  <th class="whitespace-nowrap px-2 py-2 font-medium text-ink-muted">
                                    {column.label}
                                  </th>
                                )}
                              </For>
                            </tr>
                          </thead>
                          <tbody>
                            <For each={data().slice(0, 3)}>
                              {(record) => (
                                <tr>
                                  <For each={selectedColumns()}>
                                    {(column) => (
                                      <td
                                        class="max-w-40 truncate px-2 py-1.5"
                                        title={String(record[column.id] ?? '')}
                                      >
                                        {String(record[column.id] ?? '')}
                                      </td>
                                    )}
                                  </For>
                                </tr>
                              )}
                            </For>
                          </tbody>
                        </table>
                      </div>
                      <p class="text-xs text-ink-muted">
                        Preview of the first {Math.min(3, data().length)}{' '}
                        records. Dates retain their original timestamps.
                      </p>
                    </Show>
                  </div>
                )}
              </Show>
              <Show when={pending()}>
                <p role="status" class="text-sm text-ink-muted">
                  Preparing all records…{' '}
                  {progress() ? `${progress().toLocaleString()} loaded` : ''}
                </p>
              </Show>
              <Show when={error()}>
                <p role="alert" class="text-sm text-failure">
                  {error()}
                </p>
              </Show>
            </div>
            <div class="flex items-center gap-3 border-t border-edge-muted px-5 py-4">
              <span
                class="mr-auto min-w-0 truncate text-xs text-ink-muted"
                title={filename()}
              >
                {filename()}
              </span>
              <Button variant="ghost" onClick={props.onClose}>
                Cancel
              </Button>
              <Button
                variant="secondary"
                disabled={
                  pending() ||
                  !selectedColumns().length ||
                  metadataLoading() ||
                  metadataError()
                }
                onClick={() =>
                  fireAndForget(rows() ? download() : prepare(), 'crm')
                }
              >
                {pending()
                  ? 'Preparing…'
                  : rows()
                    ? 'Download CSV'
                    : 'Prepare export'}
              </Button>
            </div>
          </div>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
