import type { Accessor } from 'solid-js';
import type { EmailRecipient } from '../core/email-recipient';
import type { SenderInbox } from '../core/email-sender';
import type { ReplyType } from '../core/reply-type';

export interface EmailFormContextInputs {
  viewerEmail: Accessor<string | undefined>;
  inboxes: Accessor<SenderInbox[]>;
  /** The composer's fallback sending inbox, used when a reply's own inbox is
   *  not the viewer's (a thread shared with them). */
  primaryInboxId?: Accessor<string | undefined>;
}

/** Only the reply capabilities consumed by the composer; the caller owns navigation. */
export interface EmailReplySession {
  thread: Accessor<
    | {
        db_id: string;
        link_id: string;
        inbox_visible: boolean;
        provider_id?: string | null;
      }
    | undefined
  >;
  recipientOptions: Accessor<EmailRecipient[]>;
  /** False for a thread shared with the viewer: it sits in its owner's inbox,
   *  which the viewer cannot send from. */
  ownsThreadInbox: Accessor<boolean>;
  isPersonalReply: Accessor<boolean>;
  /** The id the replied-to message has now: the server's copy of a sent
   *  reply can take its place under another id while the reply stays open. */
  replyTargetId?: Accessor<string | undefined>;
  /** The reply's draft is gone: `draftId` names it, when the reply had one. */
  onDraftRemoved(draftId?: string): void;
  /** Moves the keyboard to the thread: its last message, the selected one, or
   *  the one this reply answers. */
  exitToThread(target: 'last' | 'selected' | 'replied'): boolean;
  replyRequest: {
    replyType: Accessor<ReplyType | undefined>;
    clear(): void;
  };
}
