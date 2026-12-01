import { createFileDownload } from '@core/util/createFileDownload';
import { fireAndForget } from '@core/util/fireAndForget';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import { Telemetry } from '@macro-inc/observability';
import { queryReadyGate } from '@queries/gate';
import { exportedDocxDownloadSource } from '@queries/storage/document-download';
import { waitForDocumentPresignedUrlReady } from '@queries/storage/document-location';
import { useDocumentMetadataQuery } from '@queries/storage/document-metadata';
import { EmptyStatePanel } from '@ui';
import { ResultAsync } from 'neverthrow';
import { onCleanup, untrack } from 'solid-js';

/** How long an open panel keeps checking whether the preview became ready. */
const READY_WAIT_MS = 2 * 60 * 1000;

/**
 * Shows the preview once it becomes ready while the panel is open, such as a
 * Word document whose conversion finishes after the viewer gave up waiting.
 * The wait is bounded; Try again starts the viewer's own load over.
 */
function reloadWhenReady(documentId: string, reload: () => void) {
  let mounted = true;
  onCleanup(() => {
    mounted = false;
  });
  fireAndForget(
    Telemetry.span('file.preview_wait', async (span) => {
      span.setAttr('document.id', documentId);
      const location = await ResultAsync.fromPromise(
        waitForDocumentPresignedUrlReady({
          documentId,
          timeoutMs: READY_WAIT_MS,
          initialDelayMs: 2_000,
          maxDelayMs: 10_000,
        }),
        (error) => error
      );
      const ready = location.isOk() && location.value.content.state === 'ready';
      span.setAttr('file.preview_ready', ready);
      if (ready && mounted) reload();
    }),
    'preview-pending'
  );
}

/**
 * A file whose preview is still being prepared. A Word document's original
 * file downloads from its stored parts meanwhile.
 */
export function PreviewPendingPanel(props: {
  documentId: string;
  onRetry: () => void;
}) {
  const metadata = useDocumentMetadataQuery(() => props.documentId);
  const wordDocument = () =>
    queryReadyGate(metadata) && metadata.data.fileType === 'docx'
      ? metadata.data
      : undefined;
  const download = createFileDownload(() => {
    const document = wordDocument();
    return document
      ? exportedDocxDownloadSource(props.documentId, document.documentName)
      : undefined;
  });
  const downloadLabel = () => {
    if (download.busy()) return 'Preparing…';
    if (download.phase() === 'ready') return 'Save file';
    return 'Download';
  };
  const retry = { label: 'Try again', onClick: () => props.onRetry() };

  reloadWhenReady(
    untrack(() => props.documentId),
    () => props.onRetry()
  );

  return (
    <EmptyStatePanel
      centered
      title="The preview isn’t ready yet"
      primaryAction={
        wordDocument()
          ? {
              label: downloadLabel(),
              icon: DownloadIcon,
              onClick: () =>
                fireAndForget(download.start(), 'preview-pending-download'),
            }
          : retry
      }
      secondaryAction={wordDocument() ? retry : undefined}
    />
  );
}
