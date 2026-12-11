import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import { Button, confirmDialog } from '@ui';
import { createSignal, createUniqueId, Show } from 'solid-js';
import {
  DeletionSummary,
  deletionRefusalMessage,
  deletionTitle,
} from '../components/record-deletion';
import { useCrmContext } from '../context/crm-context';
import type { MailboxRemovalSource } from '../context/crm-sources';
import {
  type DeletedRecords,
  type DeletionDone,
  type DeletionTarget,
  removalRecords,
} from '../core/mailbox-removal';
import {
  createDeletionPrompt,
  leaveDeletion,
} from '../primitives/record-deletion';
import { useCrmPermissions } from './use-crm';

type Feedback = {
  success(message: string): void;
  failure(message: string): void;
};

/**
 * Counts what deleting the records takes, asks with those counts, and
 * deletes exactly what it counted (`createDeletionPrompt`), then leaves the
 * pages showing what went (`leave`). Resolves with what was deleted, or
 * undefined when nothing was.
 */
export async function confirmRecordDeletion(
  source: Pick<MailboxRemovalSource, 'previewDeletion' | 'deleteRecords'>,
  target: DeletionTarget,
  feedback: Feedback,
  leave: (deleted: DeletedRecords) => Promise<void>
): Promise<DeletionDone | undefined> {
  let done: DeletionDone | undefined;
  const prompt = createDeletionPrompt(source, {
    deleted: (value) => {
      done = value;
      feedback.success(
        t('crm.removalDone', {
          records: removalRecords(value.companies, value.contacts),
        })
      );
    },
    failed: (refusal) =>
      feedback.failure(
        refusal === 'failed' || refusal === 'unconfirmed'
          ? t('crm.deletionCheckFailed')
          : deletionRefusalMessage(refusal, target.records.length)
      ),
  });
  await prompt.offer(target);
  if (prompt.state.phase !== 'confirm') return undefined;
  await confirmDialog(
    () => ({
      title: deletionTitle(target),
      tone: 'danger',
      confirmLabel: t('crmRecord.delete'),
      body: (
        <Show when={prompt.state.preview}>
          {(preview) => (
            <DeletionSummary
              preview={preview()}
              block={prompt.state.block}
              onBlockChange={prompt.setBlock}
              changed={prompt.state.changed}
              unconfirmed={prompt.state.unconfirmed}
              blockLocked={prompt.state.unconfirmed}
              failure={
                prompt.state.refusal
                  ? deletionRefusalMessage(
                      prompt.state.refusal,
                      target.records.length
                    )
                  : undefined
              }
            />
          )}
        </Show>
      ),
    }),
    { save: () => prompt.confirm() }
  );
  prompt.dismiss();
  if (done) fireAndForget(leaveDeletion(done, leave), 'crm.record_deletion');
  return done;
}

/**
 * Delete beside Archive on a company's or person's page, for active and
 * archived records alike. Once the record is deleted every page showing what
 * went goes back; otherwise focus comes back to Delete.
 */
export function RecordDeleteButton(props: {
  record: { type: 'company' | 'contact'; id: string; name: string };
}) {
  const context = useCrmContext();
  const navigation = context.createNavigation();
  const permissions = useCrmPermissions();
  const source = context.createMailboxRemoval();
  const [pending, setPending] = createSignal(false);
  const permissionHintId = createUniqueId();
  const canDelete = () => permissions.canDeleteRecords();
  const permissionHint = () =>
    permissions.permissions().deleteRecords === 'owner'
      ? t('crmRecord.deletePermissionOwner')
      : t('crmRecord.deletePermission');
  let button: HTMLButtonElement | undefined;
  const remove = async () => {
    if (!canDelete() || pending()) return;
    // A pending button is disabled and drops focus.
    const returnFocus = document.activeElement === button;
    setPending(true);
    const done = await confirmRecordDeletion(
      source,
      {
        records: [{ type: props.record.type, id: props.record.id }],
        name: props.record.name,
      },
      context.feedback,
      navigation.leaveDeleted
    );
    setPending(false);
    if (done) return;
    const lost =
      !document.activeElement || document.activeElement === document.body;
    if (returnFocus && lost) button?.focus();
  };
  return (
    <Show when={context.recordDeletion().enabled}>
      <Button
        ref={button}
        variant="secondary"
        size="xs"
        class="shrink-0 gap-1 focus-visible:ring-2 focus-visible:ring-accent/20 touch:min-h-6 touch:min-w-11 touch:my-2.5 touch:before:absolute touch:before:-inset-x-px touch:before:top-1/2 touch:before:h-11 touch:before:-translate-y-1/2 touch:before:content-['']"
        aria-describedby={canDelete() ? undefined : permissionHintId}
        tooltip={canDelete() ? undefined : permissionHint()}
        disabled={!canDelete() || pending()}
        loading={pending()}
        onClick={() => fireAndForget(remove(), 'crm.record_deletion')}
      >
        <TrashIcon class="size-3 mobile:size-4" />
        {/* Phones keep the row for the record's name. */}
        <span class="mobile:sr-only">{t('crmRecord.delete')}</span>
      </Button>
      <Show when={!canDelete()}>
        <span id={permissionHintId} class="sr-only">
          {permissionHint()}
        </span>
      </Show>
    </Show>
  );
}
