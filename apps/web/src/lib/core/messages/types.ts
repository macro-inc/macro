import type {
  CountedReaction,
  MessageAttachment,
  MessageParent,
  MessageSender,
} from '@service-storage/messages';

export type MessageData = {
  /** Set on a call's root, which stands for the call rather than a message. */
  kind?: 'message' | 'call_root';
  parent?: MessageParent;
  imported_author?: { name: string; avatar_url?: string | null } | null;
  guest_name?: string | null;
  id: string;
  content: string;
  sender_id: string;
  /** Structured sender identity; carries bot name/avatar for bot senders. */
  sender?: MessageSender;
  created_at: string;
  updated_at: string;
  deleted_at?: string | null;
  edited_at?: string | null;
  thread_id?: string | null;
  attachments: MessageAttachment[];
  reactions: CountedReaction[];
};

export type MessageActionEvent = MouseEvent | KeyboardEvent;

export type MessageActionContext = {
  message: MessageData;
  event?: MessageActionEvent;
  emoji?: string;
  /** Browser-selected text within this message at the time Reply was chosen. */
  selectedText?: string;
  /** Resolved text exposed by a dynamic decorator for use in reply previews. */
  renderedText?: string;
  /** Copy controls acknowledge success inline instead of showing a toast. */
  silent?: boolean;
};

export type MessageActionHandler = (
  context: MessageActionContext
) => void | boolean | Promise<void | boolean>;

export type MessageActions = {
  onReply?: MessageActionHandler;
  onReact?: MessageActionHandler;
  onCopyLink?: MessageActionHandler;
  /** Copies a private link to the message; absent where none can be made. */
  onCopyPrivateLink?: MessageActionHandler;
  onCopyMessageText?: MessageActionHandler;
  onEdit?: MessageActionHandler;
  onDelete?: MessageActionHandler;
  onCreateTask?: MessageActionHandler;
  onChat?: MessageActionHandler;
};
