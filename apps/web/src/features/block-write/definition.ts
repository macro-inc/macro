import { defineBlock, type ExtractLoadType, LoadErrors } from '@core/block';
import { lazy } from '@core/util/lazy';
import { failedContentReason } from '@core/util/preview-pending';
import { catchToResult, type ResultError } from '@core/util/result';
import { NOOP_SPAN } from '@macro-inc/observability';
import {
  fetchCurrentDocumentLocation,
  invalidateDocumentLocation,
} from '@queries/storage/document-location';
import { seedDocumentMetadata } from '@queries/storage/document-metadata';
import { fetchFileDocumentOpenContext } from '@queries/storage/documentLoad/sync-document-context';
import { openOfficeDocument } from '@queries/storage/office-runtime';
import { DocumentContentState } from '@service-storage/generated/schemas/documentContentState';
import { err, ok } from 'neverthrow';
import { DocxSkeleton } from './components/DocxSkeleton';

function mapOfficeOpenFailure(errors: readonly ResultError<string>[]) {
  if (
    errors.some(
      (error) => error.code === 'UNAUTHORIZED' || error.code === 'FORBIDDEN'
    )
  ) {
    return LoadErrors.UNAUTHORIZED;
  }
  if (errors.some((error) => error.code === 'NOT_FOUND')) {
    return LoadErrors.MISSING;
  }
  if (errors.some((error) => error.code === 'CONFLICT')) {
    return LoadErrors.PENDING;
  }
  if (
    errors.some(
      (error) => error.code === 'HTTP_ERROR' && error.message.includes('422')
    )
  ) {
    return LoadErrors.FAILED;
  }
  return undefined;
}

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
  loading: DocxSkeleton,
  liveTrackingEnabled: true,
  syncServiceEnabled: true,
  editPermissionEnabled: true,
  async load(source, intent, parentSpan = NOOP_SPAN) {
    if (source.type !== 'sync-service') return LoadErrors.INVALID;
    if (intent === 'preload') return ok({ type: 'preload', origin: source });

    const [context, location] = await Promise.all([
      parentSpan.span('file.context', () =>
        fetchFileDocumentOpenContext(source.id)
      ),
      parentSpan.span('file.location', async (phase) => {
        const result = await fetchCurrentDocumentLocation({
          documentId: source.id,
        });
        if (result.isErr()) {
          phase.setAttr('file.location.state', 'unavailable');
          return undefined;
        }
        phase.setAttr('file.location.state', result.value.content.state);
        const failure = failedContentReason(result.value.content);
        if (failure) phase.setAttr('file.content.failure', failure);
        return result.value;
      }),
    ]);
    if (context.isErr()) return err(context.error);

    // A file nothing can read, such as a password-protected one, shows why,
    // as its preview does, instead of an editor waiting for Word content that
    // will never exist. Its panel offers Download from the metadata this load
    // already has.
    if (location && failedContentReason(location.content)) {
      seedDocumentMetadata(context.value.documentMetadata);
      return LoadErrors.FAILED;
    }

    // Lazily upgrade/migrate legacy S3 .docx archives server-side via the
    // unified office_runtime before connecting to sync_service. Already-synced
    // rooms pay zero extra round-trips here (and any v1/v2 -> v3 room migration
    // is triggered by docx-session when the synced room version is < 3).
    if (
      location &&
      (location.type !== 'syncServiceContent' ||
        location.content.state !== DocumentContentState.ready)
    ) {
      const opened = await parentSpan.span('office.open', () =>
        catchToResult(() => openOfficeDocument(source.id))
      );
      if (opened.isOk()) {
        await invalidateDocumentLocation({ documentId: source.id });
      } else {
        const mapped = mapOfficeOpenFailure(opened.error);
        if (mapped === LoadErrors.FAILED) {
          seedDocumentMetadata(context.value.documentMetadata);
        }
        if (mapped) return mapped;
      }
    }

    return ok(context.value);
  },
});

export type DocxBlockData = ExtractLoadType<(typeof definition)['load']>;
