import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { Show } from 'solid-js';
import { RemovalConfirmDialog } from './components/mailbox-removal';
import { useCrmContext } from './context/crm-context';
import {
  createRemovalPrompt,
  createTrashRestore,
} from './primitives/mailbox-removal';
import {
  removalNotices,
  restoreNotices,
  SharedMailboxesSection,
  TrashRemovalPage,
  TrashSection,
} from './views/shared/mailbox-removal';

const nameOf = (userId: string) => getDisplayName(tryMacroId(userId));

/**
 * Settings → CRM's Shared mailboxes, for owners and admins, whose Remove
 * removes what only that mailbox added, and the Trash those removals go to.
 */
export function MailboxRemovalSettings(props: {
  onViewRemoval: (removalId: string) => void;
}) {
  const context = useCrmContext();
  const source = context.createMailboxRemoval();
  const isAdmin = context.isTeamAdmin();
  const mailboxes = source.createSharedMailboxes(isAdmin);
  const trash = source.createTrash(() => true);
  const prompt = createRemovalPrompt(
    source,
    removalNotices(context.feedback, 'admin')
  );
  const restore = createTrashRestore(source, restoreNotices(context.feedback));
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
        nameOf={nameOf}
        restore={restore}
        onView={props.onViewRemoval}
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
}) {
  const context = useCrmContext();
  const source = context.createMailboxRemoval();
  const detail = source.createTrashRemoval(() => props.removalId);
  const restore = createTrashRestore(source, restoreNotices(context.feedback));
  return (
    <TrashRemovalPage
      query={detail}
      nameOf={nameOf}
      restore={restore}
      onBack={props.onBack}
    />
  );
}
