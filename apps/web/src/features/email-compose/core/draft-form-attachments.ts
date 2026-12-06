import type { EmailMessage } from '@app/features/email-message/core/email-message';

export type ForwardedAttachmentIntent = {
  attachmentId: string;
  registrationIntent?: string;
};

export function forwardedAttachmentIntentKey(file: ForwardedAttachmentIntent) {
  return file.registrationIntent ?? file.attachmentId;
}

export type DraftFormAttachment =
  | {
      type: 'local';
      file: File;
      attachmentId?: string;
      /** Restored after interruption: remove the uncertain record before re-uploading. */
      uploadPending?: boolean;
      uploaded?: boolean;
    }
  | {
      type: 'remote';
      uploadPending?: boolean;
      url: string;
      fileName: string;
      contentType: string;
      attachmentId: string;
      fileSize: number;
    }
  | {
      type: 'forwarded';
      attachmentId: string;
      registrationPending?: boolean;
      registrationIntent?: string;
      /** The cached associations omit a file with a local registration receipt. */
      registrationUnverified?: boolean;
      fileName: string;
      mimeType: string;
      fileSize: number;
    }
  | {
      type: 'native';
      referenceUrl?: string | null;
      attachmentId: string;
      fileName: string;
      mimeType: string;
      fileSize: number;
    }
  | {
      /**
       * A Macro document attached by reference; the backend fetches its file
       * when the email is sent. Used by the AI draft composer, whose email has
       * no draft row to upload into until it is sent.
       */
      type: 'document';
      documentId: string;
      /** No draft row holds it, so it never has a draft attachment id. */
      attachmentId?: never;
      fileName: string;
      mimeType?: string;
      /** Unknown (0) until the document's metadata resolves. */
      fileSize: number;
    };

export function draftFormAttachments(
  message?: Pick<
    EmailMessage,
    'attachments' | 'attachments_draft' | 'attachments_forwarded'
  >
): DraftFormAttachment[] {
  const representedIds = new Set([
    ...(message?.attachments_draft.map((a) => a.id) ?? []),
    ...(message?.attachments_forwarded.map((a) => a.attachment_id) ?? []),
  ]);
  const representedCids = new Set(
    [...representedIds].map((id) => `${id}@attachments.macro.com`)
  );
  for (const file of message?.attachments_draft ?? [])
    if (file.content_id) representedCids.add(file.content_id);
  return [
    ...(message?.attachments
      .filter(
        (a) =>
          !representedIds.has(a.db_id) &&
          !representedCids.has(a.content_id?.replace(/^<|>$/g, '') ?? '')
      )
      .map((a) => ({
        type: 'native' as const,
        referenceUrl: a.reference_url,
        attachmentId: a.db_id,
        fileName: a.filename ?? 'attachment',
        mimeType: a.mime_type ?? 'application/octet-stream',
        fileSize: a.size_bytes ?? 0,
      })) ?? []),
    ...(message?.attachments_draft.map((a) => ({
      type: 'remote' as const,
      uploadPending: a.upload_pending,
      attachmentId: a.id,
      contentType: a.content_type,
      fileName: a.file_name,
      url: a.s3_key,
      fileSize: a.size,
    })) ?? []),
    ...(message?.attachments_forwarded.map((a) => ({
      type: 'forwarded' as const,
      attachmentId: a.attachment_id,
      fileName: a.filename ?? 'attachment',
      mimeType: a.mime_type ?? 'application/octet-stream',
      fileSize: a.size_bytes ?? 0,
    })) ?? []),
  ];
}
