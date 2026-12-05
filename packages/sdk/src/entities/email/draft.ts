import type {
  AddDraftAttachmentRequest,
  ApiDraftInput,
} from '../../../generated/email/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { EmailAttachment } from './attachment';
import { EmailMessage } from './message';
import type { EmailThread } from './thread';

// The largest page the thread route returns.
const THREAD_PAGE_SIZE = 100;

/** Draft content; relationships use message and thread handles. */
export type DraftOptions = Omit<
  ApiDraftInput,
  | 'db_id'
  | 'provider_id'
  | 'provider_thread_id'
  | 'replying_to_id'
  | 'thread_db_id'
  | 'body_text'
  | 'body_html'
  | 'body_macro'
  | 'headers_json'
  | 'include_signature'
  | 'draft_generation'
> & {
  /** Generation captured when editing began; defaults to the loaded draft. */
  draftGeneration?: number;
  /**
   * Plain-text body, saved and sent verbatim. A Markdown body here (bold,
   * links, headings) is refused, since it would go out unrendered; pass HTML
   * in `bodyHtml` instead.
   */
  bodyText?: string;
  /** HTML body. */
  bodyHtml?: string;
  /** Macro body. */
  bodyMacro?: string;
  /** Extra headers. */
  headers?: ApiDraftInput['headers_json'];
  /** Include the inbox signature. */
  includeSignature?: boolean;
  /** Thread receiving this draft. */
  thread?: EmailThread;
  /** Message being replied to. */
  replyingTo?: EmailMessage;
};

/** Options for sending or scheduling a saved draft. */
export interface DraftSendOptions {
  /** `false` leaves the inbox signature off this one email; omit for the inbox's default. */
  includeSignature?: boolean;
  /**
   * The user's own reply approving this send, quoted verbatim. Required from
   * an agent's program; never the request that asked for the email.
   */
  userConfirmation?: string;
}

/** How far ahead `send` schedules, so the server, which refuses a time already past, accepts it despite clock skew. */
const DRAFT_SEND_LEAD_MS = 10_000;

/** A draft email. Sending remains an explicit separate operation. */
export class EmailDraft extends EmailMessage {
  private async draftContext() {
    const draft = await this.detail.get();
    return {
      headers: { 'X-Email-Link-Id': draft.link_id },
      query: { draft_generation: draft.draft_generation ?? 0 },
    };
  }

  /** Construct a lazy draft handle. */
  static byId(client: MacroClient, id: string): EmailDraft {
    return new EmailDraft(client, id);
  }

  /** Edit generation to capture with content before saving or transferring it. */
  readonly draftGeneration = this.field('draft_generation');

  /**
   * Replace draft content without changing its identity or sending it.
   *
   * @destructive
   * @openworld
   * @idempotent
   */
  async update(options: DraftOptions): Promise<void> {
    const { headers, query } = await this.draftContext();
    await this.mutate((c) =>
      c.email.createDraft({
        headers,
        body: {
          draft: {
            ...draftBody(options),
            db_id: this.id,
            draft_generation: options.draftGeneration ?? query.draft_generation,
          },
        },
      }),
    );
  }

  /**
   * Delete the draft.
   *
   * @destructive
   * @openworld
   * @idempotent
   */
  async delete(): Promise<void> {
    const { headers, query } = await this.draftContext();
    await this.mutate((c) =>
      c.email.deleteDraft({ path: { id: this.id }, headers, query }),
    );
  }

  /**
   * Schedule this draft for sending; an agent's program must quote the user's reply approving this send in `userConfirmation`, or it is refused (403).
   *
   * The draft goes out as saved, attachments included, at `sendTime` (ISO
   * 8601, in the future). Write the draft out for the user and ask before
   * scheduling it; the request that asked for the email is not the approval.
   *
   * @send
   * @openworld
   */
  async schedule(sendTime: string, options?: DraftSendOptions): Promise<void> {
    const { headers, query } = await this.draftContext();
    await this.mutate((c) =>
      c.email.upsertScheduledMessage({
        path: { id: this.id },
        headers,
        query,
        body: {
          send_time: sendTime,
          include_signature: options?.includeSignature,
          user_confirmation: options?.userConfirmation,
        },
      }),
    );
  }

  /**
   * Send this draft now, as saved; an agent's program must quote the user's reply approving this send in `userConfirmation`, or it is refused (403).
   *
   * The draft is handed to the scheduled sender, which delivers it within
   * about a minute; until then {@link unschedule} still stops it. Write the
   * draft out for the user and ask before sending it.
   *
   * @send
   * @openworld
   */
  async send(options?: DraftSendOptions): Promise<void> {
    await this.schedule(
      new Date(Date.now() + DRAFT_SEND_LEAD_MS).toISOString(),
      options,
    );
  }

