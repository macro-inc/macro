import { lazyNamed } from '@core/util/lazyNamed';
import { Button } from '@ui';
import { Show, Suspense } from 'solid-js';

const FileDisplayFailedDownload = lazyNamed(
  () => import('./FileDisplayFailedDownload'),
  'FileDisplayFailedDownload'
);

/**
 * A file whose viewer couldn't show it, with a way to try again and, for a
 * file kind kept as uploaded, the file to download.
 */
export function FileDisplayFailedPanel(props: {
  label: string;
  downloadDocumentId?: string;
  onRetry?: () => void;
}) {
  return (
    <div class="grid size-full place-items-center text-ink-muted">
      <div
        class="flex max-w-xl flex-col items-center gap-3 px-6 text-center"
        role="alert"
      >
        <span>This {props.label} couldn’t be displayed.</span>
        <div class="flex flex-wrap items-center justify-center gap-2">
          <Button variant="secondary" size="sm" onClick={props.onRetry}>
            Try again
          </Button>
          <Show when={props.downloadDocumentId}>
            {(documentId) => (
              <Suspense fallback={null}>
                <FileDisplayFailedDownload documentId={documentId()} />
              </Suspense>
            )}
          </Show>
        </div>
      </div>
    </div>
  );
}
