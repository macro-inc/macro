import type {
  EmailRecipient,
  SendEmail,
  SendEmailResponse,
} from '../../../generated/agent-reviews';
import type {
  ApiDraftContactInfo,
  GetMessageResponses,
  GetThreadResponses,
  MessageOperationResponse,
  ResolveMessageOperationRequest,
  TransferDraftRequest,
  TransferDraftResponse,
} from '../../../generated/email/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Document } from '../documents/document';
import { MacroEntity } from '../entity';
import { EmailAttachment } from './attachment';
import type { Label } from './label';
import { Link } from './link';
import type { EmailThread } from './thread';

/**
 * `EmailThread`, loaded when first needed. A static import would close the
 * cycle message → thread → draft → message, and `EmailDraft extends
 * EmailMessage` would then run before `EmailMessage` exists whenever this
 * module is the first of the three to load.
 */
async function loadThread(): Promise<typeof EmailThread> {
  return (await import('./thread')).EmailThread;
}

/** The API's representation of an email message (`ParsedMessage`). */
export type EmailMessageData = GetMessageResponses[200];

/** Options for sending a fresh email message. */
export interface SendEmailOptions {
  /** Recipients. */
  to: ApiDraftContactInfo[];
  /** Cc recipients. */
  cc?: ApiDraftContactInfo[];
  /** Bcc recipients. */
  bcc?: ApiDraftContactInfo[];
  /** Subject line. */
  subject: string;
  /** Plain-text body. */
  bodyText: string;
  /**
   * The address to send from: the primary inbox's own address or one of its
   * verified Gmail send-as aliases, which sends under the alias's display
   * name. An unverified or unknown address is refused.
   */
  from?: string;
}

type ThreadMessages = GetThreadResponses[200]['thread']['messages'];
type AttachmentRecord = ThreadMessages[number]['attachments'][number];

// One read of a thread serves the attachments of every sent message in it, per
// client: a program walking a thread's messages and asking each for its
// attachments otherwise reads the whole thread once per message. Only sent
// messages are kept, since their attachments never change; an unsent draft, or
// a message that arrived since, reads the thread again. Only the attachment
// records are kept, for the most recent threads.
const MAX_REMEMBERED_THREADS = 50;
const rememberedThreads = new WeakMap<
  MacroClient,
  Map<string, Promise<Map<string, AttachmentRecord[]> | undefined>>
>();

async function readThreadMessages(
  client: MacroClient,
  threadId: string,
): Promise<ThreadMessages> {
  const { thread } = unwrap(
    await client.email.getThread({
      path: { thread_id: threadId },
      query: { limit: 100 },
    }),
  );
  return thread.messages;
}

// Undefined when the read failed: the caller sees that failure, and a later
// call reads the thread again.
async function sentAttachments(
  read: Promise<ThreadMessages>,
): Promise<Map<string, AttachmentRecord[]> | undefined> {
  let messages: ThreadMessages;
  try {
    messages = await read;
  } catch {
    return undefined;
  }
  return new Map(
    messages
      .filter((m) => m.is_sent || !m.is_draft)
      .map((m) => [m.db_id, m.attachments]),
  );
}

async function messageAttachments(
  client: MacroClient,
  threadId: string,
  messageId: string,
): Promise<AttachmentRecord[] | undefined> {
  let threads = rememberedThreads.get(client);
  if (!threads) {
    threads = new Map();
    rememberedThreads.set(client, threads);
  }
  const remembered = threads.get(threadId);
  if (remembered) {
    const hit = (await remembered)?.get(messageId);
    if (hit) return hit;
  }
  const read = readThreadMessages(client, threadId);
  const kept = sentAttachments(read);
  threads.delete(threadId);
  threads.set(threadId, kept);
  for (const oldest of threads.keys()) {
    if (threads.size <= MAX_REMEMBERED_THREADS) break;
    threads.delete(oldest);
  }
  return (await read).find((m) => m.db_id === messageId)?.attachments;
}

// The HTTP schema is opaque: the server serializes the Rust tool response,
// whose TypeScript contract is generated from the same Rust type.
function sendEmailResponse(response: unknown): SendEmailResponse {
  return response as SendEmailResponse;
}