  /**
   * Remove a scheduled send.
   *
   * @write
   * @openworld
   * @idempotent
   */
  async unschedule(): Promise<void> {
    const { headers, query } = await this.draftContext();
    await this.mutate((c) =>
      c.email.deleteScheduledDraft({
        path: { message_id: this.id },
        headers,
        query,
      }),
    );
  }

  /**
   * Reserve an attachment upload. Upload to the returned URL, then call complete().
   *
   * @write
   */
  async addAttachment(options: {
    fileName: string;
    sha: string;
    size: number;
    uploadId?: string;
  }) {
    const body: AddDraftAttachmentRequest = {
      file_name: options.fileName,
      sha: options.sha,
      size: options.size,
      upload_id: options.uploadId,
    };
    const { headers, query } = await this.draftContext();
    const result = await this.mutate((c) =>
      c.email.addDraftAttachment({
        path: { id: this.id },
        headers,
        query,
        body,
      }),
    );
    return {
      attachment: DraftAttachment.byId(
        this.client,
        this,
        result.attachment_id,
        false,
        query.draft_generation,
      ),
      uploadUrl: result.upload_url,
      contentType: result.content_type,
    };
  }

  /**
   * The files attached to this draft: uploads reserved with
   * {@link addAttachment} (`pending` until `complete()` runs) and attachments
   * forwarded with {@link forwardAttachment}. A draft's files are not among
   * {@link attachments}, which lists a message's received or sent files.
   *
   * @readonly
   */
  async draftAttachments(): Promise<DraftAttachment[]> {
    const { thread_db_id } = await this.detail.get();
    const record = await this.threadRecord(thread_db_id);
    if (!record) throw new Error(`Draft ${this.id} is not in its thread`);
    return [
      ...record.attachments_draft.map((a) =>
        DraftAttachment.byId(
          this.client,
          this,
          a.id,
          false,
          record.draft_generation,
          {
            fileName: a.file_name,
            contentType: a.content_type,
            size: a.size,
            pending: a.upload_pending,
          },
        ),
      ),
      ...record.attachments_forwarded.map((a) =>
        DraftAttachment.byId(
          this.client,
          this,
          a.attachment_id,
          true,
          record.draft_generation,
          {
            fileName: a.filename ?? undefined,
            contentType: a.mime_type ?? undefined,
            size: a.size_bytes ?? undefined,
            pending: false,
          },
        ),
      ),
    ];
  }

  // The thread route is the one that returns a draft's files; read it a page
  // at a time until the draft appears or the thread ends.
  private async threadRecord(threadId: string) {
    for (let offset = 0; ; offset += THREAD_PAGE_SIZE) {
      const { thread } = unwrap(
        await this.client.email.getThread({
          path: { thread_id: threadId },
          query: { offset, limit: THREAD_PAGE_SIZE },
        }),
      );
      const record = thread.messages.find((m) => m.db_id === this.id);
      if (record || thread.messages.length < THREAD_PAGE_SIZE) return record;
    }
  }

  /**
   * Forward an existing attachment into this draft.
   *
   * @write
   */
  async forwardAttachment(
    attachment: EmailAttachment,
  ): Promise<DraftAttachment> {
    const { headers, query } = await this.draftContext();
    const result = await this.mutate((c) =>
      c.email.addForwardedAttachment({
        path: { id: this.id },
        headers,
        query,
        body: { attachment_id: attachment.id },
      }),
    );
    return DraftAttachment.byId(
      this.client,
      this,
      result.attachment_id,
      true,
      query.draft_generation,
    );
  }

  /**
   * Remove a draft attachment.
   *
   * @destructive
   * @idempotent
   */
  async removeAttachment(attachment: DraftAttachment): Promise<void> {
    if (attachment.draft.id !== this.id)
      throw new Error('Attachment belongs to another draft');
    const { headers } = await this.draftContext();
    const query = { draft_generation: attachment.draftGeneration };
    if (attachment.forwarded)
      await this.mutate((c) =>
        c.email.removeForwardedAttachment({
          path: { id: this.id, attachment_id: attachment.id },
          headers,
          query,
        }),
      );
    else
      await this.mutate((c) =>
        c.email.removeDraftAttachment({
          path: { id: this.id, attachment_id: attachment.id },
          headers,
          query,
        }),
      );
  }

