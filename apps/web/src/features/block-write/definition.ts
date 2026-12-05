import { defineBlock, type ExtractLoadType, LoadErrors } from '@core/block';
import { BlockPagedSkeleton } from '@core/component/BlockSkeletons';
import { lazy } from '@core/util/lazy';
import { failedContentReason } from '@core/util/preview-pending';
import { NOOP_SPAN } from '@macro-inc/observability';
import { fetchCurrentDocumentLocation } from '@queries/storage/document-location';
import { seedDocumentMetadata } from '@queries/storage/document-metadata';
import { fetchFileDocumentOpenContext } from '@queries/storage/documentLoad/sync-document-context';
import { err, ok } from 'neverthrow';

/**
 * The collaborative DOCX editor. It owns the `write` block name, which is the
 * DOCX block; when `enable-docx-editor` is off, `write` resolves to the PDF
 * rendering instead (see `fileTypeToBlockName`).
 */
export const definition = defineBlock({
  loading: BlockPagedSkeleton,
  name: 'write',
  description: 'Edit Word documents together',
  accepted: {
    docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  },
  component: lazy(() => import('./DocxBlock')),
  liveTrackingEnabled: true,
  syncServiceEnabled: true,
  editPermissionEnabled: true,
  async load(source, intent, parentSpan = NOOP_SPAN) {
    if (source.type !== 'sync-service') return LoadErrors.INVALID;
    if (intent === 'preload') return ok({ type: 'preload', origin: source });
    // Not the Markdown open context: an uploaded DOCX stays a stored file until
    // an editor seeds it into the sync service, so its location is never
    // sync-service content. The file context keeps the same session-bound
    // sync authorization.
    const [context, failure] = await Promise.all([
      parentSpan.span('file.context', () =>
        fetchFileDocumentOpenContext(source.id)
      ),
      parentSpan.span('file.location', async (phase) => {
        const location = await fetchCurrentDocumentLocation({
          documentId: source.id,
        });
        if (location.isErr()) {
          phase.setAttr('file.location.state', 'unavailable');
          return undefined;
        }
        phase.setAttr('file.location.state', location.value.content.state);
        const failure = failedContentReason(location.value.content);
        if (failure) phase.setAttr('file.content.failure', failure);
        return failure;
      }),
    ]);
    if (context.isErr()) return err(context.error);
    // A file nothing can read, such as a password-protected one, shows why,
    // as its preview does, instead of an editor waiting for Word content that
    // will never exist. Its panel offers Download from the metadata this load
    // already has.
    if (failure) {
      seedDocumentMetadata(context.value.documentMetadata);
      return LoadErrors.FAILED;
    }
    return ok(context.value);
  },
});

export type DocxBlockData = ExtractLoadType<(typeof definition)['load']>;