/** An email the user has approved in conversation, for `email.sendConfirmed`. */
export interface ConfirmedEmailOptions {
  /** Recipients. */
  to: EmailRecipient[];
  /** Cc recipients. */
  cc?: EmailRecipient[];
  /** Bcc recipients. */
  bcc?: EmailRecipient[];
  /** Subject line. */
  subject: string;
  /** The body, written as Markdown; it is rendered to HTML on send. */
  body: string;
  /**
   * The connected inbox to send from, or the address of a verified Gmail
   * send-as alias of one, which then sends from that inbox under the alias's
   * display name. Omit it unless you know which is right: a reply then goes
   * out from the inbox that received the message it answers, and a new email
   * from the user's primary inbox. An unverified alias is refused.
   */
  from?: Link | string;
  /** The message this answers; the email is then sent as a reply in its thread. */
  replyingTo?: EmailMessage;
  /**
   * Macro documents to attach as files: uploaded files (PDFs, images,
   * spreadsheets, Word documents) the user can view, 18 MB together. An
   * editor-native document has no file; link to it in the body instead.
   */
  attachments?: Document[];
  /** `false` leaves the inbox signature off this one email; omit for the inbox's default. */
  includeSignature?: boolean;
  /**
   * The user's own reply approving this specific email, quoted verbatim, such
   * as their "yes, send it" after you wrote the email out for them. Never the
   * request that asked you to write it, and never your own words.
   */
  userConfirmation: string;
}

/** A forward the user has approved, for `EmailMessage.forwardDraft` and `forwardConfirmed`. */
export interface ForwardEmailOptions {
  /** Recipients. */
  to: EmailRecipient[];
  /** Cc recipients. */
  cc?: EmailRecipient[];
  /** Bcc recipients. */
  bcc?: EmailRecipient[];
  /** A note above the forwarded message, written as Markdown. */
  body?: string;
  /**
   * The connected inbox to send from, or a verified Gmail send-as alias of
   * one; defaults to the inbox holding the message.
   */
  from?: Link | string;
  /** `false` leaves the inbox signature off this one email; omit for the inbox's default. */
  includeSignature?: boolean;
}

/** The first line of a forwarded message, as the web composer writes it. */
const FORWARDED_MESSAGE_HEADER = '---------- Forwarded message ----------';

/** The address a `from` option names: an inbox's own address, or an alias as given. */
async function senderAddress(
  from: Link | string | undefined,
): Promise<string | undefined> {
  if (typeof from === 'string') return from;
  return from?.emailAddress();
}