  /**
   * Complete verification of an uploaded attachment.
   *
   * @write
   * @idempotent
   */
  async verifyAttachment(attachment: DraftAttachment): Promise<void> {
    if (attachment.draft.id !== this.id || attachment.forwarded)
      throw new Error('Expected an uploaded attachment on this draft');
    await this.completeDraftAttachment(
      attachment.id,
      attachment.draftGeneration,
    );
  }
}

/** An uploaded or forwarded attachment belonging to a draft. */
export class DraftAttachment {
  private constructor(
    /** Parent draft. */
    readonly draft: EmailDraft,
    /** Attachment identity. */
    readonly id: string,
    /** Whether this attachment was forwarded. */
    readonly forwarded: boolean,
    /** Draft generation captured when the attachment was reserved. */
    readonly draftGeneration: number,
    /** The file, when read from the draft by {@link EmailDraft.draftAttachments}. */
    readonly file?: DraftAttachmentFile,
  ) {}

  /** Construct a draft scoped attachment handle. */
  static byId(
    _client: MacroClient,
    draft: EmailDraft,
    id: string,
    forwarded = false,
    draftGeneration = 0,
    file?: DraftAttachmentFile,
  ): DraftAttachment {
    return new DraftAttachment(draft, id, forwarded, draftGeneration, file);
  }

  /**
   * Complete verification after uploading the file.
   *
   * @write
   * @idempotent
   */
  complete(): Promise<void> {
    return this.draft.verifyAttachment(this);
  }

  /**
   * Remove this attachment from its draft.
   *
   * @destructive
   * @idempotent
   */
  remove(): Promise<void> {
    return this.draft.removeAttachment(this);
  }

  /** Serialize identity without credentials. */
  toJSON() {
    return {
      id: this.id,
      draftId: this.draft.id,
      forwarded: this.forwarded,
      draftGeneration: this.draftGeneration,
      ...(this.file && { file: this.file }),
    };
  }
}

/** A draft attachment's file, as the draft holds it. */
export interface DraftAttachmentFile {
  /** File name. */
  fileName?: string;
  /** MIME type. */
  contentType?: string;
  /** Size in bytes. */
  size?: number;
  /** An upload whose `complete()` has not run yet. */
  pending: boolean;
}

// Markup no one types into a plain-text email by hand: `**bold**`, a Markdown
// link, a heading line and a code fence. Lists, single asterisks and
// underscores (form blanks, `__init__`) are left out, since plain text uses
// them too, and so is a line opening with "# of", the "number of" shorthand.
const MARKDOWN_MARKUP = [
  /\*\*[^*\n]+\*\*/,
  /\[[^\]\n]+\]\([^)\s]+\)/,
  /^#{1,6}[ \t]+(?!of\b)\S/m,
  /^```/m,
];

/**
 * Refuse a plain-text-only draft body that is Markdown. A draft is sent as
 * saved, so its `bodyText` would reach the recipient with the `**` and `#`
 * showing; failing here keeps that draft from ever being saved or sent.
 */
function rejectMarkdownBodyText(options: DraftOptions): void {
  const { bodyText, bodyHtml, bodyMacro } = options;
  // Code-mode programs are untyped, so an empty or null HTML body counts as none.
  if (!bodyText || bodyHtml || bodyMacro) return;
  if (!MARKDOWN_MARKUP.some((markup) => markup.test(bodyText))) return;
  throw new Error(
    'Draft bodyText is sent verbatim as plain text, and this body is Markdown, ' +
      'so the recipient would see the raw markup. Pass the formatted body as ' +
      'HTML in bodyHtml, or send it with email.sendConfirmed, which renders ' +
      'Markdown.',
  );
}

/**
 * Translate draft content to the generated contract.
 *
 * Throws when `bodyText` is the only body and it is Markdown.
 */
export function draftBody(options: DraftOptions): ApiDraftInput {
  rejectMarkdownBodyText(options);
  const {
    bodyText,
    bodyHtml,
    bodyMacro,
    headers,
    includeSignature,
    draftGeneration,
    thread,
    replyingTo,
    ...rest
  } = options;
  return {
    ...rest,
    body_text: bodyText,
    body_html:
      bodyHtml === undefined
        ? undefined
        : btoa(
            Array.from(new TextEncoder().encode(bodyHtml), (byte) =>
              String.fromCharCode(byte),
            ).join(''),
          )
            .replaceAll('+', '-')
            .replaceAll('/', '_')
            .replaceAll('=', ''),
    body_macro: bodyMacro,
    headers_json: headers,
    include_signature: includeSignature,
    draft_generation: draftGeneration,
    thread_db_id: thread?.id,
    replying_to_id: replyingTo?.id,
  };
}
