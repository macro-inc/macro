import { preloadFileViewer } from '@app/components/entity-detail/preload-file-viewer';
import { beginInteraction } from '@app/observability/flow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import { fireAndForget } from '@core/util/fireAndForget';
import { downloadFile } from '@filesystem/download';
import { type Span, Telemetry } from '@macro-inc/observability';
import { getEmailAttachmentDownloadUrl } from '@queries/email/attachment';
import { getEmailAttachmentDocument } from '@queries/email/integration';
import { refetchSoupEntity } from '@queries/soup/cache';
import {
  discardPrefetchedDocumentFile,
  prefetchDocumentFile,
} from '@queries/storage/binary-document';
import { FileTypeMap } from '@service-storage/fileTypeMap';
import type { FileType } from '@service-storage/generated/schemas/fileType';
import { ResultAsync } from 'neverthrow';
import { type EmailAttachment, isCalendarFile } from './core/email-message';

type AttachmentViewer = ReturnType<typeof attachmentBlockName>;

function attachmentBlockName(attachment: EmailAttachment) {
  const fileType = Object.values(FileTypeMap).findLast(
    (type) => type.mime === attachment.mime_type
  )?.extension;
  return fileType ? fileTypeToBlockName(fileType as FileType) : 'unknown';
}

async function fetchAttachmentBlob(id: string) {
  const response = await fetch(await getEmailAttachmentDownloadUrl(id));
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  return response.blob();
}

/**
 * Save an attachment through its authorized download URL. No Drive document
 * is created, so nothing lands in the viewer's files unless they ask for it.
 */
export async function downloadEmailAttachment(attachment: EmailAttachment) {
  return Telemetry.span('email.download_attachment', async (span) => {
    span.setAttr('email.attachment_id', attachment.db_id);
    const blob = await ResultAsync.fromPromise(
      fetchAttachmentBlob(attachment.db_id),
      (error) => error
    );
    if (blob.isErr()) {
      span.error('Attachment download failed');
      toast.failure('Download failed', {
        subtext: 'Please try again',
      });
      return;
    }
    await downloadFile(
      new Blob([blob.value], {
        type: attachment.mime_type ?? blob.value.type,
      }),
      attachment.filename ?? 'attachment'
    );
  });
}

/** Viewers that load the file's bytes before showing it, so a head start helps. */
const PREFETCHED_VIEWERS: readonly AttachmentViewer[] = ['image', 'pdf'];

/** Finds or makes the attachment's Drive copy, timed as its own phase. */
function findDriveCopy(attachmentId: string, parent: Span) {
  return parent.span('email.attachment.document', async (span) => {
    span.setAttr('email.attachment_id', attachmentId);
    const response = await getEmailAttachmentDocument(attachmentId);
    if (response.isErr()) span.error('Attachment document unavailable');
    return response;
  });
}

export function createEmailAttachmentOpener() {
  const { openWithSplit } = useSplitLayout();

  // The viewer's code loads while the Drive copy is found (or made), and the
  // file starts loading as soon as the copy's id returns, so neither waits
  // for the split to open.
  const openInViewer = async (
    attachmentId: string,
    blockName: AttachmentViewer,
    span: Span
  ) => {
    fireAndForget(preloadFileViewer(blockName), 'email-attachment');
    const response = await findDriveCopy(attachmentId, span);
    if (response.isErr()) {
      span.error('Attachment unavailable');
      toast.failure('Attachment unavailable', {
        subtext: 'Please try again',
      });
      return Telemetry.error(
        new Error(
          'Failed to get or create attachment document id: ' + response.error
        )
      );
    }
    const { document_id } = response.value;

    if (PREFETCHED_VIEWERS.includes(blockName))
      prefetchDocumentFile(document_id, span);
    fireAndForget(
      refetchSoupEntity(document_id, 'document'),
      'email-attachment'
    );

    const opened = openWithSplit(
      { type: blockName, id: document_id },
      { preferNewSplit: true }
    );
    // A split already showing the file is focused, not loaded again.
    if (opened.status === 'reused' || opened.status === 'unavailable')
      discardPrefetchedDocumentFile(document_id);
  };

  const openAttachment = async (attachment: EmailAttachment) => {
    if (attachment.reference_url) {
      window.open(attachment.reference_url, '_blank', 'noopener,noreferrer');
      return;
    }
    const dbId = attachment.db_id;
    if (!dbId) return;
    // Macro has no viewer for a calendar file (a message that shows its
    // event opens that instead), so a Drive copy would only say "No preview
    // available"; save the file instead of filing it into Drive.
    if (isCalendarFile(attachment.filename, attachment.mime_type)) {
      await downloadEmailAttachment(attachment);
      return;
    }
    const blockName = attachmentBlockName(attachment);
    // From the click to the opened viewer's paint: the navigation it commits
    // and the view it mounts join this interaction.
    const interaction = beginInteraction('email.attachment.open', {
      attributes: {
        'email.attachment_id': dbId,
        'email.attachment.viewer': blockName,
      },
    });
    try {
      await openInViewer(dbId, blockName, interaction.span);
    } finally {
      interaction.end();
    }
  };

  return openAttachment;
}
