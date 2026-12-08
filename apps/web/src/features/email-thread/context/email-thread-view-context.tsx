import { type Accessor, createContext, type JSX, useContext } from 'solid-js';
import type {
  EmailComposeContext,
  EmailComposeHost,
} from '../../email-compose/context/compose-capabilities';
import type { CalendarInvitation } from '../../email-message/core/calendar-invitation';
import type {
  EmailAttachment,
  EmailMessage,
} from '../../email-message/core/email-message';
import type { ReadReceipt } from '../../email-message/core/read-receipt';
import type { InvitationRenderOptions } from '../../email-message/views/email-message';
import type { EmailThreadContext } from './email-thread-context';

export interface EmailThreadOrganizationStatus {
  /** True when the user, not the opening of the thread, asked for its mark-as-read. */
  announceRead: Accessor<boolean>;
}

export type DraftReplyState =
  | { phase: 'closed' }
  | { phase: 'editing' | 'writing' | 'error'; instruction: string };

/** Macro writing a reply draft to the thread's latest message. */
export interface EmailThreadDraftReply {
  /** Whether the person can ask for one here: their own inbox, with the feature on. */
  available: Accessor<boolean>;
  /** Whether a reply draft is being written for this thread, from any view. */
  writing: Accessor<boolean>;
  /** Whether a request can reach the server now. */
  offline: Accessor<boolean>;
  /** Ask for a reply draft; the thread reads again once it is saved. */
  draft(): void;
  state: Accessor<DraftReplyState>;
  cancel(): void;
  submit(instruction: string): void;
  /** Generate replacement text; persistence remains owned by the composer. */
  rewrite(
    instruction: string,
    currentDraft: string
  ): Promise<string | undefined>;
  /**
   * The reply drafts it saved in this view. They show even for a message
   * whose earlier draft the person discarded this session.
   */
  saved: Accessor<readonly string[]>;
}

export interface EmailThreadViewContext {
  thread: EmailThreadContext;
  draftReply?: EmailThreadDraftReply;
  copySubject?: (subject: string) => void | boolean | Promise<void | boolean>;
  compose: EmailComposeContext;
  composeHost?: EmailComposeHost;
  rendering: {
    renderTags?: () => JSX.Element;
    /** The thread's labels from its inbox, beside its tags; read-only. */
    renderLabels?: () => JSX.Element;
    renderOrganizationStatus?: (
      status: EmailThreadOrganizationStatus
    ) => JSX.Element;
    renderInvitation?: (
      message: EmailMessage,
      invitation: CalendarInvitation,
      options?: InvitationRenderOptions
    ) => JSX.Element;
    renderOperation?: (message: EmailMessage) => JSX.Element;
    /**
     * What the host knows about where a saved reply draft came from, drawn
     * as the footer of the card that holds its composer, or on touch of the
     * card that previews it; nothing for a draft it knows nothing about.
     * `onRewrite` opens the inline instruction row in the reply composer.
     */
    renderDraftOrigin?: (
      draftId: string,
      actions: { onRewrite: () => void }
    ) => JSX.Element;
    renderAvatar?: (message: EmailMessage) => JSX.Element;
    readReceipt?: (message: EmailMessage) => ReadReceipt | undefined;
    showReadReceiptPixel?: (message: EmailMessage) => boolean;
    /** Settles once the attachment's viewer has opened, or failed to. */
    openAttachment?: (attachment: EmailAttachment) => Promise<void>;
    downloadAttachment?: (attachment: EmailAttachment) => void;
  };
}

const ThreadViewContext = createContext<EmailThreadViewContext>();
export const EmailThreadViewProvider = ThreadViewContext.Provider;
export function useEmailThreadViewContext() {
  const value = useContext(ThreadViewContext);
  if (!value)
    throw new Error('Email thread views require an EmailThreadViewProvider');
  return value;
}
