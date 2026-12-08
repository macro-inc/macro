import { t } from '@app/lib/i18n';
import { failedContentReason } from '@core/util/preview-pending';
import { queryReadyGate } from '@queries/gate';
import { useDocumentLocationQuery } from '@queries/storage/document-location';
import type { DocumentContentFailure } from '@service-storage/generated/schemas/documentContentFailure';
import { EmptyStatePanel } from '@ui';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import { FileDownloadButton } from './FileDownload';
import { createWordDocumentDownload } from './word-document-download';

function failureDescription(failure: DocumentContentFailure) {
  return match(failure)
    .with('password_protected', () =>
      t('common.previewFailedPasswordProtected')
    )
    .with('damaged', () => t('common.previewFailedDamaged'))
    .with('not_word_document', () => t('common.previewFailedNotWordDocument'))
    .exhaustive(() => undefined);
}

/**
 * A file whose content can't be prepared from what was stored, such as a
 * password-protected Word document. No retry would show it, so the panel
 * says why when the service names a reason it knows, and offers a Word
 * document's own file.
 */
export function PreviewFailedPanel(props: { documentId: string }) {
  const location = useDocumentLocationQuery(() => props.documentId);
  const description = () => {
    if (!queryReadyGate(location)) return undefined;
    const failure = failedContentReason(location.data.content);
    return failure ? failureDescription(failure) : undefined;
  };
  const { wordDocument, download } = createWordDocumentDownload(
    () => props.documentId
  );

  return (
    <EmptyStatePanel
      centered
      title={t('common.previewFailed')}
      description={description()}
      primaryActionContent={
        <Show when={wordDocument()}>
          <FileDownloadButton download={download} />
        </Show>
      }
    />
  );
}
