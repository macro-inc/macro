import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import { ActionDialogShell } from '@ui/components/ActionDialogShell';
import { Button } from '@ui/components/Button';
import { DeleteDialog } from '@ui/components/DeleteDialog';
import { Dialog } from '@ui/components/Dialog';
import { Dropdown } from '@ui/components/Dropdown';
import { Input } from '@ui/components/Input';
import { createSignal, type JSX, Show } from 'solid-js';
import { returnFocusTo } from '../components/return-focus';
import type {
  PipelineEditor,
  PipelineSharing,
  PipelinesSource,
  PipelineTransfer,
} from '../context/pipelines';
import {
  canAddPipelineEntries,
  isTrackedPipeline,
  type Pipeline,
} from '../core/pipeline';
import { createPipelineExport } from '../primitives/pipeline-transfer';
import { PipelineImport } from './pipeline-import';

/** A pipeline's page: its name, sharing and actions above its one table. */
export function PipelineView(props: {
  pipeline: Pipeline;
  source: PipelinesSource;
  /** False only on a proven CRM denial. */
  crmAccessAllowed: boolean;
  navigation?: JSX.Element;
  Editor: PipelineEditor;
  Sharing: PipelineSharing;
  /** Resolves to whether the link was copied; the copy button checks in place. */
  onCopyLink(): Promise<boolean>;
  /** After the pipeline moves to trash, leave its page. */
  onTrashed(): void;
  onOpenRecord?(
    record: { type: 'company' | 'contact'; id: string },
    event?: MouseEvent | KeyboardEvent
  ): void;
  /** CSV export and import of the pipeline's entries, when the host offers them. */
  transfer?: {
    source: PipelineTransfer;
    downloadCsv(content: string, filename: string): Promise<{ saved: boolean }>;
  };
}) {
  const [pending, setPending] = createSignal(false);
  const [importing, setImporting] = createSignal(false);
  const [error, setError] = createSignal('');
  const [deleting, setDeleting] = createSignal(false);
  const [actionsOpen, setActionsOpen] = createSignal(false);
  const [renaming, setRenaming] = createSignal(false);
  const [name, setName] = createSignal('');
  let title: HTMLSpanElement | undefined;
  let mobileNameInput: HTMLInputElement | undefined;
  let actionsButton: HTMLButtonElement | undefined;
  const panel = useSplitPanel();
  // The menu item or sheet button that opened a dialog is gone when it closes.
  // Trash also takes the page away, leaving the split; touch moves no focus.
  const returnFocus = returnFocusTo(
    () => actionsButton,
    () => (isTouchDevice() ? undefined : panel?.panelRef())
  );
  const canEdit = () => ['owner', 'edit'].includes(props.pipeline.grant);
  const isOwner = () => props.pipeline.grant === 'owner';
  const tracked = () =>
    isTrackedPipeline(props.pipeline) ? props.pipeline : undefined;
  const canImport = () =>
    !!tracked() &&
    canAddPipelineEntries(props.pipeline, props.crmAccessAllowed);
  // A host supplies one transfer for the page's lifetime.
  const transfer = props.transfer;
  const exporter =
    transfer &&
    createPipelineExport(
      () => props.pipeline,
      transfer.source,
      transfer.downloadCsv
    );
  const exportCsv = async () => {
    setError('');
    if ((await exporter?.run()) === 'failed')
      setError('Could not export this pipeline. Please try again.');
  };
  async function save(action: () => Promise<void>) {
    if (pending()) return false;
    setPending(true);
    setError('');
    try {
      await action();
      return true;
    } catch {
      setError('Could not save this change. Please try again.');
      return false;
    } finally {
      setPending(false);
    }
  }
  const editTitle = () => {
    const input = title?.querySelector('input');
    input?.focus();
    input?.select();
  };
  const openActions = () => {
    setName(props.pipeline.name);
    setError('');
    setRenaming(false);
    setActionsOpen(true);
  };
  const startRenaming = () => {
    setRenaming(true);
    queueMicrotask(() => {
      mobileNameInput?.focus();
      mobileNameInput?.select();
    });
  };
  const rename = async (event: SubmitEvent) => {
    event.preventDefault();
    const nextName = name().trim();
    if (!canEdit() || !nextName || nextName === props.pipeline.name) return;
    if (await save(() => props.source.rename(props.pipeline.id, nextName))) {
      setActionsOpen(false);
    }
  };
  return (
    <div class="flex min-h-0 min-w-0 flex-1 flex-col touch:pt-(--mobile-content-inset-top) touch:pb-[max(var(--safe-bottom,0px),var(--mobile-content-inset-bottom,0px))] touch:[&>*]:[--mobile-content-inset-top:0px]">
      <Show when={!isTouchDevice()}>
        <div class="flex h-12 min-w-0 shrink-0 items-center gap-2 px-4">
          {props.navigation}
          <Show
            when={canEdit()}
            fallback={
              <ViewSidebar.Title caret={false} class="px-1">
                {props.pipeline.name}
              </ViewSidebar.Title>
            }
          >
            <span ref={title} class="flex min-w-0 px-1">
              <InlineTitleEditor
                value={props.pipeline.name}
                placeholder="Untitled pipeline"
                ariaLabel="Pipeline name"
                class="text-sm"
                onRename={(name) =>
                  fireAndForget(
                    save(() => props.source.rename(props.pipeline.id, name)),
                    'crm'
                  )
                }
              />
            </span>
          </Show>
          <Show when={canEdit() || isOwner() || transfer}>
            <Dropdown placement="bottom-start">
              <Dropdown.Trigger
                ref={actionsButton}
                variant="ghost"
                size="icon-sm"
                aria-label="Pipeline actions"
                class="shrink-0"
                disabled={pending()}
              >
                <DotsThreeIcon class="size-4" />
              </Dropdown.Trigger>
              <Dropdown.Content class="min-w-44">
                <Dropdown.Group>
                  <Show when={canEdit()}>
                    <Dropdown.Item onSelect={() => queueMicrotask(editTitle)}>
                      <PencilIcon class="size-4" />
                      Rename
                    </Dropdown.Item>
                  </Show>
                  <Show when={transfer}>
                    <Dropdown.Item
                      disabled={exporter?.pending()}
                      onSelect={() => fireAndForget(exportCsv(), 'crm')}
                    >
                      <DownloadIcon class="size-4" />
                      Export CSV
                    </Dropdown.Item>
                    <Show when={canImport()}>
                      <Dropdown.Item onSelect={() => setImporting(true)}>
                        <UploadIcon class="size-4" />
                        Import CSV
                      </Dropdown.Item>
                    </Show>
                  </Show>
                  <Show when={isOwner()}>
                    <Dropdown.Item onSelect={() => setDeleting(true)}>
                      <TrashIcon class="size-4" />
                      Trash pipeline
                    </Dropdown.Item>
                  </Show>
                </Dropdown.Group>
              </Dropdown.Content>
            </Dropdown>
          </Show>
          <div class="ml-auto flex shrink-0 items-center gap-2">
            <HeaderActionGroup label="Sharing">
              <props.Sharing
                pipeline={props.pipeline}
                onCopyLink={props.onCopyLink}
              />
            </HeaderActionGroup>
          </div>
        </div>
      </Show>
      <Show when={error() && !actionsOpen()}>
        <p role="alert" class="px-4 pb-2 text-sm text-failure-ink">
          {error()}
        </p>
      </Show>
      <props.Editor
        pipeline={props.pipeline}
        onOpenRecord={props.onOpenRecord}
        actions={
          <Show when={isTouchDevice()}>
            <Button
              ref={actionsButton}
              aria-label="Pipeline actions"
              tooltip="Pipeline actions"
              variant="ghost"
              size="icon-md"
              onClick={openActions}
            >
              <DotsThreeIcon class="size-4" />
            </Button>
          </Show>
        }
      />
      <Dialog
        open={actionsOpen()}
        onOpenChange={(open) => !pending() && setActionsOpen(open)}
        class="w-96 max-w-[calc(100vw-2rem)]"
      >
        <ActionDialogShell>
          <ActionDialogShell.Body>
            <ActionDialogShell.Header>
              <ActionDialogShell.Title>
                Pipeline actions
              </ActionDialogShell.Title>
            </ActionDialogShell.Header>
            <Show when={canEdit()}>
              <Show
                when={renaming()}
                fallback={
                  <Button
                    variant="ghost"
                    class="w-full justify-start"
                    onClick={startRenaming}
                  >
                    <PencilIcon class="size-4" />
                    Rename pipeline
                  </Button>
                }
              >
                <form
                  class="flex flex-col gap-3"
                  onSubmit={(event) => fireAndForget(rename(event), 'crm')}
                >
                  <label class="flex flex-col gap-1.5 text-sm">
                    Pipeline name
                    <Input
                      ref={mobileNameInput}
                      value={name()}
                      onInput={(event) => setName(event.currentTarget.value)}
                      disabled={pending()}
                      maxlength={200}
                      required
                    />
                  </label>
                  <Button
                    type="submit"
                    variant="secondary"
                    disabled={
                      pending() ||
                      !name().trim() ||
                      name().trim() === props.pipeline.name
                    }
                  >
                    Save name
                  </Button>
                </form>
              </Show>
            </Show>
            <Show when={transfer}>
              <Button
                variant="ghost"
                class="w-full justify-start"
                disabled={exporter?.pending()}
                onClick={() => fireAndForget(exportCsv(), 'crm')}
              >
                <DownloadIcon class="size-4" />
                Export CSV
              </Button>
              <Show when={canImport()}>
                <Button
                  variant="ghost"
                  class="w-full justify-start"
                  onClick={() => {
                    setActionsOpen(false);
                    setImporting(true);
                  }}
                >
                  <UploadIcon class="size-4" />
                  Import CSV
                </Button>
              </Show>
            </Show>
            <div class="flex items-center justify-between gap-3">
              <span class="text-sm">Sharing</span>
              <props.Sharing
                pipeline={props.pipeline}
                onCopyLink={props.onCopyLink}
              />
            </div>
            <Show when={isOwner()}>
              <Button
                variant="danger"
                disabled={pending()}
                onClick={() => {
                  setActionsOpen(false);
                  setDeleting(true);
                }}
              >
                <TrashIcon class="size-4" />
                Trash pipeline
              </Button>
            </Show>
            <Show when={error()}>
              <p role="alert" class="text-sm text-failure-ink">
                {error()}
              </p>
            </Show>
          </ActionDialogShell.Body>
          <ActionDialogShell.Footer>
            <Button
              variant="ghost"
              disabled={pending()}
              onClick={() => setActionsOpen(false)}
            >
              Done
            </Button>
          </ActionDialogShell.Footer>
        </ActionDialogShell>
      </Dialog>
      <Show when={importing() && transfer}>
        {(current) => (
          <Show when={tracked()}>
            {(pipeline) => (
              <PipelineImport
                pipeline={pipeline()}
                transfer={current().source}
                onClose={() => setImporting(false)}
                onCloseAutoFocus={returnFocus}
              />
            )}
          </Show>
        )}
      </Show>
      <DeleteDialog
        open={deleting()}
        onOpenChange={setDeleting}
        onCloseAutoFocus={returnFocus}
        pending={pending()}
        title={t('crm.pipelineTrashTitle')}
        body={
          <p>
            {tracked()
              ? t('crm.pipelineTrashBodyTracked')
              : t('crm.pipelineTrashBody')}
          </p>
        }
        deleteLabel={t('crm.pipelineTrashConfirm')}
        cancelLabel={t('common.cancel')}
        onDelete={() =>
          fireAndForget(
            save(async () => {
              await props.source.trash(props.pipeline.id);
              props.onTrashed();
            }),
            'crm'
          )
        }
      />
    </div>
  );
}
