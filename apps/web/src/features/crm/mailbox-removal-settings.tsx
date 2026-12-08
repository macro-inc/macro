import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { Show } from 'solid-js';
import { RemovalConfirmDialog } from './components/mailbox-removal';
import { useCrmContext } from './context/crm-context';
import {
  createRemovalPrompt,
  createTrashRestore,
} from './primitives/mailbox-removal';
import { SharedMailboxesSection } from './views/mailbox-removal';
import { SharedMailboxesSection as MobileSharedMailboxesSection } from './views/mobile/mailbox-removal';
import {
  removalNotices,
  restoreNotices,
  TrashRemovalPage,
  TrashSection,
} from './views/shared/mailbox-removal';

const nameOf = (userId: string) => getDisplayName(tryMacroId(userId));

/**
 * Settings → CRM's Shared mailboxes, for owners and admins, whose ⋯ removes
 * what only that mailbox added, and the Trash those removals go to. Touch
 * devices open a row's ⋯ as a sheet.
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
  const section = {
    get query() {
      return mailboxes;
    },
    get userId() {
      return context.userId();
    },
    nameOf,
    get disabled() {
      return prompt.state.phase !== 'closed';
    },
    onRemove: (mailbox: { linkId: string }, from: HTMLElement | undefined) => {
      opener = from;
      fireAndForget(prompt.offer(mailbox.linkId), 'crm');
    },
  };
  return (
    <>
      <Show when={isAdmin()}>
        <Show
          when={isTouchDevice()}
          fallback={<SharedMailboxesSection {...section} />}
        >
          <MobileSharedMailboxesSection {...section} />
        </Show>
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
    <TrashRemovalPage query={detail} restore={restore} onBack={props.onBack} />
  );
}
