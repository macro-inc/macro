import { downloadEmailAttachment } from '@app/features/email-message/attachment-action-adapter';
import { EmailAttachmentPill } from '@app/features/email-message/components/attachment-pill';
import { MediaPreview } from '@channel/Message/MediaPreview';
import { mediaDownloadSource } from '@channel/queries/static-media-download';
import { FileDownloadHeader } from '@components/app/FileDownloadHeader';
import { SidePanel } from '@components/app/side-panel/SidePanel';
import { DocumentDownloadButton } from '@core/component/DocumentDownloadButton';
import { FileDisplayFailedPanel } from '@core/component/FileDisplayFailedPanel';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { staticFileIdEndpoint } from '@core/constant/servers';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createFileDownload } from '@core/util/createFileDownload';
import { fireAndForget } from '@core/util/fireAndForget';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import '../../../../../index.css';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

function HeaderFixture() {
  const download = createFileDownload(() =>
    mediaDownloadSource({
      id: 'download-video',
      kind: 'video',
      src: staticFileIdEndpoint('download-video'),
      fullSrc: staticFileIdEndpoint('download-video'),
    })
  );
  return (
    <SidePanel.Root floating>
      <header class="flex items-center justify-between gap-2 border-b border-edge pb-2">
        <span class="min-w-0 truncate">Team demo.webm</span>
        <SidePanel.HeaderActionsOutlet />
      </header>
      <FileDownloadHeader download={download} />
    </SidePanel.Root>
  );
}

const EMAIL_ATTACHMENT = {
  db_id: 'email-attachment',
  filename: 'Quarterly report.pdf',
  mime_type: 'application/pdf',
};

/** A received message's attachment chip, wired as the thread view wires it. */
function EmailAttachmentFixture() {
  return (
    <EmailAttachmentPill
      attachment={{
        fileName: EMAIL_ATTACHMENT.filename,
        mimeType: EMAIL_ATTACHMENT.mime_type,
      }}
      onDownload={() =>
        fireAndForget(
          downloadEmailAttachment(EMAIL_ATTACHMENT),
          'email-attachment'
        )
      }
    />
  );
}

/**
 * A PDF its viewer couldn't read, as the PDF block and Drive show it; with
 * `?failed-docx`, a Word document previewed through its PDF conversion.
 */
function FailedPdfFixture() {
  const [retries, setRetries] = createSignal(0);
  return (
    <div class="h-96">
      <FileDisplayFailedPanel
        label="PDF"
        downloadDocumentId={
          page('failed-docx') ? 'damaged-docx' : 'damaged-pdf'
        }
        onRetry={() => setRetries((count) => count + 1)}
      />
      <output aria-label="Retries">{retries()}</output>
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
const page = (name: string) => location.search.includes(name);
render(
  () => (
    <QueryClientProvider client={queryClient}>
      <main class="min-h-screen bg-page p-4 text-ink">
        <Switch
          fallback={
            <MediaPreview
              items={[
                {
                  id: 'download-video',
                  kind: 'video',
                  width: 480,
                  height: 270,
                  src: staticFileIdEndpoint('download-video'),
                  fullSrc: staticFileIdEndpoint('download-video'),
                },
              ]}
            />
          }
        >
          <Match when={page('header')}>
            <HeaderFixture />
          </Match>
          <Match when={page('document')}>
            <div class="flex items-center gap-2">
              <span>birds folder</span>
              <DocumentDownloadButton documentId="linked-video" />
            </div>
          </Match>
          <Match when={page('failed')}>
            <FailedPdfFixture />
          </Match>
          <Match when={page('email')}>
            <EmailAttachmentFixture />
          </Match>
        </Switch>
        <ToastRegion />
      </main>
    </QueryClientProvider>
  ),
  root
);
