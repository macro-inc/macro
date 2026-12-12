import { t } from '@app/lib/i18n';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSignal, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { RemovalConfirmDialog } from './components/mailbox-removal';
import { type CrmContext, useCrmContext } from './context/crm-context';
import type {
  CrmCapabilities,
  MailboxRemovalSource,
} from './context/crm-sources';
import type { PipelineTrashSource } from './context/pipelines';
import {
  createRemovalPrompt,
  createTrashRestore,
} from './primitives/mailbox-removal';
import {
  deletionRestorePermission,
  type PipelineTrash,
  removalNotices,
  restoreNotices,
  SharedMailboxesSection,
  TrashRemovalPage,
  TrashSection,
} from './views/shared/mailbox-removal';
import { useCrmPermissions } from './views/use-crm';

const nameOf = (userId: string) => getDisplayName(tryMacroId(userId));

/** Restores from the Trash, with Restore off on deletions for people without the team's delete role. */
function createRestore(
  feedback: CrmContext['feedback'],
  source: MailboxRemovalSource,
  permissions: CrmCapabilities
) {
  const askFor = () => deletionRestorePermission(permissions);
  return {
    restore: createTrashRestore(source, restoreNotices(feedback, askFor)),
    deletionHint: () => (permissions.canDeleteRecords() ? undefined : askFor()),
  };
}

/** Restores the viewer's trashed pipelines one at a time, saying how each went. */
function createPipelineRestore(
  source: PipelineTrashSource,
  feedback: CrmContext['feedback']
): PipelineTrash {
  const [busy, setBusy] = createSignal(false);
  return {
    query: source.query,
    busy,
    restore: async (pipeline) => {
      if (busy()) return false;
      setBusy(true);
      const outcome = await source.restore(pipeline);
      setBusy(false);
      match(outcome)
        .with('restored', () =>
          feedback.success(
            t('crm.trashPipelineRestored', { name: pipeline.name })
          )
        )
        .with('gone', () => feedback.failure(t('crm.trashPipelineGone')))
        .with('failed', () => feedback.failure(t('crm.trashRestoreFailed')))
        .exhaustive();
      return outcome === 'restored';
    },
  };
}

/**
 * Settings → CRM's Shared mailboxes, for owners and admins, whose Remove
 * removes what only that mailbox added, and the Trash those removals go to.
 */
export function MailboxRemovalSettings(props: {
  onViewRemoval: (removalId: string) => void;
  viewedRemoval?: string;
}) {
  const context = useCrmContext();
  const source = context.createMailboxRemoval();
  const isAdmin = context.isTeamAdmin();
  const mailboxes = source.createSharedMailboxes(isAdmin);
  const trash = source.createTrash(() => true);
  const pipelineTrash = createPipelineRestore(
    context.createPipelineTrash(),
    context.feedback
  );
  const prompt = createRemovalPrompt(
    source,
    removalNotices(context.feedback, 'admin')
  );
  const { restore, deletionHint } = createRestore(
    context.feedback,
    source,
    useCrmPermissions()
  );
  let opener: HTMLElement | undefined;
  // When no confirmation opens, focus goes back to the Remove pressed,
  // unless the person moved on while the counts loaded.
  async function offer(linkId: string, from: HTMLElement | undefined) {
    opener = from;
    await prompt.offer(linkId);
    if (prompt.state.phase !== 'closed' || !from?.isConnected) return;
    const active = document.activeElement;
    if (active && active !== document.body && active !== from) return;
    from.focus({ preventScroll: true });
  }
  return (
    <>
      <Show when={isAdmin()}>
        <SharedMailboxesSection
          query={mailboxes}
          userId={context.userId()}
          nameOf={nameOf}
          busy={prompt.state.phase !== 'closed'}
          checking={
            prompt.state.phase === 'checking' ? prompt.state.linkId : null
          }
          onRemove={(linkId, from) => fireAndForget(offer(linkId, from), 'crm')}
        />
      </Show>
      <TrashSection
        query={trash}
        pipelines={pipelineTrash}
        nameOf={nameOf}
        restore={restore}
        deletionHint={deletionHint}
        onView={props.onViewRemoval}
        viewed={props.viewedRemoval}
      />
      <RemovalConfirmDialog
        audience="admin"
        open={
          prompt.state.phase === 'confirm' || prompt.state.phase === 'removing'
        }
        pending={prompt.state.phase === 'removing'}
        mailbox={prompt.state.preview?.mailbox.email ?? ''}
        companies={prompt.state.preview?.companies ?? 0}
        contacts={prompt.state.preview?.contacts ?? 0}
        archivedCompanies={prompt.state.preview?.archivedCompanies ?? 0}
        sharing={prompt.state.preview?.mailbox.sharing ?? false}
        changed={prompt.state.changed}
        unconfirmed={prompt.state.unconfirmed}
        onConfirm={() => fireAndForget(prompt.confirm(), 'crm')}
        onDismiss={prompt.dismiss}
        returnFocus={() => opener}
      />
    </>
  );
}

/** One removal in the Trash, as its own Settings → CRM page. */
export function TrashRemovalSettings(props: {
  removalId: string;
  onBack: () => void;
  backRef?: (element: HTMLButtonElement) => void;
  onRestored: () => void;
}) {
  const context = useCrmContext();
  const source = context.createMailboxRemoval();
  const detail = source.createTrashRemoval(() => props.removalId);
  const { restore, deletionHint } = createRestore(
    context.feedback,
    source,
    useCrmPermissions()
  );
  return (
    <TrashRemovalPage
      query={detail}
      nameOf={nameOf}
      restore={restore}
      deletionHint={deletionHint}
      onBack={props.onBack}
      backRef={props.backRef}
      onRestored={props.onRestored}
    />
  );
}
