import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { failedContentReason } from '@core/util/preview-pending';
import { sleep } from '@core/util/sleep';
import { type Span, Telemetry } from '@macro-inc/observability';
import { queryReadyGate } from '@queries/gate';
import { waitForDocumentPresignedUrlReady } from '@queries/storage/document-location';
import { useWordDownloadUnavailableQuery } from '@queries/storage/word-download';
import { EmptyStatePanel } from '@ui';
import { ResultAsync } from 'neverthrow';
import { onCleanup, Show, untrack } from 'solid-js';
import { FileDownloadButton } from './FileDownload';
import { createWordDocumentDownload } from './word-document-download';

/** How long an open panel keeps checking whether the preview became ready. */
const READY_WAIT_MS = 2 * 60 * 1000;
const FIRST_CHECK_MS = 2_000;
const MAX_CHECK_INTERVAL_MS = 10_000;
/** The viewer's own wait for the file when the person retries it. */
const RETRY_LOAD_MS = 15_000;

/**
 * Checks in rounds, while the panel is open, whether the preview became ready,
 * such as a Word document whose conversion finishes after the viewer gave up
 * waiting, or failed for good, and then loads it. A round never reloads over a download the
 * person started. Returns what to call when they retry. A load, theirs or the
 * rounds' own, checks for a while; the rounds resume after it with a fresh
 * window, since the panel stays open when that load finds the file still
 * pending. Closing the panel stops them.
 */
function watchUntilReady(options: {
  documentId: string;
  downloading: () => boolean;
  reload: () => void;
}) {
  let mounted = true;
  let running = false;
  let resumeAt = 0;
  let deadline = Date.now() + READY_WAIT_MS;
  onCleanup(() => {
    mounted = false;
  });
  const pauseForLoad = () => {
    resumeAt = Date.now() + RETRY_LOAD_MS;
    deadline = resumeAt + READY_WAIT_MS;
  };

  const watch = async (span: Span) => {
    span.setAttr('document.id', options.documentId);
    let interval = FIRST_CHECK_MS;
    let checks = 0;
    while (mounted && Date.now() + interval <= deadline) {
      await sleep(interval);
      if (!mounted) break;
      if (Date.now() < resumeAt) continue;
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
      const failure = location.isOk()
        ? failedContentReason(location.value.content)
        : undefined;
      if (
        (ready || failure) &&
        mounted &&
        Date.now() >= resumeAt &&
        !options.downloading()
      ) {
        if (failure) span.setAttr('file.content.failure', failure);
        else span.setAttr('file.preview_ready', true);
        pauseForLoad();
        options.reload();
      }
      interval = Math.min(interval * 2, MAX_CHECK_INTERVAL_MS);
    }
    span.setAttr('file.preview_checks', checks);
  };
  const start = () => {
    if (running) return;
    running = true;
    fireAndForget(
      Telemetry.span('file.preview_wait', async (span) => {
        try {
          await watch(span);
        } finally {
          running = false;
        }
      }),
      'preview-pending'
    );
  };
  start();

  return () => {
    pauseForLoad();
    start();
  };
}

/**
 * A file whose preview is still being prepared. A Word document's original
 * file downloads from its stored parts meanwhile. One uploaded before
 * unreadable uploads were kept may have neither parts nor its original file
 * a day on, and then never will: the panel says so instead.
 */
export function PreviewPendingPanel(props: {
  documentId: string;
  onRetry: () => void;
}) {
  const { wordDocument, download } = createWordDocumentDownload(
    () => props.documentId
  );
  const unavailable = useWordDownloadUnavailableQuery(
    () => (wordDocument() ? props.documentId : ''),
    () => wordDocument()?.createdAt
  );
  const downloadUnavailable = () =>
    queryReadyGate(unavailable) && unavailable.data;
  const retried = watchUntilReady({
    documentId: untrack(() => props.documentId),
    downloading: () =>
      download.phase() !== 'idle' && download.phase() !== 'error',
    reload: () => props.onRetry(),
  });
  const retry = () => {
    retried();
    props.onRetry();
  };

  return (
    <Show
      when={!downloadUnavailable()}
      fallback={
        <EmptyStatePanel
          centered
          title={t('common.previewFailed')}
          description={t('common.previewOriginalUnavailable')}
        />
      }
    >
      <EmptyStatePanel
        centered
        title={t('common.previewNotReady')}
        primaryActionContent={
          <Show when={wordDocument()}>
            <FileDownloadButton download={download} />
          </Show>
        }
        primaryAction={
          wordDocument()
            ? undefined
            : { label: t('common.tryAgain'), onClick: retry }
        }
        secondaryAction={
          wordDocument()
            ? { label: t('common.tryAgain'), onClick: retry }
            : undefined
        }
      />
    </Show>
  );
}
