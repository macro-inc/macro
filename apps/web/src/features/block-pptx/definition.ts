import {
  defineBlock,
  type ExtractLoadType,
  LoadErrors,
  loadResult,
} from '@core/block';
import {
  enablePptxEditor,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { lazy } from '@core/util/lazy';
import { NOOP_SPAN } from '@macro-inc/observability';
import { fetchBinaryDocumentData } from '@queries/storage/binary-document';
import { fetchBinary } from '@service-storage/util/fetchBinary';
import { err, ok } from 'neverthrow';
import { PptxSkeleton } from './components/pptx-skeleton';

export const definition = defineBlock({
  loading: PptxSkeleton,
  name: 'pptx',
  description: 'view and edit PowerPoint presentations',
  accepted: {
    pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  },
  component: lazy(() => import('./pptx-block')),
  liveTrackingEnabled: true,
  editPermissionEnabled: true,
  async load(source, intent, parentSpan = NOOP_SPAN) {
    if (source.type !== 'dss') return LoadErrors.INVALID;
    const maybeDocument = await parentSpan.span('pptx.load.metadata', () =>
      loadResult(fetchBinaryDocumentData(source.id))
    );
    if (intent === 'preload') {
      return ok({ type: 'preload', origin: source });
    }
    if (maybeDocument.isErr()) return err(maybeDocument.error);
    const { blobUrl, ...documentFile } = maybeDocument.value;
    // With the editor off, the block offers the file for download as before.
    if (!isFeatureEnabled(enablePptxEditor)) {
      return ok({ ...documentFile, blobUrl, bytes: null });
    }
    const maybeBytes = await parentSpan.span(
      'pptx.load.fetch',
      async (span) => {
        const bytes = await loadResult(fetchBinary(blobUrl, 'arraybuffer'));
        if (bytes.isOk()) span.setAttr('pptx.bytes', bytes.value.byteLength);
        else span.error('Presentation file could not be downloaded');
        return bytes;
      }
    );
    if (maybeBytes.isErr()) return err(maybeBytes.error);
    return ok({ ...documentFile, blobUrl, bytes: maybeBytes.value });
  },
});

export type PptxData = ExtractLoadType<(typeof definition)['load']>;
