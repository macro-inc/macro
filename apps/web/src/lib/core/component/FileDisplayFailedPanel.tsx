import { t } from '@app/lib/i18n';
import { lazyNamed } from '@core/util/lazyNamed';
import { Button } from '@ui';
import { Show, Suspense } from 'solid-js';
import {
  type FileDisplayKind,
  fileDisplayFailedMessage,
} from './file-display-copy';

const FileDisplayFailedDownload = lazyNamed(
  () => import('./FileDisplayFailedDownload'),
  'FileDisplayFailedDownload'
);

/**
 * A file whose viewer couldn't show it, with a way to try again and, for a
 * file kind kept as uploaded, the file to download.
 */
export function FileDisplayFailedPanel(props: {
  kind: FileDisplayKind;
  downloadDocumentId?: string;
  onRetry?: () => void;
}) {
  return (
    <div class="grid size-full place-items-center text-ink-muted">
      <div
        class="flex max-w-xl flex-col items-center gap-3 px-6 text-center"
        role="alert"
      >
        <span>{fileDisplayFailedMessage(props.kind)}</span>
        <div class="flex flex-wrap items-center justify-center gap-2">
          <Button variant="secondary" size="sm" onClick={props.onRetry}>
            {t('common.tryAgain')}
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
