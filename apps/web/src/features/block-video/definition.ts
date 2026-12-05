import {
  defineBlock,
  type ExtractLoadType,
  LoadErrors,
  loadResult,
  type MimeType,
} from '@core/block';
import { BlockMediaSkeleton } from '@core/component/BlockSkeletons';
import { ENABLE_VIDEO_BLOCK } from '@core/constant/featureFlags';
import { lazy } from '@core/util/lazy';
import { storageServiceClient } from '@service-storage/client';
import { getPresignedUrl } from '@service-storage/util/presignedUrl';
import { err, ok } from 'neverthrow';
import { isVideoPlaybackEnabled, SUPPORTED_VIDEO_MIMES } from './core/video';

const VIDEO_MIMES: Record<string, MimeType> = ENABLE_VIDEO_BLOCK
  ? SUPPORTED_VIDEO_MIMES
  : {};

export const definition = defineBlock({
  loading: BlockMediaSkeleton,
  name: 'video',
  description: 'block for video file types',
  component: lazy(() => import('./video-block')),
  liveTrackingEnabled: false,
  accepted: VIDEO_MIMES,
  async load(source, intent) {
    if (source.type === 'dss') {
      const maybeDocument = await loadResult(
        storageServiceClient.getDocumentMetadata({ documentId: source.id })
      );

      if (intent === 'preload') {
        return ok({
          type: 'preload',
          origin: source,
        });
      }

      if (maybeDocument.isErr()) return err(maybeDocument.error);

      const documentResult = maybeDocument.value;
      const { documentMetadata, userAccessLevel } = documentResult;

      const fileType = documentMetadata.fileType;
      let videoUrl: string | undefined;
      if (isVideoPlaybackEnabled(fileType)) {
        videoUrl = await getPresignedUrl({
          documentId: documentMetadata.documentId,
          versionId: documentMetadata.documentVersionId,
        });
      }

      return ok({ documentMetadata, userAccessLevel, videoUrl });
    }
    return LoadErrors.INVALID;
  },
});

export type VideoFileData = ExtractLoadType<(typeof definition)['load']> & {
  videoUrl?: string;
};
