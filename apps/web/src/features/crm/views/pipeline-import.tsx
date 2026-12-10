import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Dialog, Panel } from '@ui';
import { For, Show } from 'solid-js';
import { PipelineImportFailures } from '../components/pipeline-import-failures';
import { useCrmContext } from '../context/crm-context';
import type { PipelineTransfer } from '../context/pipelines';
import type { TrackedPipeline } from '../core/pipeline';
import { pipelineImportSummary } from '../core/pipeline-csv';
import { createPipelineImport } from '../primitives/pipeline-transfer';

export function PipelineImport(props: {
  pipeline: TrackedPipeline;
  transfer: PipelineTransfer;
  onClose: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const { plan, error, reading, pending, resolved, result, read, run } =
    createPipelineImport(
      props.pipeline,
      props.transfer,
      useCrmContext().phoneNumbers
    );
  const companies = () => props.pipeline.recordType === 'company';
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !pending() && props.onClose()}
      onCloseAutoFocus={props.onCloseAutoFocus}
      class="w-112 max-w-[calc(100vw-2rem)]"
    >
      <Panel>
        <Panel.Body>
          <div class="flex flex-col gap-4 p-5">
            <Dialog.Title class="text-base font-semibold">
              {t('crm.pipelineImportTitle', {
                pipeline: props.pipeline.name,
              })}
            </Dialog.Title>
            <Dialog.Description class="text-sm text-ink-muted">
              {companies()
                ? t('crm.pipelineImportCompaniesDescription')
                : t('crm.pipelineImportContactsDescription')}
            </Dialog.Description>
            <input
              aria-label={t('crm.pipelineImportFile')}
              type="file"
              accept=".csv,text/csv"
              disabled={reading() || pending()}
              onChange={(e) =>
                fireAndForget(read(e.currentTarget.files?.[0]), 'crm')
              }
              class="text-sm"
            />
            <Show when={plan()}>
              {(current) => {
                const summary = () =>
                  pipelineImportSummary(current(), props.pipeline.recordType);
                return (
                  <div class="flex flex-col gap-1 text-sm">
                    <p>{summary().ready}</p>
                    <For each={summary().notes}>
                      {(note) => <p class="text-ink-muted">{note}</p>}
                    </For>
                  </div>
                );
              }}
            </Show>
            <Show when={result()}>
              {(done) => (
                <p role="status" class="text-sm">
                  {[
                    t('crm.pipelineImportAdded', { count: done().added }),
                    ...(done().present
                      ? [
                          t('crm.pipelineImportPresent', {
                            count: done().present,
                          }),
                        ]
                      : []),
                    ...(done().unresolved
                      ? [
                          t(
                            companies()
                              ? 'crm.pipelineImportUnresolvedCompanies'
                              : 'crm.pipelineImportUnresolvedContacts',
                            { count: done().unresolved }
                          ),
                        ]
                      : []),
                  ].join(' ')}
                </p>
              )}
            </Show>
            <PipelineImportFailures
              addLabel={
                props.pipeline.recordType === 'company'
                  ? 'Add deal'
                  : 'Add contact'
              }
              failures={result()?.invalid}
            />
            <Show when={error()}>
              <p role="alert" class="text-sm text-failure">
                {error()}
              </p>
            </Show>
            <div class="flex justify-end gap-2">
              <Button
                variant="ghost"
                disabled={pending()}
                onClick={props.onClose}
              >
                {t('common.close')}
              </Button>
              <Button
                variant="secondary"
                disabled={reading() || pending() || !plan()}
                onClick={() => fireAndForget(run(), 'crm')}
              >
                {pending()
                  ? t(
                      companies()
                        ? 'crm.pipelineImportCompaniesMatched'
                        : 'crm.pipelineImportContactsMatched',
                      { count: resolved() }
                    )
                  : reading()
                    ? t('crm.pipelineImportReading')
                    : t('crm.pipelineImportRun')}
              </Button>
            </div>
          </div>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
