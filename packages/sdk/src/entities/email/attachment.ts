import type { GetAttachmentResponses } from '../../../generated/email/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { type CallLimit, callLimit } from '../../utils/concurrency';
import { Document } from '../documents/document';
import { MacroEntity } from '../entity';

/** The API's representation of an email attachment (`Attachment`). */
export type EmailAttachmentData = GetAttachmentResponses[200]['attachment'];

/** How many attachments one client converts to documents at once. */
const CONVERSIONS_AT_ONCE = 3;

/** Each client's queue of conversions, so its calls wait their turn in call order. */
const CONVERSION_LIMITS = new WeakMap<MacroClient, CallLimit>();

function conversionLimit(client: MacroClient): CallLimit {
  const known = CONVERSION_LIMITS.get(client);
  if (known) return known;
  const limit = callLimit(CONVERSIONS_AT_ONCE);
  CONVERSION_LIMITS.set(client, limit);
  return limit;
}

/**
 * A file attached to an email message. A thin handle keyed by attachment id;
 * the record loads lazily on first field access.
 */
export class EmailAttachment extends MacroEntity<EmailAttachmentData> {
  protected async fetch(): Promise<EmailAttachmentData> {
    const { attachment } = unwrap(
      await this.client.email.getAttachment({ path: { id: this.id } }),
    );
    return attachment;
  }

  /** A handle to an attachment by id. Fields load on first access. */
  static byId(client: MacroClient, id: string): EmailAttachment {
    return new EmailAttachment(client, id);
  }

  /** Build an attachment from an already-fetched record (pre-seeded, no fetch). */
  static from(client: MacroClient, data: EmailAttachmentData): EmailAttachment {
    return new EmailAttachment(client, data.db_id, data);
  }

  /** The attachment's original filename. */
  readonly filename = this.field('filename');

  /** The attachment's MIME type. */
  readonly mimeType = this.field('mime_type');

  /** The attachment's size in bytes. */
  readonly size = this.field('size_bytes');

  /** A URL to the attachment's raw data, when available. */
  readonly dataUrl = this.field('data_url');

  /** The attachment's static-file-service id, when it has been stored there. */
  readonly sfsId = this.field('sfs_id');

  /** The attachment's Content-ID header value (for inline attachments). */
  readonly contentId = this.field('content_id');

  /**
   * The Macro document holding this attachment's content, made on the first
   * call; a client converts three at once and queues the rest in call order.
   * Get-or-create: the server returns the existing document's id, or downloads
   * the attachment from the provider and uploads it as a new document first
   * (deduplicated behind a server-side lock). `Promise.all` over many
   * attachments is safe: further calls wait their turn. A mailbox busy with
   * other work holds a conversion a few seconds for room; one still refused
   * throws a `MacroApiError` with status 429 and did not run, so stop and
   * report it rather than retrying in a loop.
   *
   * @write
   * @idempotent
   */
  async toDocument(): Promise<Document> {
    const { document_id } = unwrap(
      await conversionLimit(this.client)(() =>
        this.client.email.getAttachmentDocumentId({ path: { id: this.id } }),
      ),
    );
    return Document.byId(this.client, document_id);
  }
}
