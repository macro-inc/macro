import { defineBlock, type ExtractLoadType, LoadErrors } from '@core/block';
import { lazy } from '@core/util/lazy';
import { failedContentReason } from '@core/util/preview-pending';
import { NOOP_SPAN } from '@macro-inc/observability';
import { fetchDocumentLocation } from '@queries/storage/document-location';
import { fetchFileDocumentOpenContext } from '@queries/storage/documentLoad/sync-document-context';
import { err, ok } from 'neverthrow';

/**
 * The collaborative DOCX editor. It owns the `write` block name, which is the
 * DOCX block; when `enable-docx-editor` is off, `write` resolves to the PDF
 * rendering instead (see `fileTypeToBlockName`).
 */
export const definition = defineBlock({
  name: 'write',
  description: 'Edit Word documents together',
  accepted: {
    docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  },
  component: lazy(() => import('./DocxBlock')),
  liveTrackingEnabled: true,
  syncServiceEnabled: true,
  editPermissionEnabled: true,
  async load(source, intent, span = NOOP_SPAN) {
    if (source.type !== 'sync-service') return LoadErrors.INVALID;
    if (intent === 'preload') return ok({ type: 'preload', origin: source });
    // Not the Markdown open context: an uploaded DOCX stays a stored file until
    // an editor seeds it into the sync service, so its location is never
    // sync-service content. The file context keeps the same session-bound
    // sync authorization.
    const [context, location] = await Promise.all([
      fetchFileDocumentOpenContext(source.id),
      fetchDocumentLocation({ documentId: source.id }),
    ]);
    if (context.isErr()) return err(context.error);
    // A file nothing can read, such as a password-protected one, shows why
    // and offers its original, as its preview does, instead of an editor
    // waiting for Word content that will never exist.
    const failure = location.isOk()
      ? failedContentReason(location.value.content)
      : undefined;
    if (failure) {
      span.setAttr('file.content.failure', failure);
      return LoadErrors.FAILED;
    }
    return ok(context.value);
  },
});

export type DocxBlockData = ExtractLoadType<(typeof definition)['load']>;
