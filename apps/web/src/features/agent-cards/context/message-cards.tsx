import { createContext, type ParentProps, useContext } from 'solid-js';
import type { AgentMailSnapshotSource } from '../queries/agent-mail';

/** The agent teammate whose mailbox an agent mail card in this DM shows. */
export type MailboxAgent = {
  name: string;
  /** Opens its Mail pane; absent for a viewer who may not read its mail. */
  openMailbox?: () => void;
};

/**
 * What the conversation a card sits in lends its cards: where agent mail
 * snapshots come from, the DM's agent teammate, and its composer.
 */
export type MessageCardsHost = {
  agentMail: AgentMailSnapshotSource;
  /** The DM's agent teammate; undefined in any other conversation. */
  mailboxAgent: () => MailboxAgent | undefined;
  /**
   * Puts text in this conversation's composer, focused with the caret at
   * the end, for the viewer to finish and send. Absent where the
   * conversation has no composer.
   */
  draftMessage?: (text: string) => void;
};

const MessageCardsContext = createContext<MessageCardsHost>();

/** Mounted by a conversation (`Channel`) around its messages. */
export function MessageCardsProvider(
  props: ParentProps<{ value: MessageCardsHost }>
) {
  return (
    <MessageCardsContext.Provider value={props.value}>
      {props.children}
    </MessageCardsContext.Provider>
  );
}

export function useMessageCardsHost(): MessageCardsHost {
  const host = useContext(MessageCardsContext);
  if (!host) {
    throw new Error(
      'Message cards need a MessageCardsProvider around the conversation'
    );
  }
  return host;
}