/** Escape text so Markdown renders it literally. */
function literalMarkdown(text: string): string {
  return text.replace(/[\\`*_{}[\]<>()#+\-.!|~]/g, '\\$&');
}

/** A sent email: the message and the thread it belongs to. */
export interface SentEmail {
  /** The sent message. */
  message: EmailMessage;
  /** The thread the message belongs to. */
  thread: EmailThread;
}

/**
 * A message in an email thread. A thin handle keyed by message id; the
 * record loads lazily on first field access.
 */
export class EmailMessage extends MacroEntity<EmailMessageData> {
  protected async fetch(): Promise<EmailMessageData> {
    return unwrap(
      await this.client.email.getMessage({ path: { id: this.id } }),
    );
  }

  /** A handle to a message by id. Fields load on first access. */
  static byId(client: MacroClient, id: string): EmailMessage {
    return new EmailMessage(client, id);
  }

  /** Build a message from an already-fetched record (pre-seeded, no fetch). */
  static from(client: MacroClient, data: EmailMessageData): EmailMessage {
    return new EmailMessage(client, data.db_id, data);
  }

  /**
   * Send a new plain-text email; an agent's program is refused (403) and
   * sends through a review or {@link EmailMessage.sendConfirmed} instead.
   * Returns a handle when the API reports the created message's id.
   */
  static async send(
    client: MacroClient,
    opts: SendEmailOptions,
  ): Promise<EmailMessage | undefined> {
    const { message } = unwrap(
      await client.email.sendMessage({
        body: {
          message: {
            to: opts.to,
            cc: opts.cc ?? null,
            bcc: opts.bcc ?? null,
            subject: opts.subject,
            body_text: opts.bodyText,
            from: opts.from ?? null,
          },
        },
      }),
    );
    return message.db_id ? EmailMessage.byId(client, message.db_id) : undefined;
  }

  /** Send an email the user approved in conversation, quoting their approval; see `EmailNamespace.sendConfirmed`. */
  static async sendConfirmed(
    client: MacroClient,
    opts: ConfirmedEmailOptions,
  ): Promise<SentEmail> {
    const email: SendEmail = {
      subject: opts.subject,
      body: opts.body,
      to: opts.to,
      cc: opts.cc,
      bcc: opts.bcc,
      from: await senderAddress(opts.from),
      replyingToId: opts.replyingTo?.id,
      includeSignature: opts.includeSignature,
      attachments: opts.attachments?.map((document) => ({
        documentId: document.id,
      })),
    };
    return EmailMessage.sendReviewedDraft(client, email, opts.userConfirmation);
  }

  /** @internal Run the SendConfirmedEmail tool with a SendEmail draft and its approval. */
  private static async sendReviewedDraft(
    client: MacroClient,
    email: SendEmail,
    userConfirmation: string,
  ): Promise<SentEmail> {
    const response = sendEmailResponse(
      unwrap(
        await client.cognition.sendConfirmedEmail({
          body: { ...email, userConfirmation },
        }),
      ),
    );
    if (typeof response === 'string' || !response.sent)
      throw new Error('The confirmed send did not report a sent message');
    return {
      message: EmailMessage.byId(client, response.sent.message_id),
      thread: (await loadThread()).byId(client, response.sent.thread_id),
    };
  }

  /**
   * The files a received or sent message carries, from its thread's first 100 messages; a draft's files are `EmailDraft.draftAttachments()`.
   *
   * @readonly
   */
  async attachments(): Promise<EmailAttachment[]> {
    const { thread_db_id } = await this.detail.get();
    const attachments = await messageAttachments(
      this.client,
      thread_db_id,
      this.id,
    );
    if (!attachments)
      throw new Error(
        `Message ${this.id} is not among its thread's first 100 messages`,
      );
    return attachments.map((a) => EmailAttachment.from(this.client, a));
  }

  /**
   * Create a forward draft with this message, its attachments, and an optional note.
   * The quoted message stays under the forwarded-message header, with attachments
   * as Macro documents. Pass it to `execution.reviews.create({kind: 'email'})`
   * in a session; in a thread, use {@link forwardConfirmed}.
   *
   * @write
   * @idempotent
   */
  async forwardDraft(opts: ForwardEmailOptions): Promise<SendEmail> {
    const [message, attachments] = await Promise.all([
      this.detail.get(),
      this.attachments(),
    ]);
    const documents = await Promise.all(
      attachments.map((attachment) => attachment.toDocument()),
    );
    const subject = message.subject ?? '';
    const people = (contacts: EmailMessageData['to']) =>
      contacts
        .map((contact) => `${contact.name ?? contact.email} <${contact.email}>`)
        .join(', ');
    const header = [
      FORWARDED_MESSAGE_HEADER,
      `From: ${message.from ? people([message.from]) : ''}`,
      `Date: ${message.internal_date_ts ? new Date(message.internal_date_ts).toUTCString() : ''}`,
      `Subject: ${subject}`,
      ...(message.to.length > 0 ? [`To: ${people(message.to)}`] : []),
      ...(message.cc.length > 0 ? [`Cc: ${people(message.cc)}`] : []),
    ];
    const quoted = (message.body_parsed ?? '')
      .split('\n')
      .filter((line) => line.trim() !== '')
      .map((line) => `> ${literalMarkdown(line)}`)
      .join('\n>\n');
    return {
      subject: /^fwd?:/i.test(subject) ? subject : `Fwd: ${subject}`,
      body: [
        ...(opts.body ? [opts.body] : []),
        header.map(literalMarkdown).join('\n\n'),
        quoted,
      ]
        .filter((part) => part !== '')
        .join('\n\n'),
      to: opts.to,
      cc: opts.cc,
      bcc: opts.bcc,
      from: await senderAddress(
        opts.from ?? Link.byId(this.client, message.link_id),
      ),
      includeSignature: opts.includeSignature,
      attachments: documents.map((document) => ({ documentId: document.id })),
    };
  }

  /**
   * Forward this message, with its attachments, only after the user replied approving the forward, quoting that reply in `userConfirmation`.
   *
   * For a prompt from a channel or document thread: write the forward out
   * (recipients and note), ask whether to send it, and call this in a later
   * turn on the user's approving reply. In the agent session view, present
   * `forwardDraft` as a review instead. The forward is a new email that
   * quotes this message and carries its attachments; it takes effect at once
   * and is never retried.
   *
   * @send
   * @openworld
   */
  async forwardConfirmed(
    opts: ForwardEmailOptions & { userConfirmation: string },
  ): Promise<SentEmail> {
    return EmailMessage.sendReviewedDraft(
      this.client,
      await this.forwardDraft(opts),
      opts.userConfirmation,
    );
  }

  /** The message's subject line. */
  readonly subject = this.field('subject');

  /** The sender. */
  readonly from = this.field('from');

  /** The To recipients. */
  readonly to = this.field('to');

  /** The Cc recipients. */
  readonly cc = this.field('cc');

  /** The Bcc recipients. */
  readonly bcc = this.field('bcc');

  /** Parsed message body. */
  readonly body = this.field('body_parsed');

  /** Stored ISO 639-1 language, if known. */
  readonly detectedLanguage = this.mappedField(
    'detected_language',
    (language) => language ?? undefined,
  );

  /** Provider timestamp. */
  readonly sentAt = this.field('internal_date_ts');

  /** Labels on this message. */
  readonly labels = this.field('labels');

  /** Owning inbox. */
  readonly link = this.mappedField('link_id', (id) =>
    Link.byId(this.client, id),
  );

  /**
   * Read the draft's durable send, upload, or conflict status without retrying it.
   *
   * @readonly
   */
  async operationStatus(): Promise<MessageOperationResponse> {
    return unwrap(
      await this.client.email.messageOperationStatus({ path: { id: this.id } }),
    );
  }

  /** Resolve the displayed operation revision after the user chooses an action.
   * Retrying an uncertain send requires explicit duplicate-risk acceptance.
   *
   * @destructive
   * @openworld
   */
  async resolveOperation(
    request: ResolveMessageOperationRequest,
  ): Promise<void> {
    await this.mutate((c) =>
      c.email.resolveMessageOperation({ path: { id: this.id }, body: request }),
    );
  }

  /**
   * Verify an uploaded attachment using the draft generation captured when its upload began.
   *
   * @write
   * @idempotent
   */
  async completeDraftAttachment(
    attachmentId: string,
    draftGeneration = 0,
  ): Promise<void> {
    const link = await this.link();
    await this.mutate((c) =>
      c.email.completeDraftAttachment({
        path: { id: this.id, attachment_id: attachmentId },
        query: { draft_generation: draftGeneration },
        headers: { 'X-Email-Link-Id': link.id },
      }),
    );
  }

  /** Move a draft to another inbox using a caller-persisted operation UUID.
   * Continue editing the returned message_id; the original identity is retired.
   * On an interrupted response, use email.recoverDraftTransfer(operation_id).
   *
   * @write
   * @openworld
   * @idempotent
   */
  async transferDraft(
    request: TransferDraftRequest,
  ): Promise<TransferDraftResponse> {
    const draft = await this.detail.get();
    return this.mutate((c) =>
      c.email.transferDraft({
        path: { id: this.id },
        body: {
          ...request,
          draft_generation:
            request.draft_generation ?? draft.draft_generation ?? 0,
        },
        headers: { 'X-Email-Link-Id': draft.link_id },
      }),
    );
  }

  /**
   * Add a label to this message.
   *
   * @write
   * @openworld
   * @idempotent
   */
  async addLabel(label: Label): Promise<void> {
    await this.mutate((c) =>
      c.email.addRemoveLabel({
        body: {
          label_id: label.id,
          message_ids: [this.id],
          value: true,
        },
      }),
    );
  }

  /**
   * Remove a label from this message.
   *
   * @write
   * @openworld
   * @idempotent
   */
  async removeLabel(label: Label): Promise<void> {
    await this.mutate((c) =>
      c.email.addRemoveLabel({
        body: {
          label_id: label.id,
          message_ids: [this.id],
          value: false,
        },
      }),
    );
  }

  /**
   * The thread this message belongs to.
   *
   * @readonly
   */
  async thread(): Promise<EmailThread> {
    return (await loadThread()).byId(
      this.client,
      (await this.detail.get()).thread_db_id,
    );
  }

  /**
   * Download the original `message/rfc822` source as an `.eml` file.
   * Drafts and messages still on their way have no source yet and fail with a 404.
   *
   * @readonly
   * @mcp-exclude Returns raw bytes only; MCP calls carry JSON.
   */
  async downloadEml(): Promise<Blob> {
    return unwrap(
      await this.client.email.getMessageEml({
        path: { id: this.id },
        parseAs: 'blob',
      }),
    );
  }
}
