import { useTeammateSidebar } from '@app/features/teammate-sidebar/context/teammate-sidebar';
import { useIsTeamAdmin } from '@queries/team/teams';
import type { ParentProps } from 'solid-js';
import {
  type MailboxAgent,
  type MessageCardsHost,
  MessageCardsProvider,
} from '../context/message-cards';
import { AGENT_MAIL_SNAPSHOTS } from '../queries/agent-mail';

/**
 * What a channel or DM lends the cards in its messages: the app's agent
 * mail snapshots, the DM's agent teammate (whose Mail pane its team's owners
 * and admins may open), and the conversation's composer.
 */
export function ChannelMessageCardsProvider(
  props: ParentProps<{ draftMessage?: (text: string) => void }>
) {
  const sidebar = useTeammateSidebar();
  const isTeamAdmin = useIsTeamAdmin();

  const mailboxAgent = (): MailboxAgent | undefined => {
    const teammate = sidebar?.teammate();
    if (!sidebar || !teammate) return undefined;
    if (!isTeamAdmin(teammate.teamId)) return { name: teammate.name };
    return {
      name: teammate.name,
      openMailbox: () => {
        sidebar.setPane('mail');
        sidebar.setOpen(true);
      },
    };
  };

  const host: MessageCardsHost = {
    agentMail: AGENT_MAIL_SNAPSHOTS,
    mailboxAgent,
    get draftMessage() {
      return props.draftMessage;
    },
  };

  return (
    <MessageCardsProvider value={host}>{props.children}</MessageCardsProvider>
  );
}
