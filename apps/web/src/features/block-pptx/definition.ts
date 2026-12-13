import { defineBlock, type ExtractLoadType, LoadErrors } from '@core/block';
import {
  enablePptxEditor,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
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
import { PptxSkeleton } from './components/pptx-skeleton';

/**
 * The load error for a failed `openOfficeDocument`; `undefined` leaves the
 * failure to the editor's session, which says why (a deck too large to
 * migrate, say).
 */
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
  // Still being prepared after `openOfficeDocument`'s bounded retries.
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

export const definition = defineBlock({
  loading: PptxSkeleton,
  name: 'pptx',
  description: 'view and edit PowerPoint presentations',
  accepted: {
    pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  },
  component: lazy(() => import('./pptx-block')),
  liveTrackingEnabled: true,
  syncServiceEnabled: true,
  editPermissionEnabled: true,
  async load(source, intent, parentSpan = NOOP_SPAN) {
    if (source.type !== 'sync-service') return LoadErrors.INVALID;
    if (intent === 'preload') return ok({ type: 'preload', origin: source });

    const [context, location] = await Promise.all([
      parentSpan.span('pptx.load.context', () =>
        fetchFileDocumentOpenContext(source.id)
      ),
      parentSpan.span('pptx.load.location', async (phase) => {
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

    // A file nothing can read shows why, as its preview does, instead of an
    // editor waiting for content that will never exist.
    if (location && failedContentReason(location.content)) {
      seedDocumentMetadata(context.value.documentMetadata);
      return LoadErrors.FAILED;
    }

    // With the editor off, the block offers the server's export for download.
    if (!isFeatureEnabled(enablePptxEditor)) {
      return ok({ ...context.value, editor: false });
    }

    // Uploaded decks become shared presentations on the server (office_runtime)
    // before the editor connects. Ones already in the sync service pay no
    // extra round trip here; the session migrates an older layout.
    if (
      location &&
      (location.type !== 'syncServiceContent' ||
        location.content.state !== DocumentContentState.ready)
    ) {
      const opened = await parentSpan.span('pptx.load.open', () =>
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

    return ok({ ...context.value, editor: true });
  },
});

export type PptxData = ExtractLoadType<(typeof definition)['load']>;
