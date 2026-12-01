import { createFileDownload } from '@core/util/createFileDownload';
import { fireAndForget } from '@core/util/fireAndForget';
import { sleep } from '@core/util/sleep';
import { type Span, Telemetry } from '@macro-inc/observability';
import { queryReadyGate } from '@queries/gate';
import { exportedDocxDownloadSource } from '@queries/storage/document-download';
import { waitForDocumentPresignedUrlReady } from '@queries/storage/document-location';
import { useDocumentMetadataQuery } from '@queries/storage/document-metadata';
import { EmptyStatePanel } from '@ui';
import { ResultAsync } from 'neverthrow';
import { onCleanup, Show, untrack } from 'solid-js';
import { FileDownloadButton } from './FileDownload';

/** How long an open panel keeps checking whether the preview became ready. */
const READY_WAIT_MS = 2 * 60 * 1000;
const FIRST_CHECK_MS = 2_000;
const MAX_CHECK_INTERVAL_MS = 10_000;

/**
 * Checks in rounds, while the panel is open, whether the preview became ready,
 * such as a Word document whose conversion finishes after the viewer gave up
 * waiting, and then loads it. A round never reloads over a download the
 * person started. Returns a stop for when they retry themselves; closing the
 * panel stops it too.
 */
function watchUntilReady(options: {
  documentId: string;
  downloading: () => boolean;
  reload: () => void;
}) {
  let active = true;
  const stop = () => {
    active = false;
  };
  onCleanup(stop);

  const watch = async (span: Span) => {
    span.setAttr('document.id', options.documentId);
    const deadline = Date.now() + READY_WAIT_MS;
    let interval = FIRST_CHECK_MS;
    let checks = 0;
    while (active && Date.now() + interval <= deadline) {
      await sleep(interval);
      if (!active) break;
      checks += 1;
      // One location request a round: a timeout of 0 makes no retries.
      const location = await ResultAsync.fromPromise(
        waitForDocumentPresignedUrlReady({
          documentId: options.documentId,
          timeoutMs: 0,
        }),
        (error) => error
      );
      const ready =
        location.isOk() &&
        location.value.content.state === 'ready' &&
        location.value.type === 'presignedUrl';
      if (ready && active && !options.downloading()) {
        span.setAttr('file.preview_ready', true);
        stop();
        options.reload();
      }
      interval = Math.min(interval * 2, MAX_CHECK_INTERVAL_MS);
    }
    span.setAttr('file.preview_checks', checks);
  };
  fireAndForget(Telemetry.span('file.preview_wait', watch), 'preview-pending');
  return stop;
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
  const stopWatching = watchUntilReady({
    documentId: untrack(() => props.documentId),
    downloading: () =>
      download.phase() !== 'idle' && download.phase() !== 'error',
    reload: () => props.onRetry(),
  });
  const retry = () => {
    stopWatching();
    props.onRetry();
  };

  return (
    <EmptyStatePanel
      centered
      title="The preview isn’t ready yet"
      primaryActionContent={
        <Show when={wordDocument()}>
          <FileDownloadButton download={download} />
        </Show>
      }
      primaryAction={
        wordDocument() ? undefined : { label: 'Try again', onClick: retry }
      }
      secondaryAction={
        wordDocument() ? { label: 'Try again', onClick: retry } : undefined
      }
    />
  );
}
